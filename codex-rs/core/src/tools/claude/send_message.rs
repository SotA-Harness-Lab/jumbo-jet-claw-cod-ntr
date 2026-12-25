// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `SendMessage`: Claude Code's tool for messaging another agent, offered to continue an
//! agent the `Agent` tool started, by the agentId (or, under multi-agent v2, the name) its
//! result gave.
//!
//! Delegated: under multi-agent v1, reopening a closed agent to Codex's `resume_agent` and
//! delivering the message to `send_input`; under v2, both to `followup_task`. The agent's
//! new result reaches the conversation through Codex's completion notice, as a background
//! agent's does. Added: Claude Code's parameters and result texts, and closing a resumed v1
//! agent again once it has finished, as `Agent` closes a background one.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use codex_claude_compat::tools::SEND_MESSAGE;
use codex_claude_compat::tools::send_message;
use codex_claude_compat::tools::send_message::StoppedStatus;
use codex_protocol::ThreadId;
use codex_protocol::protocol::AgentStatus;
use codex_protocol::protocol::MultiAgentVersion;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::PermissionInput;
use super::ToolSwap;
use super::agent::COMPLETION_WATCHER_LIMIT;
use super::agent::close_when_finished;
use super::check_permission;
use super::delegated;
use super::failed;
use super::output::ClaudeToolOutput;
use super::parse_claude_arguments;
use super::rejected;
use crate::agent::LocalAgentControl;
use crate::agent::agent_resolver::resolve_agent_target;
use crate::agent::status::is_final;
use crate::function_tool::FunctionCallError;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolCallSource;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::handlers::multi_agents_spec::MULTI_AGENT_V1_NAMESPACE;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::NativeReview;
use crate::tools::registry::ToolExecutor;
use crate::tools::registry::ToolExposure;
use crate::tools::registry::ToolRegistry;

/// Offers `SendMessage` beside `Agent`, when the turn has the Codex tools it delegates to,
/// and takes those out of what the model is offered: `SendMessage` stands for them. The
/// other agent tools stay offered as they are.
pub(super) fn install(swap: &mut ToolSwap<'_>, turn_context: &TurnContext) {
    if swap
        .registry
        .registered_tool(&ToolName::plain(codex_claude_compat::tools::AGENT))
        .is_none()
    {
        return;
    }
    let (delivery, (exposure, native_review), replaced) = match turn_context.multi_agent_version {
        MultiAgentVersion::V1 => {
            let tool = |name| ToolName::namespaced(MULTI_AGENT_V1_NAMESPACE, name);
            let Some((send_input, policy)) = runtime(swap.registry, &tool("send_input")) else {
                return;
            };
            let Some((resume_agent, _)) = runtime(swap.registry, &tool("resume_agent")) else {
                return;
            };
            (
                Delivery::V1 {
                    send_input,
                    resume_agent,
                },
                policy,
                vec![tool("send_input"), tool("resume_agent")],
            )
        }
        MultiAgentVersion::V2 => {
            let name = ToolName::new(
                turn_context.config.multi_agent_v2.tool_namespace.clone(),
                "followup_task",
            );
            let Some((followup_task, policy)) = runtime(swap.registry, &name) else {
                return;
            };
            (Delivery::V2 { followup_task }, policy, vec![name])
        }
        MultiAgentVersion::Disabled | MultiAgentVersion::V3 => return,
    };
    for name in replaced {
        swap.take_named(name);
    }
    // Offered to the model, and to code mode unless the tool it delegates to is kept from it;
    // never left to tool search, since `Agent`'s results name it.
    let exposure = match exposure {
        ToolExposure::DirectModelOnly => ToolExposure::DirectModelOnly,
        _ => ToolExposure::Direct,
    };
    swap.registry.register_trusted_with_native_review(
        Arc::new(SendMessageHandler { delivery }),
        exposure,
        native_review,
    );
}

/// A Codex tool's runtime, exposure and review, left in the registry.
fn runtime(
    registry: &ToolRegistry,
    name: &ToolName,
) -> Option<(Arc<dyn CoreToolRuntime>, (ToolExposure, NativeReview))> {
    registry.registered_tool(name).map(|tool| {
        (
            Arc::clone(&tool.runtime),
            (tool.exposure, tool.native_review),
        )
    })
}

/// The Codex tools a message goes through.
enum Delivery {
    V1 {
        send_input: Arc<dyn CoreToolRuntime>,
        resume_agent: Arc<dyn CoreToolRuntime>,
    },
    V2 {
        followup_task: Arc<dyn CoreToolRuntime>,
    },
}

struct SendMessageHandler {
    delivery: Delivery,
}

/// Claude Code's input. `message` may be a structured message there, for agent teams,
/// which this tool refuses; `summary`, a preview for Claude Code's interface, is taken and
/// not used.
#[derive(Deserialize)]
struct SendMessageArgs {
    to: String,
    message: Value,
}

impl ToolExecutor<ToolInvocation> for SendMessageHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(SEND_MESSAGE)
    }

    fn spec(&self) -> ToolSpec {
        let properties = BTreeMap::from([
            (
                "to".to_string(),
                JsonSchema::string(Some(send_message::TO_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "summary".to_string(),
                JsonSchema::string(Some(send_message::SUMMARY_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "message".to_string(),
                JsonSchema::string(Some(send_message::MESSAGE_PARAM_DESCRIPTION.to_string())),
            ),
        ]);
        ToolSpec::Function(ResponsesApiTool {
            name: SEND_MESSAGE.to_string(),
            description: send_message::description(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["to".to_string(), "message".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for SendMessageHandler {
    fn with_updated_hook_input(
        &self,
        invocation: &ToolInvocation,
        updated_input: Value,
    ) -> Result<ToolPayload, FunctionCallError> {
        super::with_validated_hook_input(None, invocation, updated_input, |arguments| {
            super::claude_input::<SendMessageArgs>(SEND_MESSAGE, arguments)
        })
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl SendMessageHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let args: SendMessageArgs = parse_claude_arguments(SEND_MESSAGE, &invocation)?;
        let to = args.to.trim();
        if to.is_empty() {
            return Err(rejected(send_message::EMPTY_TO_MESSAGE));
        }
        let Value::String(message) = &args.message else {
            return Err(failed(send_message::STRUCTURED_MESSAGE));
        };
        if send_message::is_broadcast(to) {
            return Err(failed(send_message::BROADCAST_MESSAGE));
        }
        let _permission =
            check_permission(&invocation, SEND_MESSAGE, PermissionInput::Tool).await?;
        let control = invocation
            .session
            .services
            .local_agent_runtime
            .control(invocation.session.session_id());
        let text = match &self.delivery {
            Delivery::V1 {
                send_input,
                resume_agent,
            } => {
                let thread_id = ThreadId::from_string(to)
                    .map_err(|_| failed(send_message::unknown_agent_text(to)))?;
                continue_v1(
                    &invocation,
                    &control,
                    send_input.as_ref(),
                    resume_agent.as_ref(),
                    to,
                    thread_id,
                    message,
                )
                .await?
            }
            Delivery::V2 { followup_task } => {
                let thread_id =
                    resolve_agent_target(&invocation.session, &invocation.step_context.turn, to)
                        .await
                        .map_err(|_| failed(send_message::unknown_agent_text(to)))?;
                let status = control.get_status(thread_id).await;
                let running = is_running(&status);
                let stopped = stopped_status(&status);
                let payload = ToolPayload::Function {
                    arguments: json!({ "target": to, "message": message }).to_string(),
                };
                let delivered = followup_task
                    .handle(ToolInvocation {
                        payload,
                        // The message is the model's plain text, not one encrypted for
                        // transport.
                        source: ToolCallSource::DirectPlaintextMessage,
                        ..invocation.clone()
                    })
                    .await;
                match (delivered, running) {
                    (Ok(_), true) => send_message::queued_text(to),
                    (Ok(_), false) => send_message::resumed_text(to, stopped.as_str()),
                    (Err(err), true) => return Err(err),
                    (Err(err), false) => {
                        return Err(failed(send_message::resume_failed_text(
                            to,
                            stopped.as_str(),
                            &err.to_string(),
                        )));
                    }
                }
            }
        };
        Ok(boxed_tool_output(ClaudeToolOutput::new(
            send_message::result_text(/*success*/ true, &text),
            json!({ "success": true, "message": text }),
        )))
    }
}

/// Delivers a message under multi-agent v1: to the agent's turn while it works, else by
/// reopening the agent with it.
async fn continue_v1(
    invocation: &ToolInvocation,
    control: &LocalAgentControl,
    send_input: &dyn CoreToolRuntime,
    resume_agent: &dyn CoreToolRuntime,
    to: &str,
    thread_id: ThreadId,
    message: &str,
) -> Result<String, FunctionCallError> {
    let input = |source: &ToolInvocation| {
        delegated(
            source,
            ToolPayload::Function {
                arguments: json!({ "target": to, "message": message }).to_string(),
            },
        )
    };
    let status = control.get_status(thread_id).await;
    if is_running(&status) {
        send_input.handle(input(invocation)).await?;
        return Ok(send_message::queued_text(to));
    }
    // A background agent that has finished is closed once its completion notice is in;
    // reopening it before would let that close end the new turn.
    if is_final(&status) && !matches!(status, AgentStatus::Shutdown | AgentStatus::NotFound) {
        wait_until_closed(control, thread_id).await;
    }
    let stopped = stopped_status(&control.closed_result(thread_id).unwrap_or(status));
    // A notice the agent's earlier turn left unclaimed (an agent closed in the foreground)
    // must not let the next close pass before the new result's notice.
    let _ = control
        .wait_for_completion_watcher(thread_id, Duration::ZERO)
        .await;
    let reopened = async {
        resume_agent
            .handle(delegated(
                invocation,
                ToolPayload::Function {
                    arguments: json!({ "id": to }).to_string(),
                },
            ))
            .await?;
        send_input.handle(input(invocation)).await
    }
    .await;
    if let Err(err) = reopened {
        return Err(failed(send_message::resume_failed_text(
            to,
            stopped.as_str(),
            &err.to_string(),
        )));
    }
    close_after_next_turn(control.clone(), thread_id);
    Ok(send_message::resumed_text(to, stopped.as_str()))
}

/// Whether the agent is working, so that a message reaches it at its next tool round.
fn is_running(status: &AgentStatus) -> bool {
    matches!(status, AgentStatus::PendingInit | AgentStatus::Running)
}

/// How a stopped agent ended, in Claude Code's words. A closed agent whose result was not
/// kept had answered in the foreground.
fn stopped_status(status: &AgentStatus) -> StoppedStatus {
    match status {
        AgentStatus::Errored(_) => StoppedStatus::Failed,
        AgentStatus::Interrupted => StoppedStatus::Killed,
        AgentStatus::PendingInit
        | AgentStatus::Running
        | AgentStatus::Completed(_)
        | AgentStatus::Shutdown
        | AgentStatus::NotFound => StoppedStatus::Completed,
    }
}

/// How long a reopened agent may take to start its new turn before it is treated as done.
const TURN_START_LIMIT: Duration = Duration::from_secs(30);

/// Waits until a finished agent has been closed, at most as long as its close waits for the
/// completion notice, and a little more.
async fn wait_until_closed(control: &LocalAgentControl, thread_id: ThreadId) {
    let closed = async {
        if let Ok(mut updates) = control.subscribe_status(thread_id).await {
            while let Some(Ok(snapshot)) = updates.next().await {
                if matches!(
                    snapshot.status(),
                    Some(AgentStatus::Shutdown | AgentStatus::NotFound)
                ) {
                    return;
                }
            }
        }
    };
    let _ = tokio::time::timeout(COMPLETION_WATCHER_LIMIT + Duration::from_secs(5), closed).await;
}

/// Closes a reopened agent once the turn the message started has finished, as `Agent` closes
/// a background agent: the status the agent had stopped with is not taken for the new
/// turn's end.
fn close_after_next_turn(control: LocalAgentControl, thread_id: ThreadId) {
    tokio::spawn(async move {
        let started = async {
            if let Ok(mut updates) = control.subscribe_status(thread_id).await {
                while let Some(Ok(snapshot)) = updates.next().await {
                    if snapshot.status().is_some_and(|status| !is_final(status)) {
                        return;
                    }
                }
            }
        };
        let _ = tokio::time::timeout(TURN_START_LIMIT, started).await;
        close_when_finished(control, thread_id);
    });
}

#[cfg(test)]
#[path = "send_message_tests.rs"]
mod tests;
