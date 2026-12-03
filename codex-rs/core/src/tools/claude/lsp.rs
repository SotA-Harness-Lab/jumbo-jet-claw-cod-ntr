// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `LSP`: Claude Code's code intelligence tool, answered by the language servers that the
//! plugins installed in Claude Code declare.
//!
//! Nothing is delegated to a Codex tool, since Codex has no language servers: the servers
//! are run by `codex_claude_compat::lsp`, as child processes of this program, outside the
//! sandbox like MCP servers. What stays Codex's is the access to the file asked about: it is
//! looked up through the executor filesystem under the turn's sandbox, and Claude Code's
//! `Read` rules decide about it. The servers run on this machine, so the tool refuses a file
//! of a remote environment.
//!
//! The tool needs none of the other Claude tools, so it is offered with the Claude tool set
//! off too, beside Codex's own tools; Claude Code's permission rules are then not read, as
//! for every tool.
//!
//! As in Claude Code, the model is also told what a server reports about a file after an
//! edit of it: `Write` and `Edit` (Codex's `apply_patch` with the Claude tool set off) tell
//! the file's server of the edit ([`file_edited`]), and the turn loop adds what the servers
//! have reported to the conversation before each request to the model
//! ([`record_diagnostics`]).

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::Weak;

use codex_claude_compat::lsp::LspManager;
use codex_claude_compat::lsp::LspServerConfig;
use codex_claude_compat::lsp::RequestError;
use codex_claude_compat::tools::LSP;
use codex_claude_compat::tools::lsp;
use codex_claude_compat::tools::lsp::LspInput;
use codex_claude_compat::tools::lsp::LspResult;
use codex_protocol::openai_models::ConfigShellToolType;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::LspDiagnosticsEvent;
use codex_protocol::protocol::SessionSource;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSearchInfo;
use codex_tools::ToolSpec;
use serde_json::Value;
use serde_json::json;

use super::PermissionInput;
use super::ToolSwap;
use super::check_permission;
use super::environment::EnvironmentSelector;
use super::failed;
use super::files::FileTarget;
use super::output::ClaudeToolOutput;
use super::rejected;
use crate::context::ContextualUserFragment;
use crate::context::LspDiagnostics;
use crate::function_tool::FunctionCallError;
use crate::session::session::Session;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;
use crate::tools::registry::ToolExposure;

/// Offers `LSP` when a plugin in use declares a language server, as Claude Code keeps the
/// tool inactive until one is installed, with the Claude tool set on or off. It replaces no
/// Codex tool. Like Claude Code's, the tool is deferred: found through tool search when the
/// model has it, and offered directly otherwise, as Claude Code loads deferred tools when
/// its tool search is off.
pub(super) fn install(
    swap: &mut ToolSwap<'_>,
    turn_context: &TurnContext,
    environment: EnvironmentSelector,
) {
    let servers = declared_servers(turn_context);
    if servers.is_empty() {
        return;
    }
    let exposure = if turn_context.model_info().supports_search_tool
        && swap.allows(codex_tools::TOOL_SEARCH_TOOL_NAME)
    {
        ToolExposure::Deferred
    } else {
        ToolExposure::Direct
    };
    swap.add_with_exposure(LspHandler { environment }, exposure);
}

/// The language servers of the plugins in use, read once for each set of plugins: the
/// tools are set up for every turn, and the declarations change only with the plugins.
fn declared_servers(turn_context: &TurnContext) -> Arc<Vec<LspServerConfig>> {
    type Declared = HashMap<Vec<PathBuf>, Arc<Vec<LspServerConfig>>>;
    static DECLARED: LazyLock<Mutex<Declared>> = LazyLock::new(Mutex::default);
    let roots: Vec<PathBuf> = turn_context
        .config
        .claude_plugins
        .iter()
        .map(|plugin| plugin.install_path.clone())
        .collect();
    let mut declared = DECLARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(servers) = declared.get(&roots) {
        return Arc::clone(servers);
    }
    let mut servers = Vec::new();
    for root in &roots {
        let (found, warnings) =
            codex_claude_compat::lsp::plugin_lsp_servers(root, &|name| std::env::var(name).ok());
        for warning in warnings {
            tracing::warn!("{warning}");
        }
        servers.extend(found);
    }
    let servers = Arc::new(servers);
    declared.insert(roots, Arc::clone(&servers));
    servers
}

/// The servers of a session and its subagents (one tree of agents) in a workspace, as Claude
/// Code has one set for its process: another session in the same workspace has its own, and
/// is not told what this one's edits brought up. They are ended when the last session of the
/// tree lets go.
fn manager_for(
    tree: uuid::Uuid,
    workspace: &Path,
    servers: &Arc<Vec<LspServerConfig>>,
) -> Arc<LspManager> {
    type Managers = HashMap<(uuid::Uuid, PathBuf, usize), Weak<LspManager>>;
    static MANAGERS: LazyLock<Mutex<Managers>> = LazyLock::new(Mutex::default);
    // The declarations are one allocation for each set of plugins (see `declared_servers`).
    let key = (tree, workspace.to_path_buf(), Arc::as_ptr(servers) as usize);
    let mut managers = MANAGERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    managers.retain(|_, manager| manager.strong_count() > 0);
    if let Some(manager) = managers.get(&key).and_then(Weak::upgrade) {
        return manager;
    }
    let manager = Arc::new(LspManager::new(
        servers.as_ref().clone(),
        workspace.to_path_buf(),
    ));
    managers.insert(key, Arc::downgrade(&manager));
    manager
}

/// The session's hold on its workspace's servers. The last session to let go shuts them
/// down, as Claude Code shuts its servers down when it exits.
struct SessionServers(Arc<LspManager>);

impl Drop for SessionServers {
    fn drop(&mut self) {
        // The registry of managers holds them weakly: this is the last hold.
        if Arc::strong_count(&self.0) == 1
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let manager = Arc::clone(&self.0);
            runtime.spawn(async move { manager.shutdown().await });
        }
    }
}

/// The servers of the session's working directory, held by the session from its first use
/// of them; `None` when no plugin in use declares a server.
fn session_servers(session: &Session, turn_context: &TurnContext) -> Option<Arc<LspManager>> {
    let servers = declared_servers(turn_context);
    if servers.is_empty() {
        return None;
    }
    let workspace = turn_context.config.cwd.as_path();
    let tree = session.services.local_agent_runtime.tree_id();
    let held = session
        .services
        .session_extension_data
        .get_or_init::<SessionServers>(|| SessionServers(manager_for(tree, workspace, &servers)));
    Some(Arc::clone(&held.0))
}

/// Tells the language server of `file_path` that a tool changed the file: it is started if
/// need be and sent the file as it now is, and what was told about the file before is told
/// again if the server still reports it. Run in the background, as Claude Code does not wait
/// for the server: a server may take long to start. `Write` and `Edit` call it as soon as
/// they have written, before their `PostToolUse` hooks, as Claude Code's do.
pub(super) fn file_edited(invocation: &ToolInvocation, file_path: &str) {
    let Some(manager) = session_servers(&invocation.session, &invocation.turn) else {
        return;
    };
    let Ok(target) = FileTarget::resolve(invocation, file_path) else {
        return;
    };
    if target.environment.environment().is_remote() {
        return;
    }
    let path = PathBuf::from(target.native_path());
    tokio::spawn(async move { manager.file_edited(&path).await });
}

/// Before each request to the model, as Claude Code gathers its attachments before each
/// request of its loop (after a turn's input, and after each round of tool results): what the
/// language servers reported that the model was not told yet is added to the conversation as
/// Claude Code's diagnostics reminder. Nothing is waited for: a report that has not come yet
/// is told before a later request. As in Claude Code, only the main session is told (a
/// subagent's edits are reported to it), and only when the model has a shell to act on them.
pub(crate) async fn record_diagnostics(session: &Session, turn_context: &TurnContext) {
    if matches!(turn_context.session_source, SessionSource::SubAgent(_))
        || matches!(
            turn_context.model_info().shell_type,
            ConfigShellToolType::Disabled
        )
    {
        return;
    }
    let Some(manager) = session_servers(session, turn_context) else {
        return;
    };
    let Some(report) = manager.take_diagnostics() else {
        return;
    };
    let item = ContextualUserFragment::into(LspDiagnostics {
        summary: report.summary.clone(),
    });
    session
        .record_conversation_items(
            turn_context,
            turn_context.model_info(),
            std::slice::from_ref(&item),
        )
        .await;
    // The user is shown that the model was told, as Claude Code shows `Found N new diagnostic
    // issues`.
    session
        .send_event(
            turn_context,
            EventMsg::LspDiagnostics(LspDiagnosticsEvent {
                issue_count: u32::try_from(report.issues).unwrap_or(u32::MAX),
                file_count: u32::try_from(report.files).unwrap_or(u32::MAX),
                summary: report.summary,
            }),
        )
        .await;
}

struct LspHandler {
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
}

impl ToolExecutor<ToolInvocation> for LspHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(LSP)
    }

    fn spec(&self) -> ToolSpec {
        let integer = |description: &str| JsonSchema::integer(Some(description.to_string()));
        let string = |description: &str| JsonSchema::string(Some(description.to_string()));
        let mut properties = BTreeMap::from([
            (
                "operation".to_string(),
                JsonSchema::string_enum(
                    lsp::OPERATIONS
                        .iter()
                        .map(|operation| Value::String((*operation).to_string()))
                        .collect(),
                    Some(lsp::OPERATION_PARAM_DESCRIPTION.to_string()),
                ),
            ),
            (
                "filePath".to_string(),
                string(lsp::FILE_PATH_PARAM_DESCRIPTION),
            ),
            ("line".to_string(), integer(lsp::LINE_PARAM_DESCRIPTION)),
            (
                "character".to_string(),
                integer(lsp::CHARACTER_PARAM_DESCRIPTION),
            ),
            ("query".to_string(), string(lsp::QUERY_PARAM_DESCRIPTION)),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: LSP.to_string(),
            description: lsp::DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(
                    ["operation", "filePath", "line", "character"]
                        .map(str::to_string)
                        .to_vec(),
                ),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    /// What tool search finds it by: Claude Code's search hint for it.
    fn search_info(&self) -> Option<ToolSearchInfo> {
        ToolSearchInfo::from_spec(
            "LSP code intelligence (definitions, references, symbols, hover)".to_string(),
            self.spec(),
            /*source_info*/ None,
        )
    }

    fn handle<'a>(&'a self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'a>
    where
        ToolInvocation: 'a,
    {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for LspHandler {
    /// Takes a `PreToolUse` hook's input only when the tool can read it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started.
    fn with_updated_hook_input(
        &self,
        invocation: ToolInvocation,
        updated_input: serde_json::Value,
    ) -> Result<ToolInvocation, FunctionCallError> {
        super::with_validated_hook_input(
            Some(self.environment),
            invocation,
            updated_input,
            |arguments| LspInput::parse(arguments).map_err(|message| rejected(&message)),
        )
    }

    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment.environments_for_input(LSP, invocation)
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl LspHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let arguments = self.environment.arguments(LSP, &invocation)?;
        let input = LspInput::parse(arguments).map_err(|message| rejected(&message))?;
        let target = FileTarget::resolve(&invocation, &input.file_path)?;
        if target.environment.environment().is_remote() {
            return Err(rejected(
                "LSP servers run on this machine and cannot be asked about a file of a remote environment.",
            ));
        }
        match target.metadata().await? {
            None => {
                return Err(rejected(&format!(
                    "File does not exist: {}",
                    input.file_path
                )));
            }
            Some(metadata) if !metadata.is_file => {
                return Err(rejected(&format!(
                    "Path is not a file: {}",
                    input.file_path
                )));
            }
            Some(_) => {}
        }
        let path = target.native_path();
        let _permission =
            check_permission(&invocation, LSP, PermissionInput::ReadPath(&path)).await?;

        let Some(servers) = session_servers(&invocation.session, &invocation.turn) else {
            return Err(failed("No LSP server is declared by the plugins in use."));
        };
        let cwd = target.cwd_display();
        // A server may take long to start or to answer: the user's interrupt ends the wait
        // (the request is then cancelled at the server).
        tokio::select! {
            () = invocation.cancellation_token.cancelled() => {
                Err(failed("The LSP request was interrupted."))
            }
            output = answer(&servers, &input, Path::new(&path), &cwd) => {
                Ok(boxed_tool_output(output))
            }
        }
    }
}

/// Asks the file's server and formats its answer, or the reason there is none, as Claude
/// Code does.
async fn answer(
    manager: &LspManager,
    input: &LspInput,
    path: &Path,
    cwd: &str,
) -> ClaudeToolOutput {
    let uri = codex_claude_compat::lsp::file_uri(path);
    let (method, params) = input.request(&uri);
    let mut result = match manager.request(path, method, params).await {
        Ok(result) => result,
        Err(error) => return unanswered(input, error),
    };
    if let Some(calls_method) = input.calls_method() {
        // The calls are asked about the first item the position has.
        let Some(item) = result.as_array().and_then(|items| items.first()).cloned() else {
            let mut none = LspResult::message(input, lsp::NO_CALL_HIERARCHY_ITEM.to_string());
            none.tool_response["resultCount"] = json!(0);
            none.tool_response["fileCount"] = json!(0);
            return ClaudeToolOutput::new(none.text, none.tool_response);
        };
        result = match manager
            .request(path, calls_method, json!({"item": item}))
            .await
        {
            Ok(result) => result,
            Err(error) => return unanswered(input, error),
        };
    }
    let located = lsp::location_paths(&input.operation, &result);
    if !located.is_empty() {
        let ignored = codex_claude_compat::lsp::git_ignored_paths(Path::new(cwd), &located).await;
        result = lsp::without_ignored(&input.operation, result, &ignored);
    }
    let formatted = lsp::format_result(input, &result, cwd);
    ClaudeToolOutput::new(formatted.text, formatted.tool_response)
}

/// The result of a call the server did not answer. A server that cannot be started is an
/// error result, as in Claude Code (newer versions); the rest is told as a result.
fn unanswered(input: &LspInput, error: RequestError) -> ClaudeToolOutput {
    let operation = &input.operation;
    let (text, is_error) = match error {
        RequestError::NoServer => (lsp::no_server_message(&input.file_path), false),
        RequestError::TooLarge(bytes) => (lsp::too_large_message(bytes), false),
        RequestError::Start(message) => (format!("Error performing {operation}: {message}"), true),
        RequestError::Request(message) => {
            (format!("Error performing {operation}: {message}"), false)
        }
    };
    let result = LspResult::message(input, text);
    if is_error {
        ClaudeToolOutput::error(result.text, result.tool_response)
    } else {
        ClaudeToolOutput::new(result.text, result.tool_response)
    }
}
