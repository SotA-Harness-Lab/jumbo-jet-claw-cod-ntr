// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::NO_RESOURCES_MESSAGE;
use super::list_result_text;
use super::listed_resources;
use super::read_contents;

#[test]
fn listed_resources_keep_their_fields_and_server() {
    let codex = json!({
        "resources": [
            {"server": "docs", "environment_id": "local", "uri": "file:///a", "name": "a",
             "mimeType": "text/plain"}
        ],
        "next_cursor": null
    })
    .to_string();
    let resources = listed_resources(&codex).expect("resources");
    assert_eq!(
        list_result_text(&resources),
        r#"[{"server":"docs","uri":"file:///a","name":"a","mimeType":"text/plain"}]"#
    );
    assert_eq!(list_result_text(&[]), NO_RESOURCES_MESSAGE);
    assert_eq!(listed_resources("{\"resources\": [{\"server\"..."), None);
}

#[test]
fn a_read_resource_keeps_text_and_saves_binary_content() {
    let codex = json!({
        "server": "docs",
        "uri": "file:///a",
        "contents": [
            {"uri": "file:///a", "mimeType": "text/plain", "text": "hello"},
            {"uri": "file:///b.png", "mimeType": "image/png", "blob": "AAEC"}
        ]
    })
    .to_string();
    let mut saved = Vec::new();
    let result = read_contents(&codex, "docs", |bytes, mime_type| {
        saved.push((bytes.to_vec(), mime_type.map(str::to_string)));
        Ok("/tmp/b.png".to_string())
    })
    .expect("contents");
    assert_eq!(saved, vec![(vec![0, 1, 2], Some("image/png".to_string()))]);
    assert_eq!(
        result,
        json!({"contents": [
            {"uri": "file:///a", "mimeType": "text/plain", "text": "hello"},
            {"uri": "file:///b.png", "mimeType": "image/png", "blobSavedTo": "/tmp/b.png",
             "text": "[Resource from docs at file:///b.png] Binary content (image/png, 3 bytes) saved to /tmp/b.png"}
        ]})
    );
}
