// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

fn blocks(value: Value) -> Vec<acp::ContentBlock> {
    serde_json::from_value(value).expect("content block fixture")
}

#[test]
fn text_and_images_pass_through() {
    let input = user_input(&blocks(json!([
        { "type": "text", "text": "Look at this" },
        { "type": "image", "mimeType": "image/png", "data": "QUJD" },
    ])))
    .expect("supported blocks");
    assert_eq!(
        input,
        vec![
            UserInput::Text {
                text: "Look at this".to_string(),
                text_elements: Vec::new(),
            },
            UserInput::Image {
                image: ImageReference::Inline {
                    url: "data:image/png;base64,QUJD".to_string(),
                },
                detail: None,
            },
        ]
    );
}

#[test]
fn resources_become_links_and_context() {
    let input = user_input(&blocks(json!([
        { "type": "resource_link", "name": "main.rs", "uri": "file:///w/src/main.rs" },
        {
            "type": "resource",
            "resource": { "uri": "file:///w/notes.md", "text": "remember this" },
        },
    ])))
    .expect("supported blocks");
    assert_eq!(
        input,
        vec![
            UserInput::Text {
                text: "[@main.rs](file:///w/src/main.rs)".to_string(),
                text_elements: Vec::new(),
            },
            UserInput::Text {
                text: "[@notes.md](file:///w/notes.md)\n<context ref=\"file:///w/notes.md\">\n\
                       remember this\n</context>"
                    .to_string(),
                text_elements: Vec::new(),
            },
        ]
    );
}

#[test]
fn audio_and_binary_resources_are_refused() {
    let audio = user_input(&blocks(json!([
        { "type": "audio", "mimeType": "audio/wav", "data": "QUJD" },
    ])))
    .expect_err("audio is refused");
    assert_eq!(audio.code, crate::jsonrpc::INVALID_PARAMS);

    let blob = user_input(&blocks(json!([
        { "type": "resource", "resource": { "uri": "file:///w/a.bin", "blob": "QUJD" } },
    ])))
    .expect_err("binary resources are refused");
    assert_eq!(blob.code, crate::jsonrpc::INVALID_PARAMS);
}

#[test]
fn plain_text_joins_the_text_blocks() {
    let text = plain_text(&blocks(json!([
        { "type": "text", "text": "1" },
        { "type": "image", "mimeType": "image/png", "data": "QUJD" },
        { "type": "text", "text": "second answer" },
    ])));
    assert_eq!(text, "1\nsecond answer");
}
