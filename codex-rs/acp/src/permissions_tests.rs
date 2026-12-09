// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;

// Fixtures are the wire JSON of the app-server protocol.

fn command_params(extra: Value) -> CommandExecutionRequestApprovalParams {
    let mut params = json!({
        "threadId": "t",
        "turnId": "turn",
        "itemId": "call-1",
        "startedAtMs": 0,
        "command": "rm -rf build",
        "cwd": "/w",
        "reason": "Removes files outside the workspace",
    });
    if let (Some(params), Some(extra)) = (params.as_object_mut(), extra.as_object()) {
        params.extend(extra.clone());
    }
    serde_json::from_value(params).expect("command approval fixture")
}

fn option_summary(request: &acp::RequestPermissionRequest) -> Vec<(String, String)> {
    let encoded = serde_json::to_value(&request.options).expect("options encode");
    encoded
        .as_array()
        .expect("options are a list")
        .iter()
        .map(|option| {
            (
                option["optionId"].as_str().expect("option id").to_string(),
                option["kind"].as_str().expect("option kind").to_string(),
            )
        })
        .collect()
}

fn pairs(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options
        .iter()
        .map(|(id, kind)| ((*id).to_string(), (*kind).to_string()))
        .collect()
}

#[test]
fn command_without_listed_decisions_offers_yes_no_and_stop() {
    let (request, pending) =
        command_request("s", &command_params(json!({})), /*announced*/ true);
    assert_eq!(
        option_summary(&request),
        pairs(&[
            ("allow_once", "allow_once"),
            ("reject", "reject_once"),
            ("reject_and_stop", "reject_once"),
        ])
    );
    // An announced call is named by id alone, with the reason as content.
    assert_eq!(
        serde_json::to_value(&request).expect("request encodes")["toolCall"],
        json!({
            "toolCallId": "call-1",
            "status": "pending",
            "content": [{
                "type": "content",
                "content": { "type": "text", "text": "Removes files outside the workspace" },
            }],
        })
    );
    assert_eq!(
        pending.resolve(Some("allow_once")),
        json!({ "decision": "accept" })
    );
    assert_eq!(
        pending.resolve(Some("reject")),
        json!({ "decision": "decline" })
    );
    assert_eq!(
        pending.resolve(Some("reject_and_stop")),
        json!({ "decision": "cancel" })
    );
}

#[test]
fn command_decisions_map_to_option_kinds_and_back() {
    let params = command_params(json!({
        "availableDecisions": [
            "cancel",
            "accept",
            "acceptForSession",
            { "acceptWithExecpolicyAmendment": { "execpolicy_amendment": ["rm", "-rf"] } },
            "decline",
        ],
    }));
    let (request, pending) = command_request("s", &params, /*announced*/ false);
    assert_eq!(
        option_summary(&request),
        pairs(&[
            ("allow_once", "allow_once"),
            ("allow_session", "allow_always"),
            ("allow_rule", "allow_always"),
            ("reject", "reject_once"),
            ("reject_and_stop", "reject_once"),
        ])
    );
    let tool_call = &serde_json::to_value(&request).expect("request encodes")["toolCall"];
    assert_eq!(tool_call["title"], json!("rm -rf build"));
    assert_eq!(tool_call["kind"], json!("execute"));
    assert_eq!(
        tool_call["rawInput"],
        json!({ "command": "rm -rf build", "cwd": "/w" })
    );
    assert_eq!(
        pending.resolve(Some("allow_session")),
        json!({ "decision": "acceptForSession" })
    );
    assert_eq!(
        pending.resolve(Some("allow_rule")),
        json!({
            "decision": {
                "acceptWithExecpolicyAmendment": { "execpolicy_amendment": ["rm", "-rf"] },
            },
        })
    );
}

#[test]
fn nothing_but_a_known_option_approves_a_command() {
    let (_, pending) = command_request("s", &command_params(json!({})), /*announced*/ true);
    // Cancelled prompt.
    assert_eq!(pending.resolve(None), json!({ "decision": "cancel" }));
    // An id that was not offered, even one that reads like an approval.
    assert_eq!(
        pending.resolve(Some("allow_session")),
        json!({ "decision": "decline" })
    );
    assert_eq!(
        pending.resolve(Some("allow_always")),
        json!({ "decision": "decline" })
    );
    assert_eq!(pending.resolve(Some("")), json!({ "decision": "decline" }));
}

#[test]
fn file_change_options_map_back() {
    let params: FileChangeRequestApprovalParams = serde_json::from_value(json!({
        "threadId": "t",
        "turnId": "turn",
        "itemId": "call-2",
        "startedAtMs": 0,
        "reason": null,
        "grantRoot": null,
    }))
    .expect("file change approval fixture");
    let (request, pending) = file_change_request("s", &params, /*announced*/ true);
    assert_eq!(
        option_summary(&request),
        pairs(&[
            ("allow_once", "allow_once"),
            ("allow_session", "allow_always"),
            ("reject", "reject_once"),
            ("reject_and_stop", "reject_once"),
        ])
    );
    assert_eq!(
        pending.resolve(Some("allow_once")),
        json!({ "decision": "accept" })
    );
    assert_eq!(
        pending.resolve(Some("allow_session")),
        json!({ "decision": "acceptForSession" })
    );
    assert_eq!(
        pending.resolve(Some("reject")),
        json!({ "decision": "decline" })
    );
    assert_eq!(
        pending.resolve(Some("unknown")),
        json!({ "decision": "decline" })
    );
    assert_eq!(pending.resolve(None), json!({ "decision": "cancel" }));
}

#[test]
fn permission_grants_follow_the_scope_and_refusal_grants_nothing() {
    let params: PermissionsRequestApprovalParams = serde_json::from_value(json!({
        "threadId": "t",
        "turnId": "turn",
        "itemId": "call-3",
        "startedAtMs": 0,
        "cwd": "/w",
        "reason": "Needs the network",
        "permissions": { "network": { "enabled": true }, "fileSystem": null },
    }))
    .expect("permissions approval fixture");
    let (request, pending) = permissions_request("s", &params, /*announced*/ false);
    assert_eq!(
        option_summary(&request),
        pairs(&[
            ("allow_once", "allow_once"),
            ("allow_session", "allow_always"),
            ("reject", "reject_once"),
        ])
    );
    let once = pending.resolve(Some("allow_once"));
    assert_eq!(once["scope"], json!("turn"));
    assert_eq!(once["permissions"]["network"], json!({ "enabled": true }));
    let session = pending.resolve(Some("allow_session"));
    assert_eq!(session["scope"], json!("session"));
    assert_eq!(
        session["permissions"]["network"],
        json!({ "enabled": true })
    );
    for refused in [Some("reject"), Some("unknown"), None] {
        let response = pending.resolve(refused);
        let granted: GrantedPermissionProfile =
            serde_json::from_value(response["permissions"].clone()).expect("granted profile");
        assert_eq!(granted, GrantedPermissionProfile::default());
    }
}

fn elicitation(meta: Value) -> McpServerElicitationRequestParams {
    serde_json::from_value(json!({
        "threadId": "t",
        "turnId": "turn",
        "serverName": "docs",
        "mode": "form",
        "_meta": meta,
        "message": "Allow docs to run search?",
        "requestedSchema": { "type": "object", "properties": {} },
    }))
    .expect("elicitation fixture")
}

#[test]
fn mcp_tool_approval_offers_the_persist_modes_the_server_lists() {
    let params = elicitation(json!({
        "codex_approval_kind": "mcp_tool_call",
        "persist": ["session", "always"],
        "tool_name": "search",
        "tool_params": { "q": "acp" },
    }));
    let (request, pending) =
        mcp_tool_request("s", "mcp-approval-7", &params).expect("a tool approval");
    assert_eq!(
        option_summary(&request),
        pairs(&[
            ("allow_once", "allow_once"),
            ("allow_session", "allow_always"),
            ("allow_always", "allow_always"),
            ("reject", "reject_once"),
            ("reject_and_stop", "reject_once"),
        ])
    );
    let tool_call = &serde_json::to_value(&request).expect("request encodes")["toolCall"];
    assert_eq!(tool_call["toolCallId"], json!("mcp-approval-7"));
    assert_eq!(tool_call["title"], json!("docs: search"));
    assert_eq!(tool_call["name"], json!("mcp__docs__search"));
    assert_eq!(
        tool_call["rawInput"],
        json!({ "server": "docs", "tool": "search", "arguments": { "q": "acp" } })
    );

    assert_eq!(
        pending.resolve(Some("allow_once")),
        json!({ "action": "accept", "content": null, "_meta": null })
    );
    assert_eq!(
        pending.resolve(Some("allow_session")),
        json!({ "action": "accept", "content": null, "_meta": { "persist": "session" } })
    );
    assert_eq!(
        pending.resolve(Some("allow_always")),
        json!({ "action": "accept", "content": null, "_meta": { "persist": "always" } })
    );
    assert_eq!(
        pending.resolve(Some("reject")),
        json!({ "action": "decline", "content": null, "_meta": null })
    );
    assert_eq!(
        pending.resolve(None),
        json!({
            "action": "cancel",
            "content": null,
            "_meta": { "codex_approval_cancellation_reason": "user" },
        })
    );
}

#[test]
fn mcp_persist_modes_not_offered_cannot_be_selected() {
    let params = elicitation(json!({ "codex_approval_kind": "mcp_tool_call" }));
    let (request, pending) =
        mcp_tool_request("s", "mcp-approval-8", &params).expect("a tool approval");
    assert_eq!(
        option_summary(&request),
        pairs(&[
            ("allow_once", "allow_once"),
            ("reject", "reject_once"),
            ("reject_and_stop", "reject_once"),
        ])
    );
    assert_eq!(
        pending.resolve(Some("allow_always")),
        json!({ "action": "decline", "content": null, "_meta": null })
    );
}

#[test]
fn other_elicitations_are_not_permission_requests() {
    assert!(mcp_tool_request("s", "x", &elicitation(Value::Null)).is_none());
    assert!(mcp_tool_request("s", "x", &elicitation(json!({ "other": true }))).is_none());
    assert_eq!(
        decline_elicitation(),
        json!({ "action": "decline", "content": null, "_meta": null })
    );
}

#[test]
fn selected_option_reads_the_client_outcome() {
    assert_eq!(
        selected_option(&json!({ "outcome": { "outcome": "selected", "optionId": "allow_once" } })),
        Some("allow_once".to_string())
    );
    assert_eq!(
        selected_option(&json!({ "outcome": { "outcome": "cancelled" } })),
        None
    );
    assert_eq!(selected_option(&json!({})), None);
    assert_eq!(selected_option(&Value::Null), None);
}
