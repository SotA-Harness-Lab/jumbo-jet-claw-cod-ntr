// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;
use serde_json::json;

fn shown(name: &str, input: Value) -> (acp::ToolKind, String, Value) {
    let presentation = present_tool(name, &input);
    (
        presentation.kind,
        presentation.title,
        serde_json::to_value(presentation.locations).expect("locations encode"),
    )
}

#[test]
fn bash_is_an_execute_call_titled_by_its_command() {
    assert_eq!(
        shown(
            "Bash",
            json!({ "command": "cargo test", "description": "Run tests" })
        ),
        (acp::ToolKind::Execute, "cargo test".to_string(), json!([]))
    );
    // Without a command the name stands in.
    assert_eq!(
        shown("Bash", json!({})),
        (acp::ToolKind::Execute, "Bash".to_string(), json!([]))
    );
}

#[test]
fn read_points_at_the_file_and_line() {
    assert_eq!(
        shown(
            "Read",
            json!({ "file_path": "/w/a.rs", "offset": 40, "limit": 10 })
        ),
        (
            acp::ToolKind::Read,
            "Read /w/a.rs".to_string(),
            json!([{ "path": "/w/a.rs", "line": 40 }])
        )
    );
    assert_eq!(
        shown("Read", json!({ "file_path": "/w/a.rs" })),
        (
            acp::ToolKind::Read,
            "Read /w/a.rs".to_string(),
            json!([{ "path": "/w/a.rs" }])
        )
    );
}

#[test]
fn edits_are_edit_calls_with_a_location() {
    assert_eq!(
        shown(
            "Edit",
            json!({ "file_path": "/w/a.rs", "old_string": "a", "new_string": "b" })
        ),
        (
            acp::ToolKind::Edit,
            "Edit /w/a.rs".to_string(),
            json!([{ "path": "/w/a.rs" }])
        )
    );
    assert_eq!(
        shown("Write", json!({ "file_path": "/w/b.rs", "content": "x" })),
        (
            acp::ToolKind::Edit,
            "Write /w/b.rs".to_string(),
            json!([{ "path": "/w/b.rs" }])
        )
    );
    assert_eq!(
        shown("NotebookEdit", json!({ "notebook_path": "/w/n.ipynb" })),
        (
            acp::ToolKind::Edit,
            "Edit /w/n.ipynb".to_string(),
            json!([{ "path": "/w/n.ipynb" }])
        )
    );
}

#[test]
fn searches_and_fetches_are_titled_by_what_they_look_for() {
    assert_eq!(
        shown("Grep", json!({ "pattern": "fn main", "path": "/w/src" })),
        (
            acp::ToolKind::Search,
            "fn main".to_string(),
            json!([{ "path": "/w/src" }])
        )
    );
    assert_eq!(
        shown("Glob", json!({ "pattern": "**/*.rs" })),
        (acp::ToolKind::Search, "**/*.rs".to_string(), json!([]))
    );
    assert_eq!(
        shown(
            "WebFetch",
            json!({ "url": "https://example.com", "prompt": "p" })
        ),
        (
            acp::ToolKind::Fetch,
            "https://example.com".to_string(),
            json!([])
        )
    );
    assert_eq!(
        shown("WebSearch", json!({ "query": "rust acp" })),
        (acp::ToolKind::Search, "rust acp".to_string(), json!([]))
    );
}

#[test]
fn other_tools_fall_back_to_their_name() {
    assert_eq!(
        shown(
            "Agent",
            json!({ "description": "Survey the code", "prompt": "..." })
        ),
        (
            acp::ToolKind::Other,
            "Survey the code".to_string(),
            json!([])
        )
    );
    assert_eq!(
        shown("Skill", json!({ "skill": "review" })),
        (acp::ToolKind::Other, "review".to_string(), json!([]))
    );
    assert_eq!(
        shown("LSP", json!({ "operation": "hover" })),
        (acp::ToolKind::Other, "LSP".to_string(), json!([]))
    );
    // A non-object input (a free-form tool) never panics.
    assert_eq!(
        shown("Custom", json!("raw text")),
        (acp::ToolKind::Other, "Custom".to_string(), json!([]))
    );
}

#[test]
fn hidden_and_namespaced_tools_are_recognized() {
    assert!(is_hidden_tool("TodoWrite"));
    assert!(is_hidden_tool("AskUserQuestion"));
    assert!(!is_hidden_tool("Bash"));
    assert!(is_namespaced_tool("search", Some("mcp__docs__")));
    assert!(is_namespaced_tool("mcp__docs__search", None));
    assert!(!is_namespaced_tool("Bash", None));
    assert_eq!(mcp_tool_name("docs", "search"), "mcp__docs__search");
}
