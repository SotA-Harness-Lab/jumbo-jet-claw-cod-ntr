// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Which Codex tool each Claude Code tool stands for.
//!
//! The model is offered Claude Code's tools, and each of them hands its work to the runtime
//! of a Codex tool (see `core/src/tools/claude/`). Code that looks at a call the model made
//! (a recorded call in the history, a call being dispatched, a name in a tool policy) sees
//! the Claude name with Claude Code's arguments; code underneath the runtime sees the Codex
//! one. This module is the one place that says which is which, for the crates that cannot
//! depend on `codex-claude-compat`, where the tools themselves are defined.

use serde_json::Value;

use crate::ToolName;

pub const BASH: &str = "Bash";
pub const READ: &str = "Read";
pub const WRITE: &str = "Write";
pub const EDIT: &str = "Edit";
pub const NOTEBOOK_EDIT: &str = "NotebookEdit";
pub const TODO_WRITE: &str = "TodoWrite";
pub const ASK_USER_QUESTION: &str = "AskUserQuestion";
pub const AGENT: &str = "Agent";
pub const SEND_MESSAGE: &str = "SendMessage";
pub const LIST_MCP_RESOURCES: &str = "ListMcpResourcesTool";
pub const READ_MCP_RESOURCE: &str = "ReadMcpResourceTool";

/// How `AskUserQuestion` begins the result that carries the user's answers.
pub const ASK_USER_QUESTION_ANSWERS_PREFIX: &str = "User has answered your questions: ";

/// Each Claude Code tool with the Codex tool whose runtime does all of its work. `Read` is
/// not among them: it reads files by itself and uses `view_image` for images only.
const STANDS_FOR: &[(&str, &str)] = &[
    (BASH, "exec_command"),
    (WRITE, "apply_patch"),
    (EDIT, "apply_patch"),
    (NOTEBOOK_EDIT, "apply_patch"),
    (TODO_WRITE, "update_plan"),
    (ASK_USER_QUESTION, "request_user_input"),
    (AGENT, "spawn_agent"),
    (LIST_MCP_RESOURCES, "list_mcp_resources"),
    (READ_MCP_RESOURCE, "read_mcp_resource"),
];

/// Claude Code tools whose work Codex tools share by the turn's multi-agent version, with
/// each of those tools: `SendMessage` goes through `send_input` and `resume_agent` under
/// v1, through `followup_task` under v2. They count as one tool for a tool policy only.
const DELEGATES_TO: &[(&str, &str)] = &[
    (SEND_MESSAGE, "send_input"),
    (SEND_MESSAGE, "resume_agent"),
    (SEND_MESSAGE, "followup_task"),
];

/// The Codex tool the Claude Code tool `claude_tool` stands for.
pub fn codex_tool_for(claude_tool: &str) -> Option<&'static str> {
    STANDS_FOR
        .iter()
        .find_map(|(claude, codex)| (*claude == claude_tool).then_some(*codex))
}

/// The Claude Code tools that stand for the Codex tool `codex_tool`.
pub fn claude_tools_for(codex_tool: &str) -> impl Iterator<Item = &'static str> + '_ {
    STANDS_FOR
        .iter()
        .filter_map(move |(claude, codex)| (*codex == codex_tool).then_some(*claude))
}

/// The name to classify a built-in tool call by: the Codex tool a Claude Code tool stands
/// for, or the name itself. Only a tool in the default namespace is a built-in one.
pub fn codex_name(tool: &ToolName) -> &str {
    if tool.is_default_namespace() {
        codex_tool_for(&tool.name).unwrap_or(&tool.name)
    } else {
        &tool.name
    }
}

/// Whether two tool names are the same tool for a tool policy: the same name, or a Claude
/// Code tool and a Codex tool that does its work. A policy written with either name covers
/// both, since the model is offered the one and the other does its work.
pub fn same_tool(left: &ToolName, right: &ToolName) -> bool {
    let namespaces_match = left.namespace == right.namespace
        || (left.is_default_namespace() && right.is_default_namespace());
    if left.name == right.name && namespaces_match {
        return true;
    }
    stands_for(left, right) || stands_for(right, left)
}

/// Whether `claude` is a Claude Code tool that stands for the Codex tool `codex`, or hands
/// it part of its work. Codex's multi-agent tools live in a namespace of their own, so the
/// Codex side may be in any namespace that is not an MCP server's.
fn stands_for(claude: &ToolName, codex: &ToolName) -> bool {
    claude.is_default_namespace()
        && STANDS_FOR
            .iter()
            .chain(DELEGATES_TO)
            .any(|(claude_tool, codex_tool)| {
                *claude_tool == claude.name && *codex_tool == codex.name
            })
        && !codex
            .namespace
            .as_deref()
            .is_some_and(|namespace| namespace.starts_with("mcp__"))
}

/// How a shell call asks to run with respect to the sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellSandboxRequest {
    /// Inside the sandbox, with the permissions the turn has.
    Sandboxed,
    /// Outside the sandbox.
    Escalated,
    /// Inside the sandbox, with permissions added for this command.
    AdditionalPermissions,
}

/// What the shell call `tool` asks for with its `arguments`, read from the call as the model
/// made it: `Bash`'s `dangerouslyDisableSandbox` and `additional_permissions`, or
/// `exec_command`'s `sandbox_permissions`.
/// `None` for a tool that is not a shell tool.
pub fn shell_sandbox_request(tool: &ToolName, arguments: &Value) -> Option<ShellSandboxRequest> {
    if !tool.is_default_namespace() {
        return None;
    }
    match tool.name.as_str() {
        BASH => {
            let disables_sandbox = arguments
                .get("dangerouslyDisableSandbox")
                .and_then(Value::as_bool)
                == Some(true);
            let adds_permissions = arguments
                .get("additional_permissions")
                .is_some_and(|permissions| !permissions.is_null());
            Some(if disables_sandbox {
                ShellSandboxRequest::Escalated
            } else if adds_permissions {
                ShellSandboxRequest::AdditionalPermissions
            } else {
                ShellSandboxRequest::Sandboxed
            })
        }
        "exec_command" => Some(
            match arguments.get("sandbox_permissions").and_then(Value::as_str) {
                Some("require_escalated") => ShellSandboxRequest::Escalated,
                Some("with_additional_permissions") => ShellSandboxRequest::AdditionalPermissions,
                _ => ShellSandboxRequest::Sandboxed,
            },
        ),
        _ => None,
    }
}

#[cfg(test)]
#[path = "claude_tools_tests.rs"]
mod tests;
