// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: recognise a handoff made through the Agent tool

//! Best-effort handoff windows plus recent root context, without saved handoff state.
//! History position approximates dispatch order; absent calls leave the existing context unchanged.
//! User inputs bypass relevance filtering; only assistant context is narrowed.

use codex_claude_compat::tools::AGENT;
use codex_claude_compat::tools::agent::chosen_task_name;
use codex_claude_compat::tools::agent::task_name;
use codex_history::ResponseItemEnvelope;
use codex_history::RetainedContextOrder;
use codex_protocol::AgentPath;
use codex_protocol::ToolName;
use codex_protocol::models::ExecutedToolCallArguments;
use codex_protocol::models::ResponseItem;

pub(super) fn handoff_boundaries(
    history: &[ResponseItemEnvelope],
    worker: &AgentPath,
    tool_namespace: Option<&str>,
) -> Vec<RetainedContextOrder> {
    let configured_handoff_names = ["spawn_agent", "send_message", "followup_task"].map(|name| {
        (
            codex_tools::code_mode_name_for_tool_name(&ToolName::new(
                tool_namespace.map(str::to_owned),
                name,
            )),
            name,
        )
    });
    let mut boundaries = Vec::new();
    let mut preceding_order = None;
    for envelope in history {
        if let Some(order) = envelope.metadata.as_ref().and_then(|metadata| {
            (!metadata.inherited_user_message)
                .then_some(metadata.user_input_order)
                .flatten()
        }) {
            preceding_order = Some(RetainedContextOrder::Local(order));
        }
        let direct = match &envelope.item {
            ResponseItem::FunctionCall {
                name,
                namespace,
                arguments,
                call_id,
                ..
            } if namespace.as_deref().is_none_or(|namespace| {
                namespace == "collaboration"
                    || Some(namespace) == tool_namespace
                    || namespace == codex_protocol::DEFAULT_FUNCTION_NAMESPACE
            }) =>
            {
                serde_json::from_str(arguments)
                    .ok()
                    .is_some_and(|args| is_handoff(name, Some(call_id.as_str()), &args, worker))
            }
            _ => false,
        };
        // Recorded nested calls are usable when present. Never parse JavaScript to infer sends.
        let nested = envelope
            .item
            .executed_tool_call_metadata()
            .is_some_and(|metadata| {
                metadata.executed_tool_calls.iter().flatten().any(|call| {
                    let ExecutedToolCallArguments::Raw(args) = call.arguments() else {
                        return false;
                    };
                    let name = configured_handoff_names
                        .iter()
                        .find_map(|(recorded_name, name)| {
                            (recorded_name == &call.name).then_some(*name)
                        })
                        .unwrap_or(&call.name);
                    // A nested call is recorded without its call id.
                    is_handoff(name, /*call_id*/ None, args, worker)
                })
            });
        if (direct || nested)
            && let Some(boundary) = preceding_order
        {
            boundaries.push(boundary);
        }
    }
    boundaries
}

fn is_handoff(
    name: &str,
    call_id: Option<&str>,
    args: &serde_json::Value,
    worker: &AgentPath,
) -> bool {
    let name = name
        .strip_prefix("collaboration.")
        .or_else(|| name.strip_prefix("collaboration__"))
        .unwrap_or(name);
    let field = match name {
        AGENT => return is_agent_handoff(call_id, args, worker),
        "spawn_agent" => "task_name",
        "send_message" | "followup_task" => "target",
        _ => return false,
    };
    let Some(recipient) = args[field]
        .as_str()
        .and_then(|target| AgentPath::root().resolve(target).ok())
        .filter(|path| !path.is_root())
    else {
        return false;
    };
    is_worker_or_ancestor(&recipient, worker)
}

/// Whether an `Agent` call started `worker` or one of its ancestors. `Agent` names the task
/// of the agent it starts with the call's `name`, or else after its `description` and the
/// end of its call id ([`chosen_task_name`]). A nested call has no call id on record, so
/// one without a `name` is matched by the part of the task name the description gives.
fn is_agent_handoff(call_id: Option<&str>, args: &serde_json::Value, worker: &AgentPath) -> bool {
    let Some(description) = args["description"].as_str() else {
        return false;
    };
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
            .is_some_and(|recipient| is_worker_or_ancestor(&recipient, worker)),
        None => {
            let stem = task_name(description, /*call_id*/ "");
            worker
                .as_str()
                .strip_prefix(AgentPath::ROOT)
                .and_then(|path| path.strip_prefix('/'))
                .and_then(|path| path.split('/').next())
                .and_then(|child| child.strip_prefix(stem.as_str()))
                .is_some_and(|rest| {
                    rest.is_empty()
                        || rest.strip_prefix('_').is_some_and(|suffix| {
                            (1..=6).contains(&suffix.len())
                                && suffix.chars().all(|ch| ch.is_ascii_alphanumeric())
                        })
                })
        }
    }
}

fn is_worker_or_ancestor(recipient: &AgentPath, worker: &AgentPath) -> bool {
    worker == recipient
        || worker
            .as_str()
            .strip_prefix(recipient.as_str())
            .is_some_and(|suffix| suffix.starts_with('/'))
}

#[cfg(test)]
#[path = "root_handoff_tests.rs"]
mod tests;
