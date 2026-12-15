// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

#[test]
fn a_claude_tool_names_the_codex_tool_it_stands_for() {
    assert_eq!(codex_tool_for(BASH), Some("exec_command"));
    assert_eq!(codex_tool_for(WRITE), Some("apply_patch"));
    assert_eq!(codex_tool_for(EDIT), Some("apply_patch"));
    assert_eq!(codex_tool_for(NOTEBOOK_EDIT), Some("apply_patch"));
    assert_eq!(codex_tool_for(AGENT), Some("spawn_agent"));
    assert_eq!(codex_tool_for(READ), None);
    assert_eq!(codex_tool_for("exec_command"), None);
    assert_eq!(
        claude_tools_for("apply_patch").collect::<Vec<_>>(),
        vec![WRITE, EDIT, NOTEBOOK_EDIT]
    );
    assert_eq!(claude_tools_for("view_image").count(), 0);
}

#[test]
fn codex_name_translates_only_the_default_namespace() {
    assert_eq!(codex_name(&ToolName::plain(BASH)), "exec_command");
    assert_eq!(
        codex_name(&ToolName::namespaced("functions", TODO_WRITE)),
        "update_plan"
    );
    assert_eq!(codex_name(&ToolName::namespaced("mcp__files", BASH)), BASH);
    assert_eq!(codex_name(&ToolName::plain("write_stdin")), "write_stdin");
}

#[test]
fn a_policy_name_covers_the_tool_under_either_name() {
    let todo_write = ToolName::plain(TODO_WRITE);
    let update_plan = ToolName::namespaced("functions", "update_plan");
    assert!(same_tool(&todo_write, &update_plan));
    assert!(same_tool(&update_plan, &todo_write));
    assert!(same_tool(&todo_write, &ToolName::plain(TODO_WRITE)));
    assert!(same_tool(
        &ToolName::plain(AGENT),
        &ToolName::namespaced("multi_agent_v1", "spawn_agent")
    ));
    assert!(!same_tool(
        &ToolName::plain(WRITE),
        &ToolName::namespaced("mcp__files", "apply_patch")
    ));
    assert!(!same_tool(
        &ToolName::plain(READ),
        &ToolName::plain("view_image")
    ));
    assert!(!same_tool(
        &ToolName::plain(BASH),
        &ToolName::plain("write_stdin")
    ));
    assert!(!same_tool(
        &ToolName::plain("wait_agent"),
        &ToolName::namespaced("multi_agent_v1", "wait_agent")
    ));
}

#[test]
fn a_policy_name_covers_send_message_and_each_tool_it_delivers_through() {
    let send_message = ToolName::plain(SEND_MESSAGE);
    for codex in [
        ToolName::namespaced("multi_agent_v1", "send_input"),
        ToolName::namespaced("multi_agent_v1", "resume_agent"),
        ToolName::namespaced("collaboration", "followup_task"),
        ToolName::plain("followup_task"),
    ] {
        assert!(same_tool(&send_message, &codex), "{codex}");
        assert!(same_tool(&codex, &send_message), "{codex}");
    }
    // Only the policy treats them as one: a call is still classified by its own name.
    assert_eq!(codex_tool_for(SEND_MESSAGE), None);
    assert!(!same_tool(
        &send_message,
        &ToolName::namespaced("collaboration", "send_message")
    ));
    assert!(!same_tool(
        &send_message,
        &ToolName::namespaced("multi_agent_v1", "close_agent")
    ));
    assert!(!same_tool(
        &send_message,
        &ToolName::namespaced("mcp__chat", "send_input")
    ));
}

#[test]
fn a_shell_call_says_how_it_asks_to_run() {
    let bash = ToolName::plain(BASH);
    assert_eq!(
        shell_sandbox_request(&bash, &json!({ "command": "ls" })),
        Some(ShellSandboxRequest::Sandboxed)
    );
    assert_eq!(
        shell_sandbox_request(
            &bash,
            &json!({ "command": "ls", "dangerouslyDisableSandbox": true })
        ),
        Some(ShellSandboxRequest::Escalated)
    );
    assert_eq!(
        shell_sandbox_request(
            &bash,
            &json!({
                "command": "curl example.com",
                "additional_permissions": { "network": { "enabled": true } },
            })
        ),
        Some(ShellSandboxRequest::AdditionalPermissions)
    );
    let exec_command = ToolName::plain("exec_command");
    assert_eq!(
        shell_sandbox_request(
            &exec_command,
            &json!({ "cmd": "ls", "sandbox_permissions": "require_escalated" })
        ),
        Some(ShellSandboxRequest::Escalated)
    );
    assert_eq!(
        shell_sandbox_request(
            &exec_command,
            &json!({ "cmd": "ls", "sandbox_permissions": "with_additional_permissions" })
        ),
        Some(ShellSandboxRequest::AdditionalPermissions)
    );
    assert_eq!(
        shell_sandbox_request(&ToolName::plain(WRITE), &json!({})),
        None
    );
    assert_eq!(
        shell_sandbox_request(&ToolName::namespaced("mcp__shell", BASH), &json!({})),
        None
    );
}
