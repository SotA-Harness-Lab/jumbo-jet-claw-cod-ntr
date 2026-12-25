// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! What the model sees in place of a tool's output when a `PostToolUse` hook replaces it
//! (`updatedToolOutput`, or `updatedMCPToolOutput` for an MCP tool).

use codex_protocol::models::FunctionCallOutputContentItem;
use codex_protocol::models::ImageReference;
use serde_json::Value;

use crate::tools::context::FunctionToolOutput;

/// The model's view of a hook's replacement output: a string as it is; content blocks
/// (`[{"type": "text", "text": ...}]`, also as an MCP result's `content`) as their text and
/// images; a shell command's output (`stdout`, `stderr`) as the two joined; any other value
/// as its JSON.
pub(crate) fn replacement_tool_output(value: Value) -> FunctionToolOutput {
    let blocks = match &value {
        Value::Array(blocks) => Some(blocks.as_slice()),
        Value::Object(object) => object
            .get("content")
            .and_then(Value::as_array)
            .map(Vec::as_slice),
        _ => None,
    };
    if let Some(items) = blocks.and_then(content_items) {
        return FunctionToolOutput::from_content(items, /*success*/ None);
    }
    let text = match value {
        Value::String(text) => text,
        Value::Object(object) if object.contains_key("stdout") || object.contains_key("stderr") => {
            ["stdout", "stderr"]
                .iter()
                .filter_map(|key| object.get(*key).and_then(Value::as_str))
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        }
        other => other.to_string(),
    };
    FunctionToolOutput::from_text(text, /*success*/ None)
}

/// Content blocks as the model's content items; `None` when one of them is neither text nor
/// an image given as base64 data.
fn content_items(blocks: &[Value]) -> Option<Vec<FunctionCallOutputContentItem>> {
    if blocks.is_empty() {
        return None;
    }
    blocks
        .iter()
        .map(|block| match block.get("type")?.as_str()? {
            "text" => Some(FunctionCallOutputContentItem::InputText {
                text: block.get("text")?.as_str()?.to_string(),
            }),
            "image" => {
                // An MCP image (`data`, `mimeType`) or a Claude API one
                // (`source: {type: "base64", media_type, data}`).
                let source = block.get("source").unwrap_or(block);
                let data = source.get("data")?.as_str()?;
                let mime = source
                    .get("mimeType")
                    .or_else(|| source.get("media_type"))?
                    .as_str()?;
                Some(FunctionCallOutputContentItem::InputImage {
                    image: ImageReference::Inline {
                        image_url: format!("data:{mime};base64,{data}").into(),
                    },
                    detail: None,
                })
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use codex_protocol::models::FunctionCallOutputContentItem;
    use codex_protocol::models::ImageReference;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::replacement_tool_output;

    fn body(value: serde_json::Value) -> Vec<FunctionCallOutputContentItem> {
        replacement_tool_output(value).body
    }

    fn text(text: &str) -> FunctionCallOutputContentItem {
        FunctionCallOutputContentItem::InputText {
            text: text.to_string(),
        }
    }

    #[test]
    fn a_replacement_reads_as_the_tool_output_it_stands_for() {
        assert_eq!(body(json!("[redacted]")), vec![text("[redacted]")]);
        assert_eq!(
            body(
                json!({"stdout": "[redacted]", "stderr": "", "interrupted": false, "isImage": false})
            ),
            vec![text("[redacted]")]
        );
        assert_eq!(
            body(
                json!([{"type": "text", "text": "a"}, {"type": "image", "data": "QQ==", "mimeType": "image/png"}])
            ),
            vec![
                text("a"),
                FunctionCallOutputContentItem::InputImage {
                    image: ImageReference::Inline {
                        image_url: "data:image/png;base64,QQ==".into(),
                    },
                    detail: None,
                },
            ]
        );
        assert_eq!(
            body(json!({"content": [{"type": "text", "text": "b"}], "isError": false})),
            vec![text("b")]
        );
        assert_eq!(body(json!({"ok": true})), vec![text(r#"{"ok":true}"#)]);
        assert_eq!(
            body(json!([{"type": "audio"}])),
            vec![text(r#"[{"type":"audio"}]"#)]
        );
    }
}
