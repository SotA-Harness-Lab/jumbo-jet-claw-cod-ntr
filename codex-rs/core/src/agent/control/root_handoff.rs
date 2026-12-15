// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: recognise a handoff made through the Agent and SendMessage tools

//! Best-effort handoff windows plus recent root context.
//! History position approximates dispatch order; absent calls leave the existing context unchanged.
//! User inputs bypass relevance filtering; only assistant context is narrowed.

use crate::agent::host::GuardianMcpHandoffRecipient;
use crate::session::session::Session;
use crate::session::step_context::StepContext;
use codex_claude_compat::tools::AGENT;
use codex_claude_compat::tools::SEND_MESSAGE;
use codex_claude_compat::tools::agent::chosen_task_name;
use codex_claude_compat::tools::agent::task_name;
use codex_history::GuardianMcpHandoff;
use codex_history::ResponseItemEnvelope;
use codex_history::RetainedContextOrder;
use codex_protocol::AgentPath;
use codex_protocol::ToolName;
use codex_protocol::models::ExecutedToolCallArguments;
use codex_protocol::models::ResponseItem;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct RootHandoff {
    recipient: HandoffRecipient,
    boundary: RetainedContextOrder,
}

/// The agent a handoff reached. An `Agent` call recorded without its call id and without a
/// `name` gives only the part of the task name its description makes.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum HandoffRecipient {
    Path(AgentPath),
    AgentTask { agent_task_stem: String },
}

impl HandoffRecipient {
    /// Whether the handoff reached `worker` or one of its ancestors.
    fn covers(&self, worker: &AgentPath) -> bool {
        match self {
            Self::Path(recipient) => is_worker_or_ancestor(recipient, worker),
            Self::AgentTask { agent_task_stem } => worker
                .as_str()
                .strip_prefix(AgentPath::ROOT)
                .and_then(|path| path.strip_prefix('/'))
                .and_then(|path| path.split('/').next())
                .and_then(|child| child.strip_prefix(agent_task_stem.as_str()))
                .is_some_and(|rest| {
                    rest.is_empty()
                        || rest.strip_prefix('_').is_some_and(|suffix| {
                            (1..=6).contains(&suffix.len())
                                && suffix.chars().all(|ch| ch.is_ascii_alphanumeric())
                        })
                }),
        }
    }
}

pub(super) fn handoffs(
    history: &[ResponseItemEnvelope],
    tool_namespace: Option<&str>,
) -> Vec<RootHandoff> {
    let configured_handoff_names = ["spawn_agent", "send_message", "followup_task"].map(|name| {
        (
            codex_tools::code_mode_name_for_tool_name(&ToolName::new(
                tool_namespace.map(str::to_owned),
                name,
            )),
            name,
        )
    });
    let mut handoffs = Vec::new();
    let mut preceding_order = None;
    for envelope in history {
        if let Some(order) = envelope.metadata.as_ref().and_then(|metadata| {
            (!metadata.inherited_user_message)
                .then_some(metadata.user_input_order)
                .flatten()
        }) {
            preceding_order = Some(RetainedContextOrder::Local(order));
        }
        let Some(boundary) = preceding_order else {
            continue;
        };
        if let Some(handoff) = envelope
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.guardian_mcp_handoff.as_ref())
        {
            if let Some(recipient) = &handoff.recipient {
                handoffs.push(RootHandoff {
                    recipient: HandoffRecipient::Path(recipient.clone()),
                    boundary,
                });
            }
            continue;
        }
        if let ResponseItem::FunctionCall {
            name,
            namespace,
            arguments,
            call_id,
            ..
        } = &envelope.item
            && namespace.as_deref().is_none_or(|namespace| {
                namespace == "collaboration"
                    || Some(namespace) == tool_namespace
                    || namespace == codex_protocol::DEFAULT_FUNCTION_NAMESPACE
            })
            && let Ok(args) = serde_json::from_str(arguments)
            && let Some(recipient) = handoff_recipient(name, Some(call_id.as_str()), &args)
        {
            handoffs.push(RootHandoff {
                recipient,
                boundary,
            });
        }
        // Only recorded nested invocations are evidence; never infer sends by parsing JavaScript.
        if let Some(metadata) = envelope.item.executed_tool_call_metadata() {
            for call in metadata.executed_tool_calls.iter().flatten() {
                let ExecutedToolCallArguments::Raw(args) = call.arguments() else {
                    continue;
                };
                let name = configured_handoff_names
                    .iter()
                    .find_map(|(recorded_name, name)| {
                        (recorded_name == &call.name).then_some(*name)
                    })
                    .unwrap_or(&call.name);
                // A nested call is recorded without its call id.
                if let Some(recipient) = handoff_recipient(name, /*call_id*/ None, args) {
                    handoffs.push(RootHandoff {
                        recipient,
                        boundary,
                    });
                }
            }
        }
    }
    handoffs
}

pub(super) fn handoff_boundaries(
    handoffs: &[RootHandoff],
    worker: &AgentPath,
) -> Vec<RetainedContextOrder> {
    handoffs
        .iter()
        .filter(|handoff| handoff.recipient.covers(worker))
        .map(|handoff| handoff.boundary)
        .collect()
}

/// The agent a handoff call reached, the `Agent` and `SendMessage` tools' included.
fn handoff_recipient(
    name: &str,
    call_id: Option<&str>,
    args: &serde_json::Value,
) -> Option<HandoffRecipient> {
    match native_handoff_name(name) {
        AGENT => agent_recipient(call_id, args),
        // `to` names the agent as `followup_task`'s `target` does.
        SEND_MESSAGE => agent_path(&args["to"]).map(HandoffRecipient::Path),
        _ => recipient(name, args).map(HandoffRecipient::Path),
    }
}

#[cfg(test)]
fn is_handoff(
    name: &str,
    call_id: Option<&str>,
    args: &serde_json::Value,
    worker: &AgentPath,
) -> bool {
    handoff_recipient(name, call_id, args).is_some_and(|recipient| recipient.covers(worker))
}

/// The agent an `Agent` call started. `Agent` names the task of the agent it starts with the
/// call's `name`, or else after its `description` and the end of its call id
/// ([`chosen_task_name`]). A nested call has no call id on record, so one without a `name`
/// gives only the part of the task name the description makes.
fn agent_recipient(call_id: Option<&str>, args: &serde_json::Value) -> Option<HandoffRecipient> {
    let description = args["description"].as_str()?;
    let name = args["name"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let exact_call_id = match (name, call_id) {
        // A given name does not depend on the call id.
        (Some(_), _) => Some(call_id.unwrap_or_default()),
        (None, call_id) => call_id,
    };
    match exact_call_id {
        Some(call_id) => AgentPath::root()
            .resolve(&chosen_task_name(name, description, call_id))
            .ok()
            .filter(|recipient| !recipient.is_root())
            .map(HandoffRecipient::Path),
        None => Some(HandoffRecipient::AgentTask {
            agent_task_stem: task_name(description, /*call_id*/ ""),
        }),
    }
}

fn is_worker_or_ancestor(recipient: &AgentPath, worker: &AgentPath) -> bool {
    worker == recipient
        || worker
            .as_str()
            .strip_prefix(recipient.as_str())
            .is_some_and(|suffix| suffix.starts_with('/'))
}

fn recipient(name: &str, args: &serde_json::Value) -> Option<AgentPath> {
    exact_recipient(native_handoff_name(name), args)
}

fn native_handoff_name(name: &str) -> &str {
    name.strip_prefix("collaboration.")
        .or_else(|| name.strip_prefix("collaboration__"))
        .unwrap_or(name)
}

fn exact_recipient(name: &str, args: &serde_json::Value) -> Option<AgentPath> {
    agent_path(&args[handoff_argument(name)?])
}

/// The agent a call's target argument names, other than the root.
fn agent_path(target: &serde_json::Value) -> Option<AgentPath> {
    target
        .as_str()
        .and_then(|target| AgentPath::root().resolve(target).ok())
        .filter(|path| !path.is_root())
}

fn handoff_argument(name: &str) -> Option<&'static str> {
    match name {
        "spawn_agent" => Some("task_name"),
        "send_message" | "followup_task" => Some("target"),
        _ => None,
    }
}

/// Record proposed direct calls using the same immutable tool plan that routes them.
pub(crate) fn guardian_mcp_handoff(
    sess: &Session,
    step: &StepContext,
    item: &ResponseItem,
) -> Option<GuardianMcpHandoff> {
    let ResponseItem::FunctionCall {
        name,
        namespace,
        arguments,
        ..
    } = item
    else {
        return None;
    };
    let opt_in = sess
        .services
        .thread_extension_data
        .get::<GuardianMcpHandoffRecipient>();
    if opt_in.is_none() && !step.turn.config.multi_agent_v2.disable_native_tools {
        return None;
    }
    let info = step
        .tool_router
        .registered_tool(&ToolName::new(namespace.clone(), name.clone()))
        .and_then(|tool| tool.runtime.mcp_tool_info());
    if handoff_argument(native_handoff_name(name)).is_none()
        && info.is_none_or(|info| handoff_argument(&info.tool.name).is_none())
    {
        return None;
    }
    let args = serde_json::from_str(arguments).ok()?;
    let Some(info) = info else {
        return (step.turn.config.multi_agent_v2.disable_native_tools
            && recipient(name, &args).is_some())
        .then_some(GuardianMcpHandoff { recipient: None });
    };
    let target = exact_recipient(&info.tool.name, &args);
    if target.is_none() && recipient(name, &args).is_none() {
        return None;
    }
    Some(GuardianMcpHandoff {
        recipient: target.filter(|_| {
            opt_in.is_some_and(|opt_in| {
                opt_in.matches(info.server_key(), &step.mcp.config().mcp_server_catalog)
            })
        }),
    })
}

#[cfg(test)]
#[path = "root_handoff_tests.rs"]
mod tests;
