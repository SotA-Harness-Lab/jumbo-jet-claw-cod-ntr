// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::McpOutput;
use super::max_mcp_output_tokens;
use super::mcp_output;
use super::mcp_tool_always_load;
use super::mcp_tool_max_result_chars;
use super::saved_mcp_output_message;
use super::unsaved_mcp_output_message;

fn text(chars: usize) -> Value {
    json!({ "type": "text", "text": "x".repeat(chars) })
}

fn image() -> Value {
    json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" })
}

fn meta(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[test]
fn max_mcp_output_tokens_reads_the_variable_as_parse_int_does() {
    assert_eq!(max_mcp_output_tokens(&|_| None), 25_000);
    assert_eq!(
        max_mcp_output_tokens(&|_| Some(" 50000tokens".to_string())),
        50_000
    );
    for unset in ["", "0", "-5", "many"] {
        assert_eq!(max_mcp_output_tokens(&|_| Some(unset.to_string())), 25_000);
    }
}

#[test]
fn tool_annotations_are_read_from_meta() {
    let annotated = meta(json!({
        "anthropic/alwaysLoad": false,
        "anthropic/maxResultSizeChars": 200_000,
    }));
    assert_eq!(mcp_tool_always_load(Some(&annotated)), Some(false));
    assert_eq!(mcp_tool_max_result_chars(Some(&annotated)), Some(200_000));
    assert_eq!(mcp_tool_always_load(None), None);
    assert_eq!(mcp_tool_max_result_chars(None), None);

    let over = meta(json!({ "anthropic/maxResultSizeChars": 9_000_000 }));
    assert_eq!(mcp_tool_max_result_chars(Some(&over)), Some(500_000));
    for invalid in [json!(0), json!(-1), json!("100")] {
        let invalid = meta(json!({ "anthropic/maxResultSizeChars": invalid }));
        assert_eq!(mcp_tool_max_result_chars(Some(&invalid)), None);
    }
}

#[test]
fn a_result_within_the_limits_is_unchanged() {
    assert_eq!(
        mcp_output(&[text(40_000)], None, false, 25_000, None),
        McpOutput::Unchanged
    );
    assert_eq!(
        mcp_output(&[text(40_000), image()], None, false, 25_000, None),
        McpOutput::Unchanged
    );
}

#[test]
fn a_large_text_result_is_saved_whatever_its_tokens() {
    // 50,001 characters are under 25,000 tokens and still over the default character limit.
    assert_eq!(
        mcp_output(&[text(50_001)], None, false, 25_000, None),
        McpOutput::Save {
            contents: "x".repeat(50_001),
            format: "Plain text",
        }
    );
    // Over the token limit while under the character limit.
    assert_eq!(
        mcp_output(&[text(4_001)], None, false, 1_000, None),
        McpOutput::Save {
            contents: "x".repeat(4_001),
            format: "Plain text",
        }
    );
    // Several blocks are saved as their JSON.
    let blocks = [text(30_000), text(30_000)];
    assert_eq!(
        mcp_output(&blocks, None, false, 25_000, None),
        McpOutput::Save {
            contents: serde_json::to_string_pretty(&blocks).unwrap_or_default(),
            format: "JSON array",
        }
    );
    // Structured content is what the model sees, and is saved instead.
    let structured = json!({ "rows": "x".repeat(60_000) });
    assert_eq!(
        mcp_output(&[text(10)], Some(&structured), false, 25_000, None),
        McpOutput::Save {
            contents: structured.to_string(),
            format: "JSON",
        }
    );
}

#[test]
fn max_result_size_chars_replaces_the_text_limits() {
    assert_eq!(
        mcp_output(&[text(150_000)], None, false, 25_000, Some(200_000)),
        McpOutput::Unchanged
    );
    assert_eq!(
        mcp_output(&[text(200_001)], None, false, 25_000, Some(200_000)),
        McpOutput::Save {
            contents: "x".repeat(200_001),
            format: "Plain text",
        }
    );
}

#[test]
fn an_error_result_is_left_alone() {
    assert_eq!(
        mcp_output(&[text(80_000)], None, true, 25_000, None),
        McpOutput::Unchanged
    );
}

#[test]
fn a_result_with_images_is_cut_to_the_token_limit() {
    // 1,000 tokens are 4,000 characters: the text takes 3,000 and the image would take 6,400.
    let McpOutput::Truncated(blocks) = mcp_output(
        &[text(3_000), image(), text(5_000)],
        None,
        false,
        1_000,
        None,
    ) else {
        panic!("expected a truncated result");
    };
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0], text(3_000));
    assert_eq!(blocks[1], text(1_000));
    let notice = blocks[2]["text"].as_str().unwrap_or_default();
    assert!(notice.starts_with("\n\n[OUTPUT TRUNCATED - exceeded 1000 token limit]\n\n"));
    assert!(notice.contains("results may be incomplete."));
}

#[test]
fn the_model_is_told_where_the_result_was_saved() {
    let message = saved_mcp_output_message("/tmp/out.txt", 1_234_567, "Plain text");
    assert!(message.starts_with(
        "Error: result (1,234,567 characters) exceeds maximum allowed tokens. Output has been saved to /tmp/out.txt.\nFormat: Plain text\n"
    ));
    assert!(
        message.contains("read the content from the file at /tmp/out.txt in sequential chunks")
    );
    assert_eq!(
        unsaved_mcp_output_message(999, "disk full"),
        "Error: result (999 characters) exceeds maximum allowed tokens. Failed to save output to file: disk full. If this MCP server provides pagination or filtering tools, use them to retrieve specific portions of the data."
    );
}
