// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Agent`: Claude Code's subagent tool (called `Task` before).
//!
//! Delegated: starting the agent, to Codex's `spawn_agent` runtime of the turn's multi-agent
//! version (roles, models, depth and thread limits, sandbox inheritance, TUI events), and
//! waiting for it, through Codex's agent status subscription that `wait_agent` uses; a
//! background agent's result reaches the conversation through Codex's completion notice.
//! Added: Claude Code's parameters, its description listing the agent types, the mapping of
//! `subagent_type` to a role or, for `fork`, to Codex's full-history fork (while
//! `CLAUDE_CODE_FORK_SUBAGENT` leaves fork mode on), and its result texts. The tool takes
//! the place `spawn_agent` has in the turn: its exposure to code mode and its review before
//! dispatch. `SendMessage` continues the agents it starts; the other agent tools stay
//! Codex's.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use codex_claude_compat::HooksModConfig;
use codex_claude_compat::tools::AGENT;
use codex_claude_compat::tools::agent;
use codex_claude_compat::tools::agent::AgentType;
use codex_claude_compat::tools::agent::DescriptionOptions;
use codex_claude_compat::tools::agent::ToolList;
use codex_features::Feature;
use codex_protocol::ThreadId;
use codex_protocol::openai_models::ModelPreset;
use codex_protocol::protocol::AgentStatus;
use codex_protocol::protocol::MultiAgentVersion;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::PermissionInput;
use super::ToolSwap;
use super::ask_user_question::output_json;
use super::check_permission;
use super::failed;
use super::output::ClaudeToolOutput;
use super::parse_claude_arguments;
use super::skill::preloaded_skills;
use super::subagent_tools::list_entry;
use super::subagent_tools::role_locked_settings;
use super::subagent_tools::role_subagent;
use super::subagent_tools::role_tool_list;
use crate::agent::LocalAgentControl;
use crate::agent::agent_resolver::resolve_agent_target;
use crate::agent::role::DEFAULT_ROLE_NAME;
use crate::agent::status::is_final;
use crate::config::Config;
use crate::function_tool::FunctionCallError;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolCallSource;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::handlers::multi_agents_spec::MULTI_AGENT_V1_NAMESPACE;
use crate::tools::handlers::multi_agents_spec::spawn_agent_models_description;
use crate::tools::handlers::multi_agents_spec::spawn_service_tier_schema;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;
use crate::tools::registry::ToolExposure;

/// Offers `Agent` in place of `spawn_agent`, when the turn has the multi-agent tools.
pub(super) fn install(swap: &mut ToolSwap<'_>, turn_context: &TurnContext) {
    let version = turn_context.multi_agent_version;
    let spawn_agent = match version {
        MultiAgentVersion::V1 => ToolName::namespaced(MULTI_AGENT_V1_NAMESPACE, "spawn_agent"),
        MultiAgentVersion::V2 => ToolName::new(
            turn_context.config.multi_agent_v2.tool_namespace.clone(),
            "spawn_agent",
        ),
        // V3 workers report through their own tool and cannot end with a final answer, which
        // `Agent` waits for: the turn keeps Codex's own tools.
        MultiAgentVersion::Disabled | MultiAgentVersion::V3 => return,
    };
    // What the turn decided for `spawn_agent` holds for the tool that stands for it.
    let Some((spawn_exposure, native_review)) = swap
        .registry
        .registered_tool(&spawn_agent)
        .map(|tool| (tool.exposure, tool.native_review))
    else {
        return;
    };
    let Some(spawn_agent) = swap.take_named(spawn_agent) else {
        return;
    };
    let (mut agent_types, roles) = agent_types(&turn_context.config);
    // A session run as a Claude Code subagent offers only the types its `Agent(...)` names.
    if let Some(allowed) = crate::claude_session_agent::turn_allowed_agent_types(turn_context) {
        agent_types.retain(|agent_type| allowed.contains(&agent_type.name));
    }
    let multi_agent_v2 = &turn_context.config.multi_agent_v2;
    let model_overrides =
        version != MultiAgentVersion::V2 || multi_agent_v2.expose_spawn_agent_model_overrides;
    let catalog_in_context = turn_context
        .config
        .features
        .enabled(Feature::ModelCatalogInContext);
    let handler = AgentHandler {
        spawn_agent,
        version,
        agent_types,
        roles,
        model_overrides,
        service_tier: model_overrides && multi_agent_v2.expose_spawn_agent_service_tier,
        models: models_listing(
            model_overrides,
            catalog_in_context,
            &turn_context.available_models,
            version,
        ),
        usage_hint: multi_agent_v2.usage_hint_text.clone(),
        fork_mode: agent::fork_mode_enabled(
            crate::claude_env::claude_env_lookup(&turn_context.config)(agent::FORK_SUBAGENT_ENV)
                .as_deref(),
        ),
    };
    swap.registry.register_trusted_with_native_review(
        Arc::new(handler),
        agent_exposure(version, spawn_exposure),
        native_review,
    );
}

/// The models an agent can run on, as `spawn_agent`'s description lists them and where it
/// does: in a turn that offers `model`, unless the model catalog is put into the
/// conversation instead (the feature `ModelCatalogInContext`).
fn models_listing(
    model_overrides: bool,
    catalog_in_context: bool,
    available_models: &[ModelPreset],
    version: MultiAgentVersion,
) -> Option<String> {
    (model_overrides && !catalog_in_context)
        .then(|| spawn_agent_models_description(available_models, version))
}

/// How `Agent` is shown, from how the turn shows `spawn_agent`. Under multi-agent v2 that
/// follows `multi_agent_v2.non_code_mode_only` (and the model's own setting): the tool is
/// offered to the model, and to code mode only where `spawn_agent` is. Under v1
/// `spawn_agent` may be left to tool search, which `Agent`, one of the tools the others
/// refer to by name, is not.
fn agent_exposure(version: MultiAgentVersion, spawn_agent: ToolExposure) -> ToolExposure {
    match (version, spawn_agent) {
        (MultiAgentVersion::V2, ToolExposure::Direct | ToolExposure::DirectModelOnly) => {
            spawn_agent
        }
        _ => ToolExposure::Direct,
    }
}

/// The agent types offered to the model, after Claude Code's list, and the names of every
/// role. Codex's default role is offered as Claude Code's `general-purpose`, unless a role
/// has that name.
fn agent_types(config: &Config) -> (Vec<AgentType>, BTreeSet<String>) {
    let mut roles = crate::agent::role::built_in_configs()
        .iter()
        .chain(config.agent_roles.iter())
        .map(|(name, role)| (name.as_str(), role))
        .collect::<BTreeMap<_, _>>();
    let names = roles.keys().map(ToString::to_string).collect();
    let mut agent_types = Vec::new();
    if !roles.contains_key(agent::GENERAL_PURPOSE) {
        roles.remove(DEFAULT_ROLE_NAME);
        agent_types.push(AgentType {
            name: agent::GENERAL_PURPOSE.to_string(),
            description: agent::GENERAL_PURPOSE_DESCRIPTION.to_string(),
            tools: ToolList::default(),
            locked: Default::default(),
        });
    }
    agent_types.extend(roles.into_iter().map(|(name, role)| AgentType {
        name: name.to_string(),
        description: role.description.clone().unwrap_or_default(),
        tools: role_tool_list(role).unwrap_or_default(),
        locked: role_locked_settings(role),
    }));
    (agent_types, names)
}

struct AgentHandler {
    spawn_agent: Arc<dyn CoreToolRuntime>,
    version: MultiAgentVersion,
    agent_types: Vec<AgentType>,
    roles: BTreeSet<String>,
    /// Whether the model is offered `model` and `effort`: always under multi-agent v1,
    /// under v2 as `multi_agent_v2.expose_spawn_agent_model_overrides` says. Where it is
    /// not, a call's `model` is ignored; `effort` is still taken, since a `context: fork`
    /// skill hands its own effort to this tool.
    model_overrides: bool,
    /// Whether the model is offered `service_tier`, as `spawn_agent` is: where it is offered
    /// `model`, and `multi_agent_v2.expose_spawn_agent_service_tier` is set.
    service_tier: bool,
    /// The models `model` may name, where the description lists them.
    models: Option<String>,
    /// `multi_agent_v2.usage_hint_text`, the user's own guidance on delegating.
    usage_hint: Option<String>,
    /// Whether `subagent_type: "fork"` forks the caller: Claude Code's fork mode, on unless
    /// `CLAUDE_CODE_FORK_SUBAGENT` turns it off.
    fork_mode: bool,
}

impl AgentHandler {
    /// Whether the call asks for a fork of the caller.
    fn is_fork(&self, subagent_type: Option<&str>) -> bool {
        self.offers_fork() && agent::is_fork(subagent_type, |name| self.roles.contains(name))
    }

    /// Whether the turn offers `subagent_type: "fork"`: in fork mode, unless a role has the
    /// name.
    fn offers_fork(&self) -> bool {
        self.fork_mode && !self.roles.contains(agent::FORK)
    }

    /// Whether agents have names the model may choose (the task names of multi-agent v2).
    fn names_agents(&self) -> bool {
        self.version == MultiAgentVersion::V2
    }
}

/// Claude Code's input; its team, isolation and permission-mode fields are not offered and
/// are ignored when sent.
#[derive(Deserialize)]
struct AgentArgs {
    description: String,
    prompt: String,
    subagent_type: Option<String>,
    model: Option<String>,
    /// Claude Code's name for the agent, used as its task name under multi-agent v2.
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    run_in_background: bool,
    /// Claude Code's effort level (`low` to `max`), offered to the model and set by a
    /// `context: fork` skill run through this tool.
    #[serde(default)]
    effort: Option<String>,
    /// Codex's service tier for this agent (`default`, or a tier its model supports), as
    /// `spawn_agent` takes it.
    #[serde(default)]
    service_tier: Option<String>,
}

impl ToolExecutor<ToolInvocation> for AgentHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(AGENT)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "description".to_string(),
                JsonSchema::string(Some(agent::DESCRIPTION_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "prompt".to_string(),
                JsonSchema::string(Some(agent::PROMPT_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "subagent_type".to_string(),
                JsonSchema::string(Some(agent::SUBAGENT_TYPE_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "model".to_string(),
                JsonSchema::string(Some(agent::MODEL_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "run_in_background".to_string(),
                JsonSchema::boolean(Some(agent::RUN_IN_BACKGROUND_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "effort".to_string(),
                JsonSchema::string_enum(
                    agent::EFFORT_LEVELS
                        .iter()
                        .map(|level| json!(level))
                        .collect(),
                    Some(agent::EFFORT_PARAM_DESCRIPTION.to_string()),
                ),
            ),
        ]);
        // A parameter the turn cannot use is not offered.
        if !self.model_overrides {
            properties.remove("model");
            properties.remove("effort");
        }
        if self.service_tier {
            properties.insert("service_tier".to_string(), spawn_service_tier_schema());
        }
        if self.names_agents() {
            properties.insert(
                "name".to_string(),
                JsonSchema::string(Some(agent::NAME_PARAM_DESCRIPTION.to_string())),
            );
        }
        ToolSpec::Function(ResponsesApiTool {
            name: AGENT.to_string(),
            description: agent::description(
                &self.agent_types,
                &DescriptionOptions {
                    fork: self.offers_fork(),
                    models: self.models.as_deref(),
                    usage_hint: self.usage_hint.as_deref(),
                },
            ),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["description".to_string(), "prompt".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for AgentHandler {
    /// Takes a `PreToolUse` hook's input only when the tool can read it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started.
    fn with_updated_hook_input(
        &self,
        invocation: &ToolInvocation,
        updated_input: serde_json::Value,
    ) -> Result<ToolPayload, FunctionCallError> {
        super::with_validated_hook_input(None, invocation, updated_input, |arguments| {
            super::claude_input::<AgentArgs>(AGENT, arguments)
        })
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl AgentHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let args: AgentArgs = parse_claude_arguments(AGENT, &invocation)?;
        let _permission = check_permission(
            &invocation,
            AGENT,
            PermissionInput::Content(args.subagent_type.as_deref().unwrap_or("general-purpose")),
        )
        .await?;
        // A fork is the caller over again: it takes no role, as Codex's full-history fork
        // inherits the caller's agent type.
        let fork = self.is_fork(args.subagent_type.as_deref());
        if !fork
            && let Some(allowed) =
                crate::claude_session_agent::turn_allowed_agent_types(&invocation.step_context.turn)
        {
            let requested = args
                .subagent_type
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or(agent::GENERAL_PURPOSE);
            if !allowed.iter().any(|name| name == requested) {
                return Err(failed(agent::unknown_agent_type_message(
                    requested,
                    &self.agent_types,
                )));
            }
        }
        let role = if fork {
            None
        } else {
            agent::role_for(args.subagent_type.as_deref(), |name| {
                self.roles.contains(name)
            })
        };
        if let Some(role) = role
            && !self.roles.contains(role)
        {
            return Err(failed(agent::unknown_agent_type_message(
                role,
                &self.agent_types,
            )));
        }
        // As Claude Code does, an agent whose `tools` names none of the tools there are is
        // not started.
        if let Some(role) = role
            && let Some(agent_type) = self
                .agent_types
                .iter()
                .find(|agent_type| agent_type.name == role)
        {
            let available = invocation
                .step_context
                .tool_router
                .registered_tool_names()
                .map(|name| list_entry(&name))
                .collect::<Vec<_>>();
            if let Some(entries) = agent_type.tools.unresolved_entries(&available) {
                return Err(failed(agent::zero_tools_message(role, &entries)));
            }
        }

        let control = invocation
            .session
            .services
            .local_agent_runtime
            .control(invocation.session.session_id());
        let (agent_id, thread_id) = self.spawn(&invocation, &args, role, fork).await?;
        if args.run_in_background {
            // A finished V1 agent holds one of the session's few agent threads until it is
            // closed, and nothing in Claude Code's tool set asks the model to close one, so
            // a background agent is closed once its result has reached the conversation;
            // `SendMessage` opens it again.
            if self.version == MultiAgentVersion::V1 {
                close_when_finished(control, thread_id);
            }
            return Ok(boxed_tool_output(ClaudeToolOutput::new(
                agent::async_launched_text(&agent_id),
                json!({
                    "status": "async_launched",
                    "agentId": agent_id,
                    "description": args.description,
                    "prompt": args.prompt,
                }),
            )));
        }

        // A finished V1 agent keeps its thread slot until it is closed; Claude Code's
        // subagent ends with its answer, or when the call is interrupted.
        let close = (self.version == MultiAgentVersion::V1).then(|| CloseOnDrop {
            control: Some(control.clone()),
            thread_id,
        });
        let status = final_status(&control, thread_id).await;
        if let Some(close) = close {
            close.close().await;
        }
        match status {
            AgentStatus::Completed(message) => {
                // The report comes under a header that marks it as the subagent's output, and
                // with how to continue the agent, unless its type answers once. Hooks, code
                // mode and a `context: fork` skill take the report itself.
                let report = agent::completed_text(message.as_deref());
                let text = agent::completed_result_text(
                    message.as_deref(),
                    agent::is_continued(role).then_some(agent_id.as_str()),
                );
                Ok(boxed_tool_output(
                    ClaudeToolOutput::new(
                        text,
                        json!({
                            "status": "completed",
                            "agentId": agent_id,
                            "content": [{ "type": "text", "text": report }],
                            "prompt": args.prompt,
                        }),
                    )
                    .with_code_mode_result(Some(json!(report))),
                ))
            }
            AgentStatus::Errored(error) => Err(failed(error)),
            other => Err(failed(format!(
                "Agent {agent_id} ended without a result ({other:?})"
            ))),
        }
    }

    /// Starts the agent through Codex's `spawn_agent`; returns the id the model may use for
    /// it and its thread.
    async fn spawn(
        &self,
        invocation: &ToolInvocation,
        args: &AgentArgs,
        role: Option<&str>,
        fork: bool,
    ) -> Result<(String, ThreadId), FunctionCallError> {
        let mut arguments = Map::new();
        let subagent = role
            .and_then(|role| {
                crate::agent::role::resolve_role_config(&invocation.step_context.turn.config, role)
            })
            .and_then(role_subagent);
        // As in Claude Code, the skills the subagent names come with the prompt, in full.
        let preloaded = match (role, &subagent) {
            (Some(role), Some(subagent)) => {
                preloaded_skills(invocation, role, &subagent.skills).await
            }
            _ => Vec::new(),
        };
        let message = std::iter::once(args.prompt.clone())
            .chain(preloaded)
            .collect::<Vec<_>>()
            .join("\n\n");
        arguments.insert("message".to_string(), json!(message));
        if let Some(role) = role {
            arguments.insert("agent_type".to_string(), json!(role));
        }
        // A fork runs on the caller's model at the caller's effort, whatever the call says.
        let requested_model = args
            .model
            .as_deref()
            .filter(|_| self.model_overrides && !fork);
        if let Some(model) = spawn_model(
            &invocation.step_context.turn.config.mod_config.hooks,
            requested_model,
            subagent
                .as_ref()
                .and_then(|subagent| subagent.model.as_deref()),
        ) {
            arguments.insert("model".to_string(), json!(model));
        }
        // The call's effort, else the subagent's own, else `CLAUDE_CODE_SUBAGENT_EFFORT`, the
        // default Claude Code's environment sets for subagents; a Codex role keeps its own.
        let takes_default = match (role, &subagent) {
            (None, _) => !fork,
            (Some(_), Some(subagent)) => subagent.effort.is_none(),
            (Some(_), None) => false,
        };
        let default_effort = || {
            takes_default
                .then(|| {
                    crate::claude_env::claude_env_lookup(&invocation.step_context.turn.config)(
                        "CLAUDE_CODE_SUBAGENT_EFFORT",
                    )
                })
                .flatten()
        };
        if let Some(effort) = args
            .effort
            .clone()
            .filter(|_| !fork)
            .or_else(default_effort)
            .as_deref()
            .and_then(codex_claude_compat::codex_effort)
        {
            arguments.insert("reasoning_effort".to_string(), json!(effort));
        }
        // Unlike the model, a tier leaves the conversation as it is, so a fork takes it too,
        // as `spawn_agent` gives it to a full-history fork.
        if let Some(tier) = args
            .service_tier
            .as_deref()
            .map(str::trim)
            .filter(|tier| self.service_tier && !tier.is_empty())
        {
            arguments.insert("service_tier".to_string(), json!(tier));
        }
        let source = if self.version == MultiAgentVersion::V2 {
            arguments.insert(
                "task_name".to_string(),
                json!(agent::chosen_task_name(
                    args.name.as_deref(),
                    &args.description,
                    &invocation.call_id
                )),
            );
            arguments.insert("fork_turns".to_string(), json!(fork_turns(fork)));
            // The prompt is the model's plain text, not a message encrypted for transport.
            ToolCallSource::DirectPlaintextMessage
        } else {
            if fork {
                arguments.insert("fork_context".to_string(), json!(true));
            }
            invocation.source.clone()
        };
        let payload = ToolPayload::Function {
            arguments: Value::Object(arguments).to_string(),
        };
        let output = self
            .spawn_agent
            .handle(ToolInvocation {
                payload: payload.clone(),
                source,
                ..invocation.clone()
            })
            .await?;
        let spawned = output_json(output.as_ref(), &payload).unwrap_or(Value::Null);
        let field = |name: &str| {
            spawned
                .get(name)
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        if self.version == MultiAgentVersion::V2 {
            let task_name = field("task_name")
                .ok_or_else(|| failed("spawn_agent did not name the new agent"))?;
            let thread_id = resolve_agent_target(
                &invocation.session,
                &invocation.step_context.turn,
                &task_name,
            )
            .await?;
            Ok((task_name, thread_id))
        } else {
            let agent_id = field("agent_id")
                .ok_or_else(|| failed("spawn_agent did not name the new agent"))?;
            let thread_id = ThreadId::from_string(&agent_id)
                .map_err(|err| failed(format!("invalid agent id {agent_id}: {err:?}")))?;
            Ok((agent_id, thread_id))
        }
    }
}

/// `spawn_agent`'s `fork_turns` under multi-agent v2: the caller's whole history for a fork,
/// none of it for a fresh agent.
fn fork_turns(fork: bool) -> &'static str {
    if fork { "all" } else { "none" }
}

/// The model to start the agent on, as Claude Code picks it: the call's `model`, then the
/// subagent's own, then (`None`) the parent's. A Claude model name is mapped to a Codex model
/// by `[hooks.models]` of `ccn-config.toml`; the call's `model` is otherwise passed on as a
/// model name Codex knows, while a subagent's that the table does not map, or `inherit`, is
/// left out.
fn spawn_model(
    hooks: &HooksModConfig,
    requested: Option<&str>,
    subagent: Option<&str>,
) -> Option<String> {
    let mapped = |model: &str| {
        (!model.eq_ignore_ascii_case("inherit"))
            .then(|| hooks.model_for(Some(model)))
            .flatten()
            .map(str::to_string)
    };
    if let Some(requested) = requested.map(str::trim).filter(|model| !model.is_empty()) {
        return Some(mapped(requested).unwrap_or_else(|| requested.to_string()));
    }
    subagent
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .and_then(mapped)
}

/// The agent's status once it is final, followed through Codex's status subscription as
/// `wait_agent` follows it.
async fn final_status(control: &LocalAgentControl, thread_id: ThreadId) -> AgentStatus {
    if let Ok(mut updates) = control.subscribe_status(thread_id).await {
        while let Some(Ok(snapshot)) = updates.next().await {
            if let Some(status) = snapshot.status()
                && is_final(status)
            {
                return status.clone();
            }
        }
    }
    control.get_status(thread_id).await
}

/// How long a finished background agent waits for Codex's completion watcher before it is
/// closed anyway; the watcher reads one status change and injects one notice.
pub(super) const COMPLETION_WATCHER_LIMIT: Duration = Duration::from_secs(60);

/// Closes a background V1 agent once it has finished, so that it gives back its thread slot
/// as a foreground one does. Its result still reaches the conversation through Codex's
/// completion notice: the close waits until the completion watcher has injected it. The
/// final status is kept before the close, so that `wait_agent` on the agent still returns it.
pub(super) fn close_when_finished(control: LocalAgentControl, thread_id: ThreadId) {
    let Ok(membership) = control.runtime.admit_start() else {
        return;
    };
    let teardown = membership.into_teardown_guard("claude_agent_close", Some(thread_id));
    tokio::spawn(async move {
        let status = tokio::select! {
            biased;
            _ = control.runtime.shutdown.cancelled() => None,
            status = final_status(&control, thread_id) => Some(status),
        };
        if let Some(status @ (AgentStatus::Completed(_) | AgentStatus::Errored(_))) = status {
            // Closing turns the status into `Shutdown` and removes the thread; the
            // completion notice takes the final status first.
            let watcher = control.wait_for_completion_watcher(thread_id, COMPLETION_WATCHER_LIMIT);
            let noticed = tokio::select! {
                biased;
                _ = control.runtime.shutdown.cancelled() => None,
                noticed = watcher => Some(noticed),
            };
            if let Some(noticed) = noticed {
                if !noticed {
                    tracing::debug!(
                        "closing background agent {thread_id} before its completion notice"
                    );
                }
                control.record_closed_result(thread_id, status);
                let _ = control.close_agent(thread_id).await;
            }
        }
        teardown.complete();
    });
}

/// Closes a foreground V1 agent: awaited once its result is in, or, when the call is
/// dropped before (an interrupted turn), started in the background.
struct CloseOnDrop {
    control: Option<LocalAgentControl>,
    thread_id: ThreadId,
}

impl CloseOnDrop {
    async fn close(mut self) {
        if let Some(control) = self.control.take() {
            let _ = control.close_agent(self.thread_id).await;
        }
    }
}

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        if let Some(control) = self.control.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let thread_id = self.thread_id;
            runtime.spawn(async move {
                let _ = control.close_agent(thread_id).await;
            });
        }
    }
}

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;
