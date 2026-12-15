// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! How much of an MCP tool's result Claude Code gives the model: `MAX_MCP_OUTPUT_TOKENS`, a
//! tool's `_meta["anthropic/maxResultSizeChars"]`, and the result saved to a file when it is
//! larger than they allow. A tool's `_meta["anthropic/alwaysLoad"]` is read here too.

use serde_json::Map;
use serde_json::Value;

/// `MAX_MCP_OUTPUT_TOKENS` when it is unset.
pub const DEFAULT_MAX_MCP_OUTPUT_TOKENS: usize = 25_000;

/// The characters of text a result may have before it is saved to a file, for a tool that
/// does not set `anthropic/maxResultSizeChars`.
pub const DEFAULT_MAX_MCP_RESULT_CHARS: usize = 50_000;

/// The most `anthropic/maxResultSizeChars` can raise a tool's limit to.
pub const MAX_MCP_RESULT_CHARS_CEILING: usize = 500_000;

/// The tokens an image is counted as.
const IMAGE_TOKENS: usize = 1_600;

/// The characters of text a token is counted as.
const CHARS_PER_TOKEN: usize = 4;

const ALWAYS_LOAD_META: &str = "anthropic/alwaysLoad";
const MAX_RESULT_SIZE_CHARS_META: &str = "anthropic/maxResultSizeChars";

/// `MAX_MCP_OUTPUT_TOKENS` read through `env` as Claude Code reads it (`parseInt`, a positive
/// number), or [`DEFAULT_MAX_MCP_OUTPUT_TOKENS`].
pub fn max_mcp_output_tokens(env: &dyn Fn(&str) -> Option<String>) -> usize {
    env("MAX_MCP_OUTPUT_TOKENS")
        .and_then(|value| crate::mcp::parse_int(&value))
        .and_then(|tokens| usize::try_from(tokens).ok())
        .filter(|tokens| *tokens > 0)
        .unwrap_or(DEFAULT_MAX_MCP_OUTPUT_TOKENS)
}

/// A tool's `_meta["anthropic/alwaysLoad"]`: whether it asks to be offered upfront (`true`) or
/// to stay deferred (`false`).
pub fn mcp_tool_always_load(meta: Option<&Map<String, Value>>) -> Option<bool> {
    meta?.get(ALWAYS_LOAD_META)?.as_bool()
}

/// A tool's `_meta["anthropic/maxResultSizeChars"]`, when it is a positive number, at most
/// [`MAX_MCP_RESULT_CHARS_CEILING`].
pub fn mcp_tool_max_result_chars(meta: Option<&Map<String, Value>>) -> Option<usize> {
    let chars = meta?.get(MAX_RESULT_SIZE_CHARS_META)?.as_f64()?;
    (chars >= 1.0).then(|| (chars as usize).min(MAX_MCP_RESULT_CHARS_CEILING))
}

/// What becomes of an MCP tool's result before the model sees it.
#[derive(Debug, Clone, PartialEq)]
pub enum McpOutput {
    /// It fits.
    Unchanged,
    /// It is too large and has no images: `contents` go to a file, which the model is told
    /// to read, `format` saying what they are.
    Save {
        contents: String,
        format: &'static str,
    },
    /// It is too large and has images: the content blocks that fit, the notice last.
    Truncated(Vec<Value>),
}

/// Decides what becomes of a successful result whose model-visible part is
/// `structured_content` when there is one, else `content` (MCP content blocks).
///
/// Text, and an image counted as 1,600 tokens, is measured at four characters a token. A
/// result over `max_tokens` is saved to a file, or cut to fit when it has images. A text
/// result over `max_result_chars` (the tool's `anthropic/maxResultSizeChars`, else
/// [`DEFAULT_MAX_MCP_RESULT_CHARS`]) is saved too; a tool that sets the annotation is held
/// to it instead of `max_tokens` for text. A failed result is left alone.
pub fn mcp_output(
    content: &[Value],
    structured_content: Option<&Value>,
    is_error: bool,
    max_tokens: usize,
    max_result_chars: Option<usize>,
) -> McpOutput {
    if is_error {
        return McpOutput::Unchanged;
    }
    if let Some(structured) = structured_content.filter(|value| !value.is_null()) {
        let contents = structured.to_string();
        let chars = contents.chars().count();
        return if over_text_limits(chars, max_tokens, max_result_chars) {
            McpOutput::Save {
                contents,
                format: "JSON",
            }
        } else {
            McpOutput::Unchanged
        };
    }
    let has_images = content.iter().any(is_image);
    if has_images {
        let tokens = content.iter().map(block_tokens).sum::<usize>();
        return if tokens > max_tokens {
            McpOutput::Truncated(truncate_blocks(content, max_tokens))
        } else {
            McpOutput::Unchanged
        };
    }
    let chars = content.iter().map(block_chars).sum::<usize>();
    if !over_text_limits(chars, max_tokens, max_result_chars) {
        return McpOutput::Unchanged;
    }
    match single_text(content) {
        Some(text) => McpOutput::Save {
            contents: text.to_string(),
            format: "Plain text",
        },
        None => McpOutput::Save {
            contents: serde_json::to_string_pretty(content).unwrap_or_default(),
            format: "JSON array",
        },
    }
}

fn over_text_limits(chars: usize, max_tokens: usize, max_result_chars: Option<usize>) -> bool {
    match max_result_chars {
        Some(limit) => chars > limit,
        None => {
            chars > DEFAULT_MAX_MCP_RESULT_CHARS || chars.div_ceil(CHARS_PER_TOKEN) > max_tokens
        }
    }
}

fn is_image(block: &Value) -> bool {
    block.get("type").and_then(Value::as_str) == Some("image")
}

fn block_text(block: &Value) -> Option<&str> {
    if block.get("type").and_then(Value::as_str) != Some("text") {
        return None;
    }
    block.get("text").and_then(Value::as_str)
}

/// The characters a block counts as: a text block's text, any other block's JSON.
fn block_chars(block: &Value) -> usize {
    match block_text(block) {
        Some(text) => text.chars().count(),
        None => block.to_string().chars().count(),
    }
}

fn block_tokens(block: &Value) -> usize {
    if is_image(block) {
        IMAGE_TOKENS
    } else {
        block_chars(block).div_ceil(CHARS_PER_TOKEN)
    }
}

/// The text of a result that is one bare text block, saved as it is rather than as JSON.
fn single_text(content: &[Value]) -> Option<&str> {
    let [block] = content else {
        return None;
    };
    let object = block.as_object()?;
    if object.contains_key("annotations") || object.contains_key("_meta") {
        return None;
    }
    block_text(block)
}

/// The blocks that fit in `max_tokens` (text cut at the limit, an image whole or not at
/// all), followed by Claude Code's notice of the cut.
fn truncate_blocks(content: &[Value], max_tokens: usize) -> Vec<Value> {
    let max_chars = max_tokens.saturating_mul(CHARS_PER_TOKEN);
    let mut used = 0;
    let mut kept = Vec::new();
    for block in content {
        if let Some(text) = block_text(block) {
            let remaining = max_chars.saturating_sub(used);
            if remaining == 0 {
                break;
            }
            let chars = text.chars().count();
            if chars <= remaining {
                kept.push(block.clone());
                used += chars;
            } else {
                let cut = text.chars().take(remaining).collect::<String>();
                kept.push(serde_json::json!({ "type": "text", "text": cut }));
                break;
            }
        } else if is_image(block) {
            let image_chars = IMAGE_TOKENS * CHARS_PER_TOKEN;
            if used + image_chars <= max_chars {
                kept.push(block.clone());
                used += image_chars;
            }
        } else {
            kept.push(block.clone());
        }
    }
    kept.push(serde_json::json!({
        "type": "text",
        "text": format!(
            codex_prompt_texts::text!("claude-compat/mcp_output/truncated.md"),
            max_tokens = max_tokens
        ),
    }));
    kept
}

/// What the model is told in place of a result saved to `path`: `chars` characters of
/// `format`.
pub fn saved_mcp_output_message(path: &str, chars: usize, format: &str) -> String {
    let chars = grouped(chars);
    format!(
        codex_prompt_texts::text!("claude-compat/mcp_output/saved.md"),
        chars = chars,
        path = path,
        format = format
    )
}

/// What the model is told in place of a result of `chars` characters that could not be
/// saved.
pub fn unsaved_mcp_output_message(chars: usize, error: &str) -> String {
    let chars = grouped(chars);
    format!(
        codex_prompt_texts::text!("claude-compat/mcp_output/unsaved.md"),
        chars = chars,
        error = error
    )
}

/// `count` with its thousands separated by commas, as JavaScript's `toLocaleString` writes it
/// in English.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
#[path = "mcp_output_tests.rs"]
mod tests;
