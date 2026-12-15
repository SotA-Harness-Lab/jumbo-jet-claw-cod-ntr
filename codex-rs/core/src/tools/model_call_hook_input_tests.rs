// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_extension_api::ExtensionData;
use pretty_assertions::assert_eq;
use serde_json::json;

use super::for_call;
use super::record_payload;
use crate::tools::hook_names::HookToolName;
use crate::tools::sandboxing::PermissionRequestPayload;

fn write_payload() -> PermissionRequestPayload {
    PermissionRequestPayload {
        tool_name: HookToolName::function("Write"),
        tool_input: json!({ "file_path": "/repo/notes.txt", "content": "hello\n" }),
        tool_cwd: None,
    }
}

#[test]
fn a_call_s_hook_input_is_on_record_while_the_call_runs() {
    let store = ExtensionData::new("session");
    assert_eq!(for_call(&store, "call-1"), None);

    let recorded = record_payload(&store, "call-1", write_payload());
    assert_eq!(for_call(&store, "call-1"), Some(write_payload()));
    assert_eq!(for_call(&store, "call-2"), None);

    drop(recorded);
    assert_eq!(for_call(&store, "call-1"), None);
}

/// `codex-protocol` cannot depend on the crate that defines the Claude Code tools, so it
/// spells their names itself; this holds the two spellings together.
#[test]
fn the_protocol_names_the_claude_tools_as_they_are_defined() {
    use codex_claude_compat::tools;
    use codex_protocol::claude_tools;

    assert_eq!(claude_tools::BASH, tools::BASH);
    assert_eq!(claude_tools::READ, tools::READ);
    assert_eq!(claude_tools::WRITE, tools::WRITE);
    assert_eq!(claude_tools::EDIT, tools::EDIT);
    assert_eq!(claude_tools::NOTEBOOK_EDIT, tools::NOTEBOOK_EDIT);
    assert_eq!(claude_tools::TODO_WRITE, tools::TODO_WRITE);
    assert_eq!(claude_tools::ASK_USER_QUESTION, tools::ASK_USER_QUESTION);
    assert_eq!(claude_tools::AGENT, tools::AGENT);
    assert_eq!(claude_tools::SEND_MESSAGE, tools::SEND_MESSAGE);
    assert_eq!(
        claude_tools::LIST_MCP_RESOURCES,
        tools::mcp_resources::LIST_MCP_RESOURCES
    );
    assert_eq!(
        claude_tools::READ_MCP_RESOURCE,
        tools::mcp_resources::READ_MCP_RESOURCE
    );
    assert!(
        tools::ask_user_question::result_text(&[])
            .starts_with(claude_tools::ASK_USER_QUESTION_ANSWERS_PREFIX)
    );
}
