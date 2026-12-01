// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `ListMcpResourcesTool` and `ReadMcpResourceTool`: their descriptions,
//! parameters and the text of their results, made from what Codex's own resource tools
//! return.

use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::format_file_size;

pub const LIST_MCP_RESOURCES: &str = "ListMcpResourcesTool";
pub const READ_MCP_RESOURCE: &str = "ReadMcpResourceTool";

pub const LIST_DESCRIPTION: &str = "
List available resources from configured MCP servers.
Each returned resource will include all standard MCP resource fields plus a 'server' field 
indicating which server the resource belongs to.

Parameters:
- server (optional): The name of a specific MCP server to get resources from. If not provided,
  resources from all servers will be returned.
";
pub const LIST_SERVER_PARAM_DESCRIPTION: &str = "Optional server name to filter resources by";

pub const READ_DESCRIPTION: &str = "
Reads a specific resource from an MCP server, identified by server name and resource URI.

Parameters:
- server (required): The name of the MCP server from which to read the resource
- uri (required): The URI of the resource to read
";
pub const READ_SERVER_PARAM_DESCRIPTION: &str = "The MCP server name";
pub const READ_URI_PARAM_DESCRIPTION: &str = "The resource URI to read";

pub const NO_RESOURCES_MESSAGE: &str =
    "No resources found. MCP servers may still provide tools even if they have no resources.";

/// The resources of a `list_mcp_resources` result (`resources`, each with its `server`), as
/// Claude Code lists them; `None` when the result is not such JSON (cut short, say).
pub fn listed_resources(codex_result: &str) -> Option<Vec<Value>> {
    let result: Value = serde_json::from_str(codex_result).ok()?;
    let resources = result.get("resources")?.as_array()?;
    Some(
        resources
            .iter()
            .map(|resource| {
                let mut resource = resource.clone();
                if let Some(fields) = resource.as_object_mut() {
                    // Codex's own field for servers of several environments; `retain` keeps
                    // the order of the other fields, where `remove` would not.
                    fields.retain(|key, _| key != "environment_id");
                }
                resource
            })
            .collect(),
    )
}

/// The text the model receives for listed resources.
pub fn list_result_text(resources: &[Value]) -> String {
    if resources.is_empty() {
        return NO_RESOURCES_MESSAGE.to_string();
    }
    serde_json::to_string(resources).unwrap_or_default()
}

/// One content of a read resource, as Claude Code gives it: its text, or, for binary content,
/// where it was saved (`save_blob` saves the decoded bytes and returns the file's path).
pub fn read_contents(
    codex_result: &str,
    server: &str,
    mut save_blob: impl FnMut(&[u8], Option<&str>) -> Result<String, String>,
) -> Option<Value> {
    use base64::Engine as _;
    let result: Value = serde_json::from_str(codex_result).ok()?;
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
