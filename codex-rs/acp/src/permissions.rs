// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Approval requests of the app server as ACP `session/request_permission`, and the client's
//! choice back as the response the app server waits for.
//!
//! Each builder returns the ACP request with a [`PendingApproval`], which remembers what every
//! option id stands for. Anything but a known option id is refused: no outcome of the client's
//! can turn into an approval the user did not pick.

use crate::tools::mcp_tool_name;
use agent_client_protocol_schema::v1 as acp;
use codex_app_server_protocol::CommandExecutionApprovalDecision;
use codex_app_server_protocol::CommandExecutionRequestApprovalParams;
use codex_app_server_protocol::CommandExecutionRequestApprovalResponse;
use codex_app_server_protocol::FileChangeApprovalDecision;
use codex_app_server_protocol::FileChangeRequestApprovalParams;
use codex_app_server_protocol::FileChangeRequestApprovalResponse;
use codex_app_server_protocol::GrantedPermissionProfile;
use codex_app_server_protocol::McpServerElicitationAction;
use codex_app_server_protocol::McpServerElicitationRequest;
use codex_app_server_protocol::McpServerElicitationRequestParams;
use codex_app_server_protocol::McpServerElicitationRequestResponse;
use codex_app_server_protocol::PermissionGrantScope;
use codex_app_server_protocol::PermissionsRequestApprovalParams;
use codex_app_server_protocol::PermissionsRequestApprovalResponse;
use codex_app_server_protocol::RequestPermissionProfile;
use codex_protocol::mcp_approval_meta::APPROVAL_KIND_KEY;
use codex_protocol::mcp_approval_meta::APPROVAL_KIND_MCP_TOOL_CALL;
use codex_protocol::mcp_approval_meta::CANCELLATION_REASON_KEY;
use codex_protocol::mcp_approval_meta::McpApprovalCancellationReason;
use codex_protocol::mcp_approval_meta::PERSIST_ALWAYS;
use codex_protocol::mcp_approval_meta::PERSIST_KEY;
use codex_protocol::mcp_approval_meta::PERSIST_SESSION;
use codex_protocol::mcp_approval_meta::TOOL_NAME_KEY;
use codex_protocol::mcp_approval_meta::TOOL_PARAMS_KEY;
use codex_protocol::mcp_approval_meta::TOOL_TITLE_KEY;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

pub(crate) const ALLOW_ONCE: &str = "allow_once";
pub(crate) const ALLOW_SESSION: &str = "allow_session";
pub(crate) const ALLOW_RULE: &str = "allow_rule";
pub(crate) const ALLOW_ALWAYS: &str = "allow_always";
pub(crate) const REJECT: &str = "reject";
pub(crate) const REJECT_AND_STOP: &str = "reject_and_stop";

/// What the app server asked, kept until the client answers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PendingApproval {
    Command {
        /// Option ids on offer, each with the decision it stands for.
        choices: Vec<(&'static str, CommandExecutionApprovalDecision)>,
    },
    FileChange,
    Permissions {
        requested: RequestPermissionProfile,
    },
    McpTool {
        /// Option ids on offer.
        choices: Vec<&'static str>,
    },
}

fn encode<T: Serialize>(response: &T) -> Value {
    // These responses are plain structs of strings and enums; encoding them cannot fail.
    serde_json::to_value(response).unwrap_or(Value::Null)
}

impl PendingApproval {
    /// The app-server response for the option the client selected. `None` is the outcome
    /// `cancelled` (the prompt was cancelled, or the client could not ask).
    pub(crate) fn resolve(&self, selected: Option<&str>) -> Value {
        match self {
            Self::Command { choices } => {
                let decision = match selected {
                    None => CommandExecutionApprovalDecision::Cancel,
                    Some(selected) => choices
                        .iter()
                        .find(|(id, _)| *id == selected)
                        .map(|(_, decision)| decision.clone())
                        .unwrap_or(CommandExecutionApprovalDecision::Decline),
                };
                encode(&CommandExecutionRequestApprovalResponse { decision })
            }
            Self::FileChange => {
                let decision = match selected {
                    None | Some(REJECT_AND_STOP) => FileChangeApprovalDecision::Cancel,
                    Some(ALLOW_ONCE) => FileChangeApprovalDecision::Accept,
                    Some(ALLOW_SESSION) => FileChangeApprovalDecision::AcceptForSession,
                    Some(_) => FileChangeApprovalDecision::Decline,
                };
                encode(&FileChangeRequestApprovalResponse { decision })
            }
            Self::Permissions { requested } => {
                let grant = |scope| PermissionsRequestApprovalResponse {
                    permissions: GrantedPermissionProfile {
                        network: requested.network.clone(),
                        file_system: requested.file_system.clone(),
                    },
                    scope,
                    strict_auto_review: None,
                };
                let response = match selected {
                    Some(ALLOW_ONCE) => grant(PermissionGrantScope::Turn),
                    Some(ALLOW_SESSION) => grant(PermissionGrantScope::Session),
                    // An empty grant is how this request is refused.
                    _ => PermissionsRequestApprovalResponse {
                        permissions: GrantedPermissionProfile::default(),
                        scope: PermissionGrantScope::Turn,
                        strict_auto_review: None,
                    },
                };
                encode(&response)
            }
            Self::McpTool { choices } => {
                let offered = |id: &str| choices.contains(&id);
                let (action, meta) = match selected {
                    Some(ALLOW_ONCE) => (McpServerElicitationAction::Accept, None),
                    Some(ALLOW_SESSION) if offered(ALLOW_SESSION) => (
                        McpServerElicitationAction::Accept,
                        Some(json!({ PERSIST_KEY: PERSIST_SESSION })),
                    ),
                    Some(ALLOW_ALWAYS) if offered(ALLOW_ALWAYS) => (
                        McpServerElicitationAction::Accept,
                        Some(json!({ PERSIST_KEY: PERSIST_ALWAYS })),
                    ),
                    None | Some(REJECT_AND_STOP) => (
                        McpServerElicitationAction::Cancel,
                        Some(json!({
                            CANCELLATION_REASON_KEY: McpApprovalCancellationReason::User,
                        })),
                    ),
                    Some(_) => (McpServerElicitationAction::Decline, None),
                };
                encode(&McpServerElicitationRequestResponse {
                    action,
                    content: None,
                    meta,
                })
            }
        }
    }
}

/// The answer to an MCP elicitation this agent cannot show: declined, so the server goes on
/// without the input.
pub(crate) fn decline_elicitation() -> Value {
    encode(&McpServerElicitationRequestResponse {
        action: McpServerElicitationAction::Decline,
        content: None,
        meta: None,
    })
}

fn option(id: &str, name: &str, kind: acp::PermissionOptionKind) -> acp::PermissionOption {
    acp::PermissionOption::new(acp::PermissionOptionId::new(id), name, kind)
}

fn reject_options() -> [acp::PermissionOption; 2] {
    // The plain refusal comes first: a client that picks the first rejecting option lets the
    // turn go on, and the agent hears that the user said no.
    [
        option(REJECT, "No", acp::PermissionOptionKind::RejectOnce),
        option(
            REJECT_AND_STOP,
            "No, and stop the turn",
            acp::PermissionOptionKind::RejectOnce,
        ),
    ]
}

fn reason_content(reason: Option<&str>) -> Option<Vec<acp::ToolCallContent>> {
    reason
        .filter(|reason| !reason.is_empty())
        .map(|reason| vec![acp::ToolCallContent::Content(acp::Content::new(reason))])
}

fn request(
    session_id: &str,
    tool_call: acp::ToolCallUpdate,
    options: Vec<acp::PermissionOption>,
) -> acp::RequestPermissionRequest {
    acp::RequestPermissionRequest::new(acp::SessionId::new(session_id), tool_call, options)
}

/// A shell command (or a network access of one) waiting for approval. `announced`: the client
/// already knows the tool call, so its title, kind and input are not repeated.
pub(crate) fn command_request(
    session_id: &str,
    params: &CommandExecutionRequestApprovalParams,
    announced: bool,
) -> (acp::RequestPermissionRequest, PendingApproval) {
    let default_decisions = [
        CommandExecutionApprovalDecision::Accept,
        CommandExecutionApprovalDecision::Decline,
        CommandExecutionApprovalDecision::Cancel,
    ];
    let decisions = params
        .available_decisions
        .as_deref()
        .unwrap_or(&default_decisions);

    let mut choices: Vec<(&'static str, CommandExecutionApprovalDecision)> = Vec::new();
    let mut options = Vec::new();
    for decision in decisions {
        let (id, name, kind) = match decision {
            CommandExecutionApprovalDecision::Accept => (
                ALLOW_ONCE,
                "Yes".to_string(),
                acp::PermissionOptionKind::AllowOnce,
            ),
            CommandExecutionApprovalDecision::AcceptForSession => (
                ALLOW_SESSION,
                "Yes, for this session".to_string(),
                acp::PermissionOptionKind::AllowAlways,
            ),
            CommandExecutionApprovalDecision::AcceptWithExecpolicyAmendment {
                execpolicy_amendment,
            } => (
                ALLOW_RULE,
                format!(
                    "Yes, and always allow `{}`",
                    execpolicy_amendment.command.join(" ")
                ),
                acp::PermissionOptionKind::AllowAlways,
            ),
            // A network rule is a longer-lived grant than one answer here should give.
            CommandExecutionApprovalDecision::ApplyNetworkPolicyAmendment { .. } => continue,
            CommandExecutionApprovalDecision::Decline => (
                REJECT,
                "No".to_string(),
                acp::PermissionOptionKind::RejectOnce,
            ),
            CommandExecutionApprovalDecision::Cancel => (
                REJECT_AND_STOP,
                "No, and stop the turn".to_string(),
                acp::PermissionOptionKind::RejectOnce,
            ),
        };
        if choices.iter().any(|(known, _)| *known == id) {
            continue;
        }
        choices.push((id, decision.clone()));
        options.push(option(id, &name, kind));
    }
    // Refusals after approvals, the plain refusal first among them.
    options.sort_by_key(|option| match &*option.option_id.0 {
        REJECT => 1,
        REJECT_AND_STOP => 2,
        _ => 0,
    });

    let mut fields = acp::ToolCallUpdateFields::new()
        .status(acp::ToolCallStatus::Pending)
        .content(reason_content(params.reason.as_deref()));
    if !announced {
        let title = params
            .command
            .clone()
            .or_else(|| params.reason.clone())
            .unwrap_or_else(|| "Run a command".to_string());
        fields = fields
            .title(title)
            .kind(acp::ToolKind::Execute)
            .raw_input(json!({
                "command": params.command,
                "cwd": params.cwd.as_ref().map(|cwd| cwd.as_str().to_string()),
            }));
    }
    let tool_call = acp::ToolCallUpdate::new(acp::ToolCallId::new(params.item_id.as_str()), fields);
    (
        request(session_id, tool_call, options),
        PendingApproval::Command { choices },
    )
}

/// A file change waiting for approval. Its diff is on the tool call the client already has.
pub(crate) fn file_change_request(
    session_id: &str,
    params: &FileChangeRequestApprovalParams,
    announced: bool,
) -> (acp::RequestPermissionRequest, PendingApproval) {
    let mut fields = acp::ToolCallUpdateFields::new()
        .status(acp::ToolCallStatus::Pending)
        .content(reason_content(params.reason.as_deref()));
    if !announced {
        fields = fields.title("Edit files").kind(acp::ToolKind::Edit);
    }
    let [reject, reject_and_stop] = reject_options();
    let options = vec![
        option(ALLOW_ONCE, "Yes", acp::PermissionOptionKind::AllowOnce),
        option(
            ALLOW_SESSION,
            "Yes, for this session",
            acp::PermissionOptionKind::AllowAlways,
        ),
        reject,
        reject_and_stop,
    ];
    let tool_call = acp::ToolCallUpdate::new(acp::ToolCallId::new(params.item_id.as_str()), fields);
    (
        request(session_id, tool_call, options),
        PendingApproval::FileChange,
    )
}

/// The agent asks for wider permissions (network, more of the file system).
pub(crate) fn permissions_request(
    session_id: &str,
    params: &PermissionsRequestApprovalParams,
    announced: bool,
) -> (acp::RequestPermissionRequest, PendingApproval) {
    let requested = encode(&params.permissions);
    let mut content = reason_content(params.reason.as_deref()).unwrap_or_default();
    if let Ok(text) = serde_json::to_string_pretty(&requested) {
        content.push(acp::ToolCallContent::Content(acp::Content::new(text)));
    }
    let mut fields = acp::ToolCallUpdateFields::new()
        .status(acp::ToolCallStatus::Pending)
        .content(content);
    if !announced {
        fields = fields
            .title("Grant additional permissions")
            .kind(acp::ToolKind::Other)
            .raw_input(requested);
    }
    let options = vec![
        option(
            ALLOW_ONCE,
            "Yes, for this turn",
            acp::PermissionOptionKind::AllowOnce,
        ),
        option(
            ALLOW_SESSION,
            "Yes, for this session",
            acp::PermissionOptionKind::AllowAlways,
        ),
        option(REJECT, "No", acp::PermissionOptionKind::RejectOnce),
    ];
    let tool_call = acp::ToolCallUpdate::new(acp::ToolCallId::new(params.item_id.as_str()), fields);
    (
        request(session_id, tool_call, options),
        PendingApproval::Permissions {
            requested: params.permissions.clone(),
        },
    )
}

fn persist_offered(meta: &Value, mode: &str) -> bool {
    match meta.get(PERSIST_KEY) {
        Some(Value::String(value)) => value == mode,
        Some(Value::Array(values)) => values
            .iter()
            .filter_map(Value::as_str)
            .any(|value| value == mode),
        _ => false,
    }
}

/// An MCP tool call waiting for approval, which the app server sends as an elicitation form
/// marked as a tool approval. `None` for every other elicitation. `tool_call_id` names the
/// call toward the client; the elicitation itself carries no item id.
pub(crate) fn mcp_tool_request(
    session_id: &str,
    tool_call_id: &str,
    params: &McpServerElicitationRequestParams,
) -> Option<(acp::RequestPermissionRequest, PendingApproval)> {
    let McpServerElicitationRequest::Form {
        meta: Some(meta),
        message,
        ..
    } = &params.request
    else {
        return None;
    };
    if meta.get(APPROVAL_KIND_KEY).and_then(Value::as_str) != Some(APPROVAL_KIND_MCP_TOOL_CALL) {
        return None;
    }
    let text = |key: &str| {
        meta.get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
    };
    let tool = text(TOOL_NAME_KEY);
    let title = text(TOOL_TITLE_KEY)
        .or(tool)
        .map(|tool| format!("{}: {tool}", params.server_name))
        .unwrap_or_else(|| message.clone());

    let mut choices = vec![ALLOW_ONCE];
    let mut options = vec![option(
        ALLOW_ONCE,
        "Yes",
        acp::PermissionOptionKind::AllowOnce,
    )];
    if persist_offered(meta, PERSIST_SESSION) {
        choices.push(ALLOW_SESSION);
        options.push(option(
            ALLOW_SESSION,
            "Yes, for this session",
            acp::PermissionOptionKind::AllowAlways,
        ));
    }
    if persist_offered(meta, PERSIST_ALWAYS) {
        choices.push(ALLOW_ALWAYS);
        options.push(option(
            ALLOW_ALWAYS,
            "Yes, always",
            acp::PermissionOptionKind::AllowAlways,
        ));
    }
    options.extend(reject_options());
    choices.extend([REJECT, REJECT_AND_STOP]);

    let mut fields = acp::ToolCallUpdateFields::new()
        .status(acp::ToolCallStatus::Pending)
        .title(title)
        .kind(acp::ToolKind::Other)
        .content(reason_content(Some(message.as_str())));
    if let Some(tool) = tool {
        fields = fields
            .name(mcp_tool_name(&params.server_name, tool))
            .raw_input(json!({
                "server": params.server_name,
                "tool": tool,
                "arguments": meta.get(TOOL_PARAMS_KEY),
            }));
    }
    let tool_call = acp::ToolCallUpdate::new(acp::ToolCallId::new(tool_call_id), fields);
    Some((
        request(session_id, tool_call, options),
        PendingApproval::McpTool { choices },
    ))
}

/// The option the client selected, from the result of `session/request_permission`. `None`
/// when the outcome is `cancelled` or the result cannot be read.
pub(crate) fn selected_option(result: &Value) -> Option<String> {
    let response = serde_json::from_value::<acp::RequestPermissionResponse>(result.clone()).ok()?;
    match response.outcome {
        acp::RequestPermissionOutcome::Selected(selected) => Some(selected.option_id.0.to_string()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "permissions_tests.rs"]
mod tests;
