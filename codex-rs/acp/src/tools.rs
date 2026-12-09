// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! How a tool call is shown to an ACP client: its kind, title and locations, from the name
//! and JSON input the model sent. The input itself goes to the client unchanged as `rawInput`.

use agent_client_protocol_schema::v1 as acp;
use serde_json::Value;

/// Tools that reach the client another way and are never shown as tool calls: `TodoWrite` as
/// a plan, `AskUserQuestion` as the question itself.
pub(crate) fn is_hidden_tool(name: &str) -> bool {
    matches!(name, "TodoWrite" | "AskUserQuestion")
}

/// Whether a call is to an MCP tool or another tool whose typed item describes it better than
/// the model-visible name does.
pub(crate) fn is_namespaced_tool(name: &str, namespace: Option<&str>) -> bool {
    namespace.is_some() || name.starts_with("mcp__")
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolPresentation {
    pub kind: acp::ToolKind,
    pub title: String,
    pub locations: Vec<acp::ToolCallLocation>,
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

fn location(input: &Value, key: &str) -> Vec<acp::ToolCallLocation> {
    text(input, key)
        .map(|path| vec![acp::ToolCallLocation::new(path)])
        .unwrap_or_default()
}

fn titled(prefix: &str, subject: Option<&str>, fallback: &str) -> String {
    match subject {
        Some(subject) => format!("{prefix} {subject}"),
        None => fallback.to_string(),
    }
}

/// Kind, title and locations of a tool call from the tool's name and its input.
pub(crate) fn present_tool(name: &str, input: &Value) -> ToolPresentation {
    let plain = |kind: acp::ToolKind, title: Option<&str>| ToolPresentation {
        kind,
        title: title.unwrap_or(name).to_string(),
        locations: Vec::new(),
    };
    match name {
        "Bash" => plain(acp::ToolKind::Execute, text(input, "command")),
        "Read" => {
            let line = input
                .get("offset")
                .and_then(Value::as_u64)
                .and_then(|offset| u32::try_from(offset).ok());
            let locations = text(input, "file_path")
                .map(|path| vec![acp::ToolCallLocation::new(path).line(line)])
                .unwrap_or_default();
            ToolPresentation {
                kind: acp::ToolKind::Read,
                title: titled("Read", text(input, "file_path"), name),
                locations,
            }
        }
        "Edit" | "Write" => ToolPresentation {
            kind: acp::ToolKind::Edit,
            title: titled(name, text(input, "file_path"), name),
            locations: location(input, "file_path"),
        },
        "NotebookEdit" => ToolPresentation {
            kind: acp::ToolKind::Edit,
            title: titled("Edit", text(input, "notebook_path"), name),
            locations: location(input, "notebook_path"),
        },
        "Grep" | "Glob" => ToolPresentation {
            kind: acp::ToolKind::Search,
            title: text(input, "pattern").unwrap_or(name).to_string(),
            locations: location(input, "path"),
        },
        "WebFetch" => plain(acp::ToolKind::Fetch, text(input, "url")),
        "WebSearch" => plain(acp::ToolKind::Search, text(input, "query")),
        "Agent" | "Task" => plain(
            acp::ToolKind::Other,
            text(input, "description").or_else(|| text(input, "subagent_type")),
        ),
        "Skill" => plain(acp::ToolKind::Other, text(input, "skill")),
        _ => plain(acp::ToolKind::Other, None),
    }
}

/// The name an MCP tool call carries toward the client, in the form clients recognize.
pub(crate) fn mcp_tool_name(server: &str, tool: &str) -> String {
    format!("mcp__{server}__{tool}")
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
