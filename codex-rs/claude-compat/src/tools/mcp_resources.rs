// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `ListMcpResourcesTool` and `ReadMcpResourceTool`: their descriptions,
//! parameters and the text of their results, made from what Codex's own resource tools
//! return.

use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::format_file_size;
use super::input::Input;

pub const LIST_MCP_RESOURCES: &str = "ListMcpResourcesTool";
pub const READ_MCP_RESOURCE: &str = "ReadMcpResourceTool";

pub const LIST_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/mcp_resources/list_description.md");
pub const LIST_SERVER_PARAM_DESCRIPTION: &str = "Optional server name to filter resources by";
pub const LIST_CURSOR_PARAM_DESCRIPTION: &str = "Optional cursor a previous call returned for this server, to list the resources after those it listed";

pub const READ_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/mcp_resources/read_description.md");
pub const READ_SERVER_PARAM_DESCRIPTION: &str = "The MCP server name";
pub const READ_URI_PARAM_DESCRIPTION: &str = "The resource URI to read";

pub const NO_RESOURCES_MESSAGE: &str =
    "No resources found. MCP servers may still provide tools even if they have no resources.";

/// What a list of every server says in place of [`NO_RESOURCES_MESSAGE`] when some servers
/// have not started: they may have resources.
pub const NO_RESOURCES_STARTED_MESSAGE: &str =
    codex_prompt_texts::text!("claude-compat/tools/mcp_resources/no_resources_started_message.md");

/// A `ListMcpResourcesTool` call's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListInput {
    pub server: Option<String>,
    /// Where the list goes on, from the result of the call before.
    pub cursor: Option<String>,
}

impl ListInput {
    /// Reads the model's arguments; `Err` is Claude Code's input validation message.
    pub fn parse(arguments: Value) -> Result<Self, String> {
        let mut input = Input::ignoring_unknown(LIST_MCP_RESOURCES, arguments, &[]);
        let server = input.string("server");
        let cursor = input.string("cursor");
        input.finish()?;
        Ok(Self { server, cursor })
    }

    /// The arguments of Codex's `list_mcp_resources` for this call.
    pub fn codex_arguments(&self) -> Value {
        let mut arguments = Map::new();
        if let Some(server) = &self.server {
            arguments.insert("server".to_string(), json!(server));
        }
        if let Some(cursor) = &self.cursor {
            arguments.insert("cursor".to_string(), json!(cursor));
        }
        Value::Object(arguments)
    }
}

/// A `ReadMcpResourceTool` call's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadInput {
    pub server: String,
    pub uri: String,
}

impl ReadInput {
    /// Reads the model's arguments; `Err` is Claude Code's input validation message.
    pub fn parse(arguments: Value) -> Result<Self, String> {
        let mut input = Input::ignoring_unknown(READ_MCP_RESOURCE, arguments, &[]);
        let server = input.required_string("server");
        let uri = input.required_string("uri");
        input.finish()?;
        Ok(Self { server, uri })
    }

    /// The arguments of Codex's `read_mcp_resource` for this call.
    pub fn codex_arguments(&self) -> Value {
        json!({ "server": self.server, "uri": self.uri })
    }
}

/// The resources of a `list_mcp_resources` result.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedResources {
    /// Each resource with its `server` and, where servers of several environments are told
    /// apart, its `environment_id`, which a call for that server names.
    pub resources: Vec<Value>,
    /// The cursor of the next page, when the server has more resources.
    pub next_cursor: Option<String>,
    /// The servers a list of every server left out because they have not started (Codex's
    /// `deferredServers`), each as the model names it: its name, with its `environment_id`
    /// where servers of several environments are told apart.
    pub deferred_servers: Vec<DeferredServer>,
}

/// A server that has not started; a call that names it starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeferredServer {
    pub server: String,
    pub environment_id: Option<String>,
}

impl DeferredServer {
    /// Reads one item of Codex's `deferredServers`: a name, or `server` with its
    /// `environment_id`.
    fn from_codex(item: &Value) -> Option<Self> {
        match item {
            Value::String(server) => Some(Self {
                server: server.clone(),
                environment_id: None,
            }),
            item => Some(Self {
                server: item.get("server")?.as_str()?.to_string(),
                environment_id: item
                    .get("environment_id")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            }),
        }
    }

    /// The server as the note on servers that have not started names it.
    fn display(&self) -> String {
        match &self.environment_id {
            Some(environment_id) => {
                format!("{} (environment_id {})", self.server, json!(environment_id))
            }
            None => self.server.clone(),
        }
    }
}

/// The resources of a `list_mcp_resources` result (`resources`, each with its `server`), as
/// Claude Code lists them; `None` when the result is not such JSON (cut short, say).
pub fn listed_resources(codex_result: &str) -> Option<ListedResources> {
    let result: Value = serde_json::from_str(codex_result).ok()?;
    let resources = result.get("resources")?.as_array()?.clone();
    let next_cursor = result
        .get("nextCursor")
        .and_then(Value::as_str)
        .map(str::to_string);
    let deferred_servers = result
        .get("deferredServers")
        .and_then(Value::as_array)
        .map(|servers| {
            servers
                .iter()
                .filter_map(DeferredServer::from_codex)
                .collect()
        })
        .unwrap_or_default();
    Some(ListedResources {
        resources,
        next_cursor,
        deferred_servers,
    })
}

/// The text the model receives for listed resources: Claude Code's list, followed, when the
/// server has more, by how to list them, and, when servers have not started, by which those
/// are and how to list theirs.
pub fn list_result_text(listed: &ListedResources) -> String {
    let deferred = (!listed.deferred_servers.is_empty()).then(|| {
        format!(
            codex_prompt_texts::text!("claude-compat/tools/mcp_resources/deferred_servers_note.md"),
            servers = listed
                .deferred_servers
                .iter()
                .map(DeferredServer::display)
                .collect::<Vec<_>>()
                .join(", "),
            tool = LIST_MCP_RESOURCES
        )
    });
    let mut text = match (&listed.next_cursor, &deferred) {
        (None, None) if listed.resources.is_empty() => NO_RESOURCES_MESSAGE.to_string(),
        (None, Some(_)) if listed.resources.is_empty() => NO_RESOURCES_STARTED_MESSAGE.to_string(),
        _ => serde_json::to_string(&listed.resources).unwrap_or_default(),
    };
    if let Some(cursor) = &listed.next_cursor {
        text.push_str(&format!(
            "\n\nThe server has more resources. To list them, call {LIST_MCP_RESOURCES} again with the same server and cursor {}.",
            json!(cursor)
        ));
    }
    if let Some(deferred) = deferred {
        text.push_str("\n\n");
        text.push_str(&deferred);
    }
    text
}

/// A read resource as Claude Code gives it (`contents`, each with its text, or, for binary
/// content, where it was saved: `save_blob` saves the decoded bytes and returns the file's
/// path), from the whole result of Codex's `read_mcp_resource` for a resource of `server`;
/// `None` when the result is not such JSON. [`fit_read_contents`] then holds it to the
/// model's budget.
pub fn read_contents(
    codex_result: &str,
    server: &str,
    mut save_blob: impl FnMut(&[u8], Option<&str>) -> Result<String, String>,
) -> Option<Value> {
    use base64::Engine as _;
    let result = serde_json::from_str::<Value>(codex_result).ok()?;
    let contents = result.get("contents")?.as_array()?;
    let contents = contents
        .iter()
        .map(|content| {
            let uri = content.get("uri").cloned().unwrap_or(Value::Null);
            let mime_type = content.get("mimeType").and_then(Value::as_str);
            let mut out = Map::new();
            out.insert("uri".to_string(), uri.clone());
            if let Some(mime_type) = mime_type {
                out.insert("mimeType".to_string(), json!(mime_type));
            }
            if let Some(text) = content.get("text").and_then(Value::as_str) {
                out.insert("text".to_string(), json!(text));
            } else if let Some(blob) = content.get("blob").and_then(Value::as_str) {
                let uri = uri.as_str().unwrap_or_default();
                let text = match base64::engine::general_purpose::STANDARD.decode(blob) {
                    Ok(bytes) => match save_blob(&bytes, mime_type) {
                        Ok(path) => {
                            out.insert("blobSavedTo".to_string(), json!(path));
                            blob_saved_message(&path, mime_type, bytes.len(), server, uri)
                        }
                        Err(error) => {
                            format!("Binary content could not be saved to disk: {error}")
                        }
                    },
                    Err(error) => format!("Binary content could not be saved to disk: {error}"),
                };
                out.insert("text".to_string(), json!(text));
            }
            Value::Object(out)
        })
        .collect::<Vec<_>>();
    Some(json!({ "contents": contents }))
}

/// Holds a read resource's `contents` (as [`read_contents`] gives them) to `budget` bytes
/// of result text, content by content, so that a resource larger than the model's budget
/// keeps Claude Code's shape: every content stays, with its `uri` and `mimeType`, and only
/// texts are shortened. The room the texts have is shared out evenly; a text shorter than
/// its share stays whole and leaves the rest of its share to the longer ones. `cut(text,
/// bytes)` shortens one text to about `bytes` bytes and marks where it did.
pub fn fit_read_contents(
    contents: &mut [Value],
    budget: usize,
    mut cut: impl FnMut(&str, usize) -> String,
) {
    if read_result_len(contents) <= budget {
        return;
    }
    let texts = contents
        .iter_mut()
        .map(|content| match content.get_mut("text") {
            Some(Value::String(text)) => Some(std::mem::take(text)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let lengths = texts
        .iter()
        .map(|text| text.as_ref().map_or(0, String::len))
        .collect::<Vec<_>>();
    // What the texts may take of the result: the budget less the result without them.
    let texts_budget = budget.saturating_sub(read_result_len(contents));
    // A text takes more room in the result than its own length where it has characters
    // JSON escapes, and a shortened one carries a marker: while the result is over the
    // budget, the room shared out is narrowed by as much as the texts took too much.
    let mut room = texts_budget;
    for round in 0..MAX_FIT_ROUNDS {
        if round + 1 == MAX_FIT_ROUNDS {
            room = 0;
        }
        let shares = text_shares(&lengths, room);
        for ((content, text), share) in contents.iter_mut().zip(&texts).zip(shares) {
            if let Some(text) = text {
                content["text"] = json!(if text.len() <= share {
                    text.clone()
                } else {
                    cut(text, share)
                });
            }
        }
        let len = read_result_len(contents);
        if len <= budget || room == 0 {
            return;
        }
        let texts_len = len - (budget - texts_budget);
        room = (room * texts_budget / texts_len).min(room - 1);
    }
}

/// How often [`fit_read_contents`] narrows the room of the texts before it leaves them none.
const MAX_FIT_ROUNDS: usize = 16;

/// The length of the result text for `contents`.
fn read_result_len(contents: &[Value]) -> usize {
    json!({ "contents": contents }).to_string().len()
}

/// The bytes each text of the given lengths may keep when together they have `room`: a
/// text shorter than an even share keeps its length, and what it leaves is shared among the
/// longer ones.
fn text_shares(lengths: &[usize], room: usize) -> Vec<usize> {
    let mut order = (0..lengths.len()).collect::<Vec<_>>();
    order.sort_by_key(|index| lengths[*index]);
    let mut shares = vec![0; lengths.len()];
    let mut remaining = room;
    for (position, index) in order.iter().enumerate() {
        let share = (remaining / (lengths.len() - position)).min(lengths[*index]);
        shares[*index] = share;
        remaining -= share;
    }
    shares
}

/// Claude Code's text for binary content saved to a file.
fn blob_saved_message(
    path: &str,
    mime_type: Option<&str>,
    size: usize,
    server: &str,
    uri: &str,
) -> String {
    format!(
        "[Resource from {server} at {uri}] Binary content ({}, {}) saved to {path}",
        mime_type.unwrap_or("unknown type"),
        format_file_size(size as u64)
    )
}

/// The extension a saved blob of `mime_type` gets.
pub fn blob_extension(mime_type: Option<&str>) -> &'static str {
    let kind = mime_type
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match kind.as_str() {
        "application/pdf" => "pdf",
        "application/json" => "json",
        "text/csv" => "csv",
        "text/plain" => "txt",
        "text/html" => "html",
        "text/markdown" => "md",
        "application/zip" => "zip",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/msword" => "doc",
        "application/vnd.ms-excel" => "xls",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        _ => "bin",
    }
}

#[cfg(test)]
#[path = "mcp_resources_tests.rs"]
mod tests;
