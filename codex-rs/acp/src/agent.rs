// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The ACP agent: one loop that reads the client's messages and the embedded app server's
//! events in turn, so every piece of session state has a single owner and nothing is locked.
//!
//! An ACP session is an app-server thread and shares its id. A `session/prompt` starts a turn
//! and is answered when that turn completes; everything the turn produces in between goes out
//! as `session/update`. Approval requests of the app server become `session/request_permission`
//! requests to the client, matched to their answers through [`Agent::pending`].

use crate::config_options;
use crate::config_options::ModelChoice;
use crate::config_options::SessionSettings;
use crate::jsonrpc::Incoming;
use crate::jsonrpc::RpcError;
use crate::mapping::Mapper;
use crate::mapping::TERMINAL_OUTPUT_META;
use crate::mcp;
use crate::permissions;
use crate::permissions::PendingApproval;
use crate::prompt;
use crate::questions;
use crate::transport::Outbound;
use agent_client_protocol_schema::ProtocolVersion;
use agent_client_protocol_schema::v1 as acp;
use codex_app_server_client::InProcessAppServerClient;
use codex_app_server_client::InProcessServerEvent;
use codex_app_server_client::TypedRequestError;
use codex_app_server_protocol::ClientRequest;
use codex_app_server_protocol::CodexErrorInfo;
use codex_app_server_protocol::GetAuthStatusParams;
use codex_app_server_protocol::GetAuthStatusResponse;
use codex_app_server_protocol::JSONRPCErrorError;
use codex_app_server_protocol::ModelListParams;
use codex_app_server_protocol::ModelListResponse;
use codex_app_server_protocol::RequestId;
use codex_app_server_protocol::ServerNotification;
use codex_app_server_protocol::ServerRequest;
use codex_app_server_protocol::SortDirection;
use codex_app_server_protocol::Thread;
use codex_app_server_protocol::ThreadHistoryMode;
use codex_app_server_protocol::ThreadItemsListCursor;
use codex_app_server_protocol::ThreadItemsListParams;
use codex_app_server_protocol::ThreadItemsListResponse;
use codex_app_server_protocol::ThreadListCwdFilter;
use codex_app_server_protocol::ThreadListParams;
use codex_app_server_protocol::ThreadListResponse;
use codex_app_server_protocol::ThreadReadParams;
use codex_app_server_protocol::ThreadReadResponse;
use codex_app_server_protocol::ThreadResumeParams;
use codex_app_server_protocol::ThreadResumeResponse;
use codex_app_server_protocol::ThreadSettingsUpdateParams;
use codex_app_server_protocol::ThreadSettingsUpdateResponse;
use codex_app_server_protocol::ThreadSortKey;
use codex_app_server_protocol::ThreadStartParams;
use codex_app_server_protocol::ThreadStartResponse;
use codex_app_server_protocol::ThreadUnsubscribeParams;
use codex_app_server_protocol::ThreadUnsubscribeResponse;
use codex_app_server_protocol::ToolRequestUserInputQuestion;
use codex_app_server_protocol::Turn;
use codex_app_server_protocol::TurnInterruptParams;
use codex_app_server_protocol::TurnInterruptResponse;
use codex_app_server_protocol::TurnStartParams;
use codex_app_server_protocol::TurnStartResponse;
use codex_app_server_protocol::TurnStatus;
use codex_app_server_protocol::TurnSteerParams;
use codex_app_server_protocol::TurnSteerResponse;
use codex_app_server_protocol::UserInput;
use codex_protocol::config_types::ModeKind;
use codex_utils_path_uri::LegacyAppPathString;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::Path;
use tokio::sync::mpsc;
use tracing::debug;
use tracing::warn;

const METHOD_SESSION_UPDATE: &str = "session/update";
const METHOD_REQUEST_PERMISSION: &str = "session/request_permission";
const METHOD_STEERING: &str = "_session/steering";

/// The app server's answer when a thread asks for paginated history it cannot keep.
const PAGINATED_UNSUPPORTED: &str =
    "paginated threads require thread/turns/list and thread/items/list support";
const SIGN_IN_REQUIRED: &str = "Not signed in. Run `jjcn login`, then try again.";

/// A turn of the app server that has started and not completed.
struct ActiveTurn {
    /// `None` until the app server names the turn.
    turn_id: Option<String>,
    /// The `session/prompt` request to answer when the turn completes. `None` for a turn no
    /// prompt owns: one the agent continued by itself, or one whose prompt was answered when
    /// the agent asked the user a question.
    prompt: Option<Value>,
}

/// Questions of the agent that wait for the user's next prompt.
struct PendingQuestion {
    request_id: RequestId,
    questions: Vec<ToolRequestUserInputQuestion>,
}

struct QueuedPrompt {
    id: Value,
    input: Vec<UserInput>,
}

struct Session {
    mapper: Mapper,
    settings: SessionSettings,
    turn: Option<ActiveTurn>,
    question: Option<PendingQuestion>,
    /// Prompts that arrived while a turn was running, in order.
    queued: VecDeque<QueuedPrompt>,
}

/// A `session/request_permission` sent to the client and not answered yet.
struct PendingPermission {
    request_id: RequestId,
    approval: PendingApproval,
}

/// What the agent needs to know about the process it runs in.
pub(crate) struct AgentOptions {
    /// Signing in to OpenAI is what the configured model provider needs, so a missing sign-in
    /// is reported as `auth_required`.
    pub openai_auth: bool,
    /// The mode a new session starts in, when the environment names one.
    pub initial_mode: Option<String>,
}

pub(crate) struct Agent {
    client: InProcessAppServerClient,
    outbound: Outbound,
    options: AgentOptions,
    sessions: HashMap<String, Session>,
    /// Threads of subagents, each with the session whose turn spawned it.
    child_threads: HashMap<String, String>,
    pending: HashMap<i64, PendingPermission>,
    models: Option<Vec<ModelChoice>>,
    next_request_id: i64,
    next_approval_id: u64,
    /// The client shows shell output in a terminal fed through `_meta`.
    terminal_output: bool,
}

enum Next {
    Incoming(Option<Incoming>),
    Event(Option<InProcessServerEvent>),
}

fn parse<T: DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    serde_json::from_value(params).map_err(|err| RpcError::invalid_params(err.to_string()))
}

fn encode<T: Serialize>(value: &T) -> Result<Value, RpcError> {
    serde_json::to_value(value)
        .map_err(|err| RpcError::internal(format!("failed to encode the response: {err}")))
}

fn rpc_error(err: TypedRequestError) -> RpcError {
    match err {
        TypedRequestError::Server { source, .. } => {
            let code = match source.code {
                crate::jsonrpc::INVALID_PARAMS | crate::jsonrpc::INVALID_REQUEST => {
                    crate::jsonrpc::INVALID_PARAMS
                }
                _ => crate::jsonrpc::INTERNAL_ERROR,
            };
            RpcError::new(code, source.message)
        }
        other => RpcError::internal(other.to_string()),
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn stop(reason: acp::StopReason) -> acp::PromptResponse {
    acp::PromptResponse::new(reason)
}

impl Agent {
    pub(crate) fn new(
        client: InProcessAppServerClient,
        outbound: Outbound,
        options: AgentOptions,
    ) -> Self {
        Self {
            client,
            outbound,
            options,
            sessions: HashMap::new(),
            child_threads: HashMap::new(),
            pending: HashMap::new(),
            models: None,
            next_request_id: 1,
            next_approval_id: 1,
            terminal_output: false,
        }
    }

    /// Serves the client until its side of the connection closes, then stops running turns
    /// and shuts the app server down.
    pub(crate) async fn run(mut self, mut incoming: mpsc::UnboundedReceiver<Incoming>) {
        loop {
            let next = tokio::select! {
                message = incoming.recv() => Next::Incoming(message),
                event = self.client.next_event() => Next::Event(event),
            };
            match next {
                Next::Incoming(Some(message)) => self.incoming(message).await,
                Next::Event(Some(event)) => self.event(event).await,
                Next::Incoming(None) | Next::Event(None) => break,
            }
        }
        let running: Vec<(String, String)> = self
            .sessions
            .iter()
            .filter_map(|(id, session)| {
                session
                    .turn
                    .as_ref()
                    .map(|turn| (id.clone(), turn.turn_id.clone().unwrap_or_default()))
            })
            .collect();
        for (thread_id, turn_id) in running {
            self.interrupt(&thread_id, turn_id).await;
        }
        if let Err(err) = self.client.shutdown().await {
            warn!("app server shutdown failed: {err}");
        }
    }

    fn request_id(&mut self) -> RequestId {
        let id = self.next_request_id;
        self.next_request_id += 1;
        RequestId::Integer(id)
    }

    async fn call<T: DeserializeOwned>(&self, request: ClientRequest) -> Result<T, RpcError> {
        self.client.request_typed(request).await.map_err(rpc_error)
    }

    fn update(&self, session_id: &str, update: acp::SessionUpdate) {
        self.outbound.notify(
            METHOD_SESSION_UPDATE,
            &acp::SessionNotification::new(acp::SessionId::new(session_id), update),
        );
    }

    fn updates(&self, session_id: &str, updates: Vec<acp::SessionUpdate>) {
        for update in updates {
            self.update(session_id, update);
        }
    }

    // ---- messages from the client ----

    async fn incoming(&mut self, message: Incoming) {
        match message {
            Incoming::Request { id, method, params } => {
                match self.request(&id, &method, params).await {
                    Ok(Some(result)) => self.outbound.respond(&id, &result),
                    // Answered later, when the turn completes.
                    Ok(None) => {}
                    Err(error) => self.outbound.respond_error(&id, &error),
                }
            }
            Incoming::Notification { method, params } => match method.as_str() {
                "session/cancel" => self.cancel(params).await,
                _ => debug!("ignoring notification `{method}`"),
            },
            Incoming::Response { id, result } => self.permission_answered(&id, result).await,
        }
    }

    async fn request(
        &mut self,
        id: &Value,
        method: &str,
        params: Value,
    ) -> Result<Option<Value>, RpcError> {
        let result = match method {
            "initialize" => self.initialize(parse(params)?)?,
            "session/new" => self.new_session(parse(params)?).await?,
            "session/load" => self.load_session(parse(params)?).await?,
            "session/resume" => self.resume_session(parse(params)?).await?,
            "session/list" => self.list_sessions(parse(params)?).await?,
            "session/close" => self.close_session(parse(params)?).await?,
            "session/set_mode" => self.set_mode(parse(params)?).await?,
            "session/set_config_option" => self.set_config_option(parse(params)?).await?,
            "session/prompt" => {
                self.prompt(id.clone(), parse(params)?).await?;
                return Ok(None);
            }
            METHOD_STEERING => self.steering(params).await?,
            _ => return Err(RpcError::method_not_found(method)),
        };
        Ok(Some(result))
    }

    fn initialize(&mut self, request: acp::InitializeRequest) -> Result<Value, RpcError> {
        self.terminal_output = request
            .client_capabilities
            .meta
            .as_ref()
            .and_then(|meta| meta.get(TERMINAL_OUTPUT_META))
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let capabilities = acp::AgentCapabilities::new()
            .load_session(true)
            .prompt_capabilities(
                acp::PromptCapabilities::new()
                    .image(true)
                    .audio(false)
                    .embedded_context(true),
            )
            .mcp_capabilities(acp::McpCapabilities::new().http(true).sse(false))
            .session_capabilities(
                acp::SessionCapabilities::new()
                    .list(acp::SessionListCapabilities::new())
                    .resume(acp::SessionResumeCapabilities::new())
                    .close(acp::SessionCloseCapabilities::new())
                    .additional_directories(acp::SessionAdditionalDirectoriesCapabilities::new()),
            );
        let mut meta = acp::Meta::new();
        meta.insert("steering".to_string(), json!({ "supported": true }));
        // This agent speaks version 1 and answers with it whatever the client asked for; a
        // client that needs another version closes the connection.
        encode(
            &acp::InitializeResponse::new(ProtocolVersion::V1)
                .agent_capabilities(capabilities)
                .agent_info(
                    acp::Implementation::new("jjcn", env!("CARGO_PKG_VERSION"))
                        .title("Jumbo Jet ClawCod NTR"),
                )
                .meta(meta),
        )
    }

    /// Fails with `auth_required` when the model provider needs a sign-in that is missing.
    async fn ensure_signed_in(&mut self) -> Result<(), RpcError> {
        if !self.options.openai_auth {
            return Ok(());
        }
        let request = ClientRequest::GetAuthStatus {
            request_id: self.request_id(),
            params: GetAuthStatusParams {
                include_token: Some(false),
                refresh_token: Some(false),
            },
        };
        let status: GetAuthStatusResponse = self.call(request).await?;
        if status.requires_openai_auth == Some(true) && status.auth_method.is_none() {
            return Err(RpcError::auth_required(SIGN_IN_REQUIRED));
        }
        Ok(())
    }

    async fn models(&mut self) -> Vec<ModelChoice> {
        if let Some(models) = &self.models {
            return models.clone();
        }
        let mut models = Vec::new();
        let mut cursor = None;
        loop {
            let request = ClientRequest::ModelList {
                request_id: self.request_id(),
                params: ModelListParams {
                    cursor,
                    ..Default::default()
                },
            };
            match self.call::<ModelListResponse>(request).await {
                Ok(page) => {
                    models.extend(
                        page.data
                            .iter()
                            .filter(|model| !model.hidden)
                            .map(ModelChoice::from_model),
                    );
                    cursor = page.next_cursor;
                    if cursor.is_none() {
                        break;
                    }
                }
                Err(err) => {
                    // A session works without the list: the model option then offers the
                    // current model alone.
                    warn!("failed to list models: {}", err.message);
                    return models;
                }
            }
        }
        self.models = Some(models.clone());
        models
    }

    async fn start_thread(
        &mut self,
        mut params: ThreadStartParams,
    ) -> Result<ThreadStartResponse, RpcError> {
        let request = ClientRequest::ThreadStart {
            request_id: self.request_id(),
            params: params.clone(),
        };
        match self.client.request_typed(request).await {
            Ok(response) => Ok(response),
            Err(TypedRequestError::Server { source, .. })
                if source.code == crate::jsonrpc::INVALID_REQUEST
                    && source.message == PAGINATED_UNSUPPORTED =>
            {
                params.history_mode = None;
                let request = ClientRequest::ThreadStart {
                    request_id: self.request_id(),
                    params,
                };
                self.call(request).await
            }
            Err(err) => Err(rpc_error(err)),
        }
    }

    async fn new_session(&mut self, request: acp::NewSessionRequest) -> Result<Value, RpcError> {
        self.ensure_signed_in().await?;
        let config = mcp::config_overrides(&request.mcp_servers)?;
        let developer_instructions = match &request.system_prompt {
            Some(system_prompt) => match system_prompt.mode {
                acp::SystemPromptMode::Append => {
                    Some(prompt::plain_text(&system_prompt.content)).filter(|text| !text.is_empty())
                }
                _ => {
                    return Err(RpcError::invalid_params(
                        "only a system prompt in `append` mode is supported",
                    ));
                }
            },
            None => None,
        };
        let cwd = path_text(&request.cwd);
        let runtime_workspace_roots = (!request.additional_directories.is_empty()).then(|| {
            std::iter::once(&request.cwd)
                .chain(request.additional_directories.iter())
                .map(|path| LegacyAppPathString::from_path(path))
                .collect::<Vec<_>>()
        });
        let response = self
            .start_thread(ThreadStartParams {
                cwd: Some(cwd),
                runtime_workspace_roots,
                config: (!config.is_empty()).then_some(config),
                developer_instructions,
                history_mode: Some(ThreadHistoryMode::Paginated),
                experimental_raw_events: true,
                ..Default::default()
            })
            .await?;

        let session_id = response.thread.id.clone();
        let models = self.models().await;
        let mut settings = SessionSettings {
            models,
            model: response.model,
            effort: response
                .reasoning_effort
                .as_ref()
                .map(|effort| effort.as_str().to_string()),
            mode: config_options::mode_for(
                response.approval_policy,
                response.approvals_reviewer,
                &response.sandbox,
            ),
            plan: false,
        };
        // The environment names the mode a session starts in; a name that is no mode is
        // ignored, so a client written for another agent does not break the session.
        if let Some(initial) = self.options.initial_mode.clone()
            && config_options::is_mode(&initial)
            && initial != settings.mode
        {
            let (next, update) =
                settings.select(&session_id, config_options::OPTION_MODE, &initial)?;
            self.apply_settings(update).await?;
            settings = next;
        }
        let result = encode(
            &acp::NewSessionResponse::new(acp::SessionId::new(session_id.as_str()))
                .modes(settings.mode_state())
                .config_options(settings.config_options()),
        )?;
        self.sessions.insert(
            session_id,
            Session {
                mapper: Mapper::new(self.terminal_output),
                settings,
                turn: None,
                question: None,
                queued: VecDeque::new(),
            },
        );
        Ok(result)
    }

    /// Attaches to a stored thread and returns it with the settings it runs under. A session
    /// already open keeps its state.
    async fn attach(
        &mut self,
        session_id: &str,
        cwd: &Path,
        mcp_servers: &[acp::McpServer],
    ) -> Result<Thread, RpcError> {
        self.ensure_signed_in().await?;
        let config = mcp::config_overrides(mcp_servers)?;
        let request = ClientRequest::ThreadResume {
            request_id: self.request_id(),
            params: ThreadResumeParams {
                thread_id: session_id.to_string(),
                cwd: Some(path_text(cwd)),
                config: (!config.is_empty()).then_some(config),
                exclude_turns: true,
                ..Default::default()
            },
        };
        let response: ThreadResumeResponse = self.call(request).await.map_err(|err| {
            if err.code == crate::jsonrpc::INVALID_PARAMS {
                RpcError::resource_not_found(err.message)
            } else {
                err
            }
        })?;
        if !self.sessions.contains_key(session_id) {
            let models = self.models().await;
            let settings = SessionSettings {
                models,
                model: response.model,
                effort: response
                    .reasoning_effort
                    .as_ref()
                    .map(|effort| effort.as_str().to_string()),
                mode: config_options::mode_for(
                    response.approval_policy,
                    response.approvals_reviewer,
                    &response.sandbox,
                ),
                plan: response
                    .collaboration_mode
                    .as_ref()
                    .is_some_and(|mode| matches!(mode.mode, ModeKind::Plan)),
            };
            self.sessions.insert(
                session_id.to_string(),
                Session {
                    mapper: Mapper::new(self.terminal_output),
                    settings,
                    turn: None,
                    question: None,
                    queued: VecDeque::new(),
                },
            );
        }
        Ok(response.thread)
    }

    fn session_state(&self, session_id: &str) -> Result<&SessionSettings, RpcError> {
        self.sessions
            .get(session_id)
            .map(|session| &session.settings)
            .ok_or_else(|| RpcError::resource_not_found(format!("unknown session `{session_id}`")))
    }

    async fn resume_session(
        &mut self,
        request: acp::ResumeSessionRequest,
    ) -> Result<Value, RpcError> {
        let session_id = request.session_id.0.to_string();
        self.attach(&session_id, &request.cwd, &request.mcp_servers)
            .await?;
        let settings = self.session_state(&session_id)?;
        encode(
            &acp::ResumeSessionResponse::new()
                .modes(settings.mode_state())
                .config_options(settings.config_options()),
        )
    }

    async fn load_session(&mut self, request: acp::LoadSessionRequest) -> Result<Value, RpcError> {
        let session_id = request.session_id.0.to_string();
        let thread = self
            .attach(&session_id, &request.cwd, &request.mcp_servers)
            .await?;
        // The history goes out before the response, as the protocol asks.
        self.replay(&session_id, &thread).await?;
        let settings = self.session_state(&session_id)?;
        encode(
            &acp::LoadSessionResponse::new()
                .modes(settings.mode_state())
                .config_options(settings.config_options()),
        )
    }

    /// Sends a thread's stored items as the updates a live turn would have produced.
    async fn replay(&mut self, session_id: &str, thread: &Thread) -> Result<(), RpcError> {
        // History is shown from typed items alone and has no terminal to write to.
        let mut mapper = Mapper::new(/*terminal_output*/ false);
        if matches!(thread.history_mode, ThreadHistoryMode::Paginated) {
            let mut cursor = None;
            loop {
                let request = ClientRequest::ThreadItemsList {
                    request_id: self.request_id(),
                    params: ThreadItemsListParams {
                        thread_id: session_id.to_string(),
                        defer_images: false,
                        turn_id: None,
                        cursor,
                        limit: None,
                        sort_direction: Some(SortDirection::Asc),
                        defer_output: None,
                    },
                };
                let page: ThreadItemsListResponse = self.call(request).await?;
                for entry in &page.data {
                    self.updates(session_id, mapper.replay_item(&entry.item));
                }
                match page.next_cursor {
                    Some(next) => cursor = Some(ThreadItemsListCursor::Opaque(next)),
                    None => break,
                }
            }
        } else {
            let request = ClientRequest::ThreadRead {
                request_id: self.request_id(),
                params: ThreadReadParams {
                    thread_id: session_id.to_string(),
                    include_turns: true,
                },
            };
            let response: ThreadReadResponse = self.call(request).await?;
            for turn in &response.thread.turns {
                for item in &turn.items {
                    self.updates(session_id, mapper.replay_item(item));
                }
            }
        }
        self.updates(session_id, mapper.finish_turn(/*completed*/ true));
        Ok(())
    }

    async fn list_sessions(
        &mut self,
        request: acp::ListSessionsRequest,
    ) -> Result<Value, RpcError> {
        let request = ClientRequest::ThreadList {
            request_id: self.request_id(),
            params: ThreadListParams {
                include_attached_threads: false,
                current_account_only: false,
                cursor: request.cursor,
                limit: None,
                included_thread_ids: None,
                excluded_thread_ids: None,
                sort_key: Some(ThreadSortKey::UpdatedAt),
                sort_direction: Some(SortDirection::Desc),
                model_providers: None,
                source_kinds: None,
                originators: None,
                archived: None,
                section_id: None,
                project_id: None,
                cwd: request
                    .cwd
                    .as_deref()
                    .map(|cwd| ThreadListCwdFilter::One(path_text(cwd))),
                use_state_db_only: false,
                search_term: None,
                parent_thread_id: None,
                ancestor_thread_id: None,
                attached_to_thread_id: None,
            },
        };
        let response: ThreadListResponse = self.call(request).await?;
        let sessions = response
            .data
            .iter()
            .map(|thread| {
                let title = thread
                    .name
                    .clone()
                    .or_else(|| Some(thread.preview.clone()))
                    .filter(|title| !title.is_empty());
                acp::SessionInfo::new(
                    acp::SessionId::new(thread.id.as_str()),
                    thread.cwd.as_path().to_path_buf(),
                )
                .title(title)
            })
            .collect();
        encode(&acp::ListSessionsResponse::new(sessions).next_cursor(response.next_cursor))
    }

    async fn close_session(
        &mut self,
        request: acp::CloseSessionRequest,
    ) -> Result<Value, RpcError> {
        let session_id = request.session_id.0.to_string();
        let Some(session) = self.sessions.remove(&session_id) else {
            return Err(RpcError::resource_not_found(format!(
                "unknown session `{session_id}`"
            )));
        };
        self.child_threads.retain(|_, parent| *parent != session_id);
        self.pending_cancelled_for(&session);
        if let Some(turn) = session.turn {
            self.interrupt(&session_id, turn.turn_id.unwrap_or_default())
                .await;
            if let Some(prompt) = turn.prompt {
                self.outbound
                    .respond(&prompt, &stop(acp::StopReason::Cancelled));
            }
        }
        let request = ClientRequest::ThreadUnsubscribe {
            request_id: self.request_id(),
            params: ThreadUnsubscribeParams {
                thread_id: session_id,
            },
        };
        if let Err(err) = self.call::<ThreadUnsubscribeResponse>(request).await {
            warn!("failed to unsubscribe from the thread: {}", err.message);
        }
        Ok(json!({}))
    }

    /// Answers the prompts a closing or cancelled session still holds in its queue.
    fn pending_cancelled_for(&self, session: &Session) {
        for queued in &session.queued {
            self.outbound
                .respond(&queued.id, &stop(acp::StopReason::Cancelled));
        }
    }

    async fn apply_settings(&mut self, update: ThreadSettingsUpdateParams) -> Result<(), RpcError> {
        let request = ClientRequest::ThreadSettingsUpdate {
            request_id: self.request_id(),
            params: update,
        };
        self.call::<ThreadSettingsUpdateResponse>(request)
            .await
            .map(|_| ())
    }

    /// Selects a config option's value and returns the options as they stand afterwards.
    async fn select_option(
        &mut self,
        session_id: &str,
        config_id: &str,
        value: &str,
    ) -> Result<Vec<acp::SessionConfigOption>, RpcError> {
        let (next, update) = self
            .session_state(session_id)?
            .select(session_id, config_id, value)?;
        self.apply_settings(update).await?;
        let options = next.config_options();
        if let Some(session) = self.sessions.get_mut(session_id) {
            session.settings = next;
        }
        Ok(options)
    }

    async fn set_mode(&mut self, request: acp::SetSessionModeRequest) -> Result<Value, RpcError> {
        let session_id = request.session_id.0.to_string();
        let options = self
            .select_option(&session_id, config_options::OPTION_MODE, &request.mode_id.0)
            .await?;
        // The mode is also a config option; tell the client its value moved.
        self.update(
            &session_id,
            acp::SessionUpdate::ConfigOptionUpdate(acp::ConfigOptionUpdate::new(options)),
        );
        Ok(json!({}))
    }

    async fn set_config_option(
        &mut self,
        request: acp::SetSessionConfigOptionRequest,
    ) -> Result<Value, RpcError> {
        let session_id = request.session_id.0.to_string();
        let config_id = request.config_id.0.to_string();
        let Some(value) = request.value.as_value_id() else {
            return Err(RpcError::invalid_params(format!(
                "`{config_id}` takes one of its listed values"
            )));
        };
        let options = self
            .select_option(&session_id, &config_id, &value.0)
            .await?;
        if config_id == config_options::OPTION_MODE {
            self.update(
                &session_id,
                acp::SessionUpdate::CurrentModeUpdate(acp::CurrentModeUpdate::new(
                    acp::SessionModeId::new(&*value.0),
                )),
            );
        }
        encode(&acp::SetSessionConfigOptionResponse::new(options))
    }

    async fn prompt(&mut self, id: Value, request: acp::PromptRequest) -> Result<(), RpcError> {
        let session_id = request.session_id.0.to_string();
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return Err(RpcError::resource_not_found(format!(
                "unknown session `{session_id}`"
            )));
        };

        // The agent asked a question and waits: this prompt is the answer, and it owns the
        // rest of the turn.
        if let Some(question) = session.question.take() {
            let reply = prompt::plain_text(&request.prompt);
            let answers = encode(&questions::answers(&question.questions, &reply))?;
            match session.turn.as_mut() {
                Some(turn) => turn.prompt = Some(id),
                None => {
                    session.turn = Some(ActiveTurn {
                        turn_id: None,
                        prompt: Some(id),
                    });
                }
            }
            return self
                .client
                .resolve_server_request(question.request_id, answers)
                .await
                .map_err(|err| RpcError::internal(err.to_string()));
        }

        let input = prompt::user_input(&request.prompt)?;
        let running = session
            .turn
            .as_ref()
            .map(|turn| (turn.prompt.is_none(), turn.turn_id.clone()));
        match running {
            None => self.start_turn(&session_id, id, input).await,
            // A turn nobody owns is running: the prompt joins it and owns what follows.
            Some((true, Some(turn_id))) => {
                match self.steer(&session_id, turn_id, input.clone()).await {
                    Ok(()) => {
                        if let Some(turn) = self
                            .sessions
                            .get_mut(&session_id)
                            .and_then(|session| session.turn.as_mut())
                        {
                            turn.prompt = Some(id);
                        }
                    }
                    Err(_) => self.enqueue(&session_id, id, input),
                }
                Ok(())
            }
            Some(_) => {
                self.enqueue(&session_id, id, input);
                Ok(())
            }
        }
    }

    fn enqueue(&mut self, session_id: &str, id: Value, input: Vec<UserInput>) {
        match self.sessions.get_mut(session_id) {
            Some(session) => session.queued.push_back(QueuedPrompt { id, input }),
            None => self
                .outbound
                .respond(&id, &stop(acp::StopReason::Cancelled)),
        }
    }

    async fn start_turn(
        &mut self,
        session_id: &str,
        id: Value,
        input: Vec<UserInput>,
    ) -> Result<(), RpcError> {
        self.ensure_signed_in().await?;
        let request = ClientRequest::TurnStart {
            request_id: self.request_id(),
            params: TurnStartParams {
                thread_id: session_id.to_string(),
                input,
                ..Default::default()
            },
        };
        let response: TurnStartResponse = self.call(request).await?;
        if let Some(session) = self.sessions.get_mut(session_id) {
            session.turn = Some(ActiveTurn {
                turn_id: Some(response.turn.id),
                prompt: Some(id),
            });
        }
        Ok(())
    }

    async fn steer(
        &mut self,
        session_id: &str,
        turn_id: String,
        input: Vec<UserInput>,
    ) -> Result<(), RpcError> {
        let request = ClientRequest::TurnSteer {
            request_id: self.request_id(),
            params: TurnSteerParams {
                thread_id: session_id.to_string(),
                input,
                expected_turn_id: turn_id,
                ..Default::default()
            },
        };
        self.call::<TurnSteerResponse>(request).await.map(|_| ())
    }

    /// `_session/steering`: adds a message to the running turn. Without a running turn the
    /// message is left for the client to send as a prompt of its own.
    async fn steering(&mut self, params: Value) -> Result<Value, RpcError> {
        let request: acp::PromptRequest = parse(params)?;
        let session_id = request.session_id.0.to_string();
        let Some(session) = self.sessions.get(&session_id) else {
            return Err(RpcError::resource_not_found(format!(
                "unknown session `{session_id}`"
            )));
        };
        let turn_id = match (&session.turn, &session.question) {
            (Some(turn), None) => turn.turn_id.clone(),
            _ => None,
        };
        let Some(turn_id) = turn_id else {
            return Ok(json!({ "outcome": "promptRequired" }));
        };
        let input = prompt::user_input(&request.prompt)?;
        Ok(match self.steer(&session_id, turn_id, input).await {
            Ok(()) => json!({ "outcome": "injected" }),
            // The turn ended in between, or cannot take input now.
            Err(err) => {
                debug!("steering failed: {}", err.message);
                json!({ "outcome": "promptRequired" })
            }
        })
    }

    async fn interrupt(&mut self, thread_id: &str, turn_id: String) {
        let request = ClientRequest::TurnInterrupt {
            request_id: self.request_id(),
            params: TurnInterruptParams {
                thread_id: thread_id.to_string(),
                turn_id,
            },
        };
        if let Err(err) = self.call::<TurnInterruptResponse>(request).await {
            warn!("failed to interrupt the turn: {}", err.message);
        }
    }

    async fn cancel(&mut self, params: Value) {
        let Ok(notification) = parse::<acp::CancelNotification>(params) else {
            return;
        };
        let session_id = notification.session_id.0.to_string();
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        let queued: Vec<QueuedPrompt> = session.queued.drain(..).collect();
        let turn_id = session
            .turn
            .as_ref()
            .map(|turn| turn.turn_id.clone().unwrap_or_default());
        for prompt in queued {
            self.outbound
                .respond(&prompt.id, &stop(acp::StopReason::Cancelled));
        }
        // The prompt is answered `cancelled` when the app server reports the turn interrupted.
        if let Some(turn_id) = turn_id {
            self.interrupt(&session_id, turn_id).await;
        }
    }

    async fn permission_answered(&mut self, id: &Value, result: Result<Value, RpcError>) {
        let Some(pending) = id.as_i64().and_then(|id| self.pending.remove(&id)) else {
            debug!("ignoring a response to no request of ours: {id}");
            return;
        };
        // A client that fails the request did not let the user choose: nothing is approved.
        let selected = result
            .ok()
            .and_then(|result| permissions::selected_option(&result));
        let response = pending.approval.resolve(selected.as_deref());
        if let Err(err) = self
            .client
            .resolve_server_request(pending.request_id, response)
            .await
        {
            warn!("failed to answer an approval request: {err}");
        }
    }

    // ---- events from the app server ----

    async fn event(&mut self, event: InProcessServerEvent) {
        match event {
            InProcessServerEvent::ServerNotification(notification) => {
                self.notification(*notification).await;
            }
            InProcessServerEvent::ServerRequest(request) => self.server_request(*request).await,
            InProcessServerEvent::Lagged { skipped } => {
                warn!("dropped {skipped} app-server events");
            }
        }
    }

    /// The session a thread reports to: itself, or the session whose turn spawned it.
    fn session_for(&self, thread_id: &str) -> Option<String> {
        if self.sessions.contains_key(thread_id) {
            return Some(thread_id.to_string());
        }
        self.child_threads.get(thread_id).cloned()
    }

    async fn notification(&mut self, notification: ServerNotification) {
        match &notification {
            ServerNotification::ThreadStarted(started) => {
                if let Some(parent) = &started.thread.parent_thread_id
                    && let Some(session_id) = self.session_for(parent)
                {
                    self.child_threads
                        .insert(started.thread.id.clone(), session_id);
                }
            }
            ServerNotification::ThreadClosed(closed) => {
                self.child_threads.remove(&closed.thread_id);
            }
            ServerNotification::TurnStarted(started) => {
                if let Some(session) = self.sessions.get_mut(&started.thread_id) {
                    match session.turn.as_mut() {
                        Some(turn) => {
                            if turn.turn_id.is_none() {
                                turn.turn_id = Some(started.turn.id.clone());
                            }
                        }
                        None => {
                            session.turn = Some(ActiveTurn {
                                turn_id: Some(started.turn.id.clone()),
                                prompt: None,
                            });
                        }
                    }
                }
            }
            ServerNotification::TurnCompleted(completed) => {
                self.turn_completed(&completed.thread_id, &completed.turn)
                    .await;
            }
            ServerNotification::ServerRequestResolved(resolved) => {
                if let Some(session) = self.sessions.get_mut(&resolved.thread_id)
                    && session
                        .question
                        .as_ref()
                        .is_some_and(|question| question.request_id == resolved.request_id)
                {
                    session.question = None;
                }
                // An approval answered elsewhere (the turn was interrupted) needs no answer
                // from the client any more.
                self.pending
                    .retain(|_, pending| pending.request_id != resolved.request_id);
            }
            ServerNotification::ThreadSettingsUpdated(updated) => {
                self.settings_updated(&updated.thread_id, &updated.thread_settings);
            }
            ServerNotification::Error(error) if !error.will_retry => {
                warn!("turn error: {}", error.error.message);
            }
            ServerNotification::Warning(warning) => warn!("{}", warning.message),
            other => {
                // Only a session's own thread is shown; a subagent's work reaches the client
                // through the tool call that spawned it.
                let Some(thread_id) = mapped_thread_id(other) else {
                    return;
                };
                let updates = match self.sessions.get_mut(thread_id) {
                    Some(session) => session.mapper.notification(other),
                    None => return,
                };
                self.updates(thread_id, updates);
            }
        }
    }

    fn settings_updated(
        &mut self,
        thread_id: &str,
        thread_settings: &codex_app_server_protocol::ThreadSettings,
    ) {
        let Some(session) = self.sessions.get_mut(thread_id) else {
            return;
        };
        let mut next = session.settings.clone();
        next.model = thread_settings.model.clone();
        next.effort = thread_settings
            .effort
            .as_ref()
            .map(|effort| effort.as_str().to_string());
        next.mode = config_options::mode_for(
            thread_settings.approval_policy,
            thread_settings.approvals_reviewer,
            &thread_settings.sandbox_policy,
        );
        next.plan = matches!(thread_settings.collaboration_mode.mode, ModeKind::Plan);
        if next == session.settings {
            return;
        }
        let mode_changed = next.mode != session.settings.mode;
        let mode = next.mode;
        let options = next.config_options();
        session.settings = next;
        if mode_changed {
            self.update(
                thread_id,
                acp::SessionUpdate::CurrentModeUpdate(acp::CurrentModeUpdate::new(
                    acp::SessionModeId::new(mode),
                )),
            );
        }
        self.update(
            thread_id,
            acp::SessionUpdate::ConfigOptionUpdate(acp::ConfigOptionUpdate::new(options)),
        );
    }

    async fn turn_completed(&mut self, thread_id: &str, turn: &Turn) {
        let Some(session) = self.sessions.get_mut(thread_id) else {
            return;
        };
        if let Some(active) = &session.turn
            && active.turn_id.as_deref().is_some_and(|id| id != turn.id)
        {
            // Another turn of the thread; the one a prompt waits for is still running.
            return;
        }
        let active = session.turn.take();
        session.question = None;
        let completed = matches!(turn.status, TurnStatus::Completed);
        let updates = session.mapper.finish_turn(completed);
        let next = session.queued.pop_front();
        self.updates(thread_id, updates);

        if let Some(prompt) = active.and_then(|active| active.prompt) {
            match turn.status {
                TurnStatus::Interrupted => self
                    .outbound
                    .respond(&prompt, &stop(acp::StopReason::Cancelled)),
                TurnStatus::Failed => {
                    let message = turn
                        .error
                        .as_ref()
                        .map(|error| error.message.clone())
                        .unwrap_or_else(|| "the turn failed".to_string());
                    let unauthorized = turn.error.as_ref().is_some_and(|error| {
                        matches!(error.codex_error_info, Some(CodexErrorInfo::Unauthorized))
                    });
                    let error = if unauthorized {
                        RpcError::auth_required(message)
                    } else {
                        RpcError::internal(message)
                    };
                    self.outbound.respond_error(&prompt, &error);
                }
                TurnStatus::Completed | TurnStatus::InProgress => self
                    .outbound
                    .respond(&prompt, &stop(acp::StopReason::EndTurn)),
            }
        }

        if let Some(next) = next
            && let Err(error) = self
                .start_turn(thread_id, next.id.clone(), next.input)
                .await
        {
            self.outbound.respond_error(&next.id, &error);
        }
    }

    async fn reject(&self, request_id: RequestId, message: &str) {
        let error = JSONRPCErrorError {
            code: crate::jsonrpc::AUTH_REQUIRED,
            message: message.to_string(),
            data: None,
        };
        if let Err(err) = self.client.reject_server_request(request_id, error).await {
            warn!("failed to reject an app-server request: {err}");
        }
    }

    async fn resolve(&self, request_id: RequestId, result: Value) {
        if let Err(err) = self.client.resolve_server_request(request_id, result).await {
            warn!("failed to answer an app-server request: {err}");
        }
    }

    /// Sends a permission request to the client and remembers what its answer resolves.
    async fn ask(
        &mut self,
        request_id: RequestId,
        request: acp::RequestPermissionRequest,
        approval: PendingApproval,
    ) {
        match self.outbound.request(METHOD_REQUEST_PERMISSION, &request) {
            Some(id) => {
                self.pending.insert(
                    id,
                    PendingPermission {
                        request_id,
                        approval,
                    },
                );
            }
            None => self.resolve(request_id, approval.resolve(None)).await,
        }
    }

    async fn server_request(&mut self, request: ServerRequest) {
        match request {
            ServerRequest::CommandExecutionRequestApproval { request_id, params } => {
                let Some(session_id) = self.session_for(&params.thread_id) else {
                    return self.reject(request_id, "no session for this thread").await;
                };
                let announced = self.is_announced(&params.thread_id, &params.item_id);
                let (request, approval) =
                    permissions::command_request(&session_id, &params, announced);
                self.ask(request_id, request, approval).await;
            }
            ServerRequest::FileChangeRequestApproval { request_id, params } => {
                let Some(session_id) = self.session_for(&params.thread_id) else {
                    return self.reject(request_id, "no session for this thread").await;
                };
                let announced = self.is_announced(&params.thread_id, &params.item_id);
                let (request, approval) =
                    permissions::file_change_request(&session_id, &params, announced);
                self.ask(request_id, request, approval).await;
            }
            ServerRequest::PermissionsRequestApproval { request_id, params } => {
                let Some(session_id) = self.session_for(&params.thread_id) else {
                    return self.reject(request_id, "no session for this thread").await;
                };
                let announced = self.is_announced(&params.thread_id, &params.item_id);
                let (request, approval) =
                    permissions::permissions_request(&session_id, &params, announced);
                self.ask(request_id, request, approval).await;
            }
            ServerRequest::McpServerElicitationRequest { request_id, params } => {
                let Some(session_id) = self.session_for(&params.thread_id) else {
                    return self.reject(request_id, "no session for this thread").await;
                };
                let tool_call_id = format!("mcp-approval-{}", self.next_approval_id);
                self.next_approval_id += 1;
                match permissions::mcp_tool_request(&session_id, &tool_call_id, &params) {
                    Some((request, approval)) => self.ask(request_id, request, approval).await,
                    // A form or a link of an MCP server: nothing here can show it.
                    None => {
                        self.resolve(request_id, permissions::decline_elicitation())
                            .await;
                    }
                }
            }
            ServerRequest::ToolRequestUserInput { request_id, params } => {
                // Only a session's own thread can put a question to the user this way.
                let Some(session) = self.sessions.get_mut(&params.thread_id) else {
                    return self
                        .reject(request_id, "questions are not available here")
                        .await;
                };
                let text = questions::render(&params.questions);
                session.question = Some(PendingQuestion {
                    request_id,
                    questions: params.questions,
                });
                // The turn waits for the answer. The prompt ends here, and the user's next
                // prompt carries the answer and takes the turn over.
                let prompt = session.turn.as_mut().and_then(|turn| turn.prompt.take());
                self.update(
                    &params.thread_id,
                    acp::SessionUpdate::AgentMessageChunk(acp::ContentChunk::new(
                        acp::ContentBlock::from(text),
                    )),
                );
                if let Some(prompt) = prompt {
                    self.outbound
                        .respond(&prompt, &stop(acp::StopReason::EndTurn));
                }
            }
            other => {
                let request_id = other.id().clone();
                self.reject(request_id, "this request is not supported over ACP")
                    .await;
            }
        }
    }

    /// Whether the client already has the tool call an approval is about. A subagent's calls
    /// are never shown, so its approvals always describe themselves.
    fn is_announced(&self, thread_id: &str, item_id: &str) -> bool {
        self.sessions
            .get(thread_id)
            .is_some_and(|session| session.mapper.is_announced(item_id))
    }
}

/// The thread of a notification the mapper turns into updates.
fn mapped_thread_id(notification: &ServerNotification) -> Option<&str> {
    let thread_id = match notification {
        ServerNotification::AgentMessageDelta(n) => &n.thread_id,
        ServerNotification::PlanDelta(n) => &n.thread_id,
        ServerNotification::ReasoningSummaryTextDelta(n) => &n.thread_id,
        ServerNotification::ReasoningTextDelta(n) => &n.thread_id,
        ServerNotification::ReasoningSummaryPartAdded(n) => &n.thread_id,
        ServerNotification::RawResponseItemCompleted(n) => &n.thread_id,
        ServerNotification::ItemStarted(n) => &n.thread_id,
        ServerNotification::ItemCompleted(n) => &n.thread_id,
        ServerNotification::CommandExecutionOutputDelta(n) => &n.thread_id,
        ServerNotification::FileChangePatchUpdated(n) => &n.thread_id,
        ServerNotification::TurnPlanUpdated(n) => &n.thread_id,
        ServerNotification::ThreadTokenUsageUpdated(n) => &n.thread_id,
        ServerNotification::ThreadNameUpdated(n) => &n.thread_id,
        _ => return None,
    };
    Some(thread_id.as_str())
}
