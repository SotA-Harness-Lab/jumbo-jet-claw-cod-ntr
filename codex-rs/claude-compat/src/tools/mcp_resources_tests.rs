// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::DeferredServer;
use super::ListInput;
use super::ListedResources;
use super::NO_RESOURCES_MESSAGE;
use super::NO_RESOURCES_STARTED_MESSAGE;
use super::ReadInput;
use super::fit_read_contents;
use super::list_result_text;
use super::listed_resources;
use super::read_contents;
use super::text_shares;

/// Cuts a text to its first `bytes` bytes and says how many it left out.
fn cut_end(text: &str, bytes: usize) -> String {
    format!("{}<{} cut>", &text[..bytes], text.len() - bytes)
}

/// The contents of a result, held to `budget` bytes.
fn fitted(mut contents: Value, budget: usize) -> Value {
    fit_read_contents(
        contents["contents"].as_array_mut().expect("contents"),
        budget,
        cut_end,
    );
    contents
}

#[test]
fn listed_resources_keep_their_fields_server_and_environment() {
    let codex = json!({
        "resources": [
            {"server": "docs", "environment_id": "local", "uri": "file:///a", "name": "a",
             "mimeType": "text/plain"}
        ]
    })
    .to_string();
    let listed = listed_resources(&codex).expect("resources");
    assert_eq!(listed.next_cursor, None);
    assert_eq!(
        list_result_text(&listed),
        r#"[{"server":"docs","environment_id":"local","uri":"file:///a","name":"a","mimeType":"text/plain"}]"#
    );
    assert_eq!(
        list_result_text(&ListedResources {
            resources: Vec::new(),
            next_cursor: None,
            deferred_servers: Vec::new(),
        }),
        NO_RESOURCES_MESSAGE
    );
    assert_eq!(listed_resources("{\"resources\": [{\"server\"..."), None);
}

#[test]
fn a_list_with_more_pages_says_how_to_go_on() {
    let codex = json!({
        "server": "docs",
        "resources": [{"server": "docs", "uri": "file:///a", "name": "a"}],
        "nextCursor": "page \"2\""
    })
    .to_string();
    let listed = listed_resources(&codex).expect("resources");
    assert_eq!(listed.next_cursor.as_deref(), Some("page \"2\""));
    assert_eq!(
        list_result_text(&listed),
        "[{\"server\":\"docs\",\"uri\":\"file:///a\",\"name\":\"a\"}]\n\nThe server has more resources. To list them, call ListMcpResourcesTool again with the same server and cursor \"page \\\"2\\\"\"."
    );
}

#[test]
fn calls_are_handed_to_the_codex_tools_with_their_parameters() {
    let list = ListInput::parse(json!({"server": "docs", "cursor": "next", "other": 1}))
        .expect("list input");
    assert_eq!(
        list,
        ListInput {
            server: Some("docs".to_string()),
            cursor: Some("next".to_string()),
        }
    );
    assert_eq!(
        list.codex_arguments(),
        json!({"server": "docs", "cursor": "next"})
    );
    let all = ListInput::parse(json!({"server": null})).expect("list input");
    assert_eq!(all.codex_arguments(), json!({}));

    let read = ReadInput::parse(json!({"server": "docs", "uri": "file:///a"})).expect("read input");
    assert_eq!(
        read.codex_arguments(),
        json!({"server": "docs", "uri": "file:///a"})
    );
    assert_eq!(
        ReadInput::parse(json!({"server": "docs"})),
        Err(
            "InputValidationError: ReadMcpResourceTool failed due to the following issue:\nThe required parameter `uri` is missing"
                .to_string()
        )
    );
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

#[test]
fn a_result_that_is_not_a_read_resource_is_left_alone() {
    let nothing_saved = |_: &[u8], _: Option<&str>| Err("nothing is saved here".to_string());
    assert_eq!(
        read_contents(
            "resources/read failed: no such resource",
            "docs",
            nothing_saved
        ),
        None
    );
    assert_eq!(
        read_contents(
            r#"{"server":"docs","uri":"file:///a","conte"#,
            "docs",
            nothing_saved
        ),
        None
    );
}

#[test]
fn a_list_names_the_servers_that_have_not_started() {
    let codex = json!({
        "resources": [{"server": "docs", "uri": "file:///a", "name": "a"}],
        "deferredServers": ["slow", {"server": "db", "environment_id": "remote"}]
    })
    .to_string();
    let listed = listed_resources(&codex).expect("resources");
    assert_eq!(
        listed.deferred_servers,
        vec![
            DeferredServer {
                server: "slow".to_string(),
                environment_id: None,
            },
            DeferredServer {
                server: "db".to_string(),
                environment_id: Some("remote".to_string()),
            },
        ]
    );
    assert_eq!(
        list_result_text(&listed),
        "[{\"server\":\"docs\",\"uri\":\"file:///a\",\"name\":\"a\"}]\n\nThese MCP servers have not started yet, so their resources are not listed: slow, db (environment_id \"remote\"). To start one and list its resources, call ListMcpResourcesTool again with that server."
    );

    // With nothing listed, the model is not told that there are no resources.
    let listed = listed_resources(r#"{"resources": [], "deferredServers": ["resources"]}"#)
        .expect("resources");
    assert_eq!(
        list_result_text(&listed),
        format!(
            "{NO_RESOURCES_STARTED_MESSAGE}\n\nThese MCP servers have not started yet, so their resources are not listed: resources. To start one and list its resources, call ListMcpResourcesTool again with that server."
        )
    );
}

#[test]
fn a_result_within_the_budget_is_left_whole() {
    let contents = json!({"contents": [
        {"uri": "file:///a", "mimeType": "text/plain", "text": "hello"}
    ]});
    let len = contents.to_string().len();
    assert_eq!(fitted(contents.clone(), len), contents);
}

#[test]
fn a_result_over_the_budget_keeps_every_content_and_its_fields() {
    let long = "x".repeat(1_000);
    let contents = json!({"contents": [
        {"uri": "file:///a", "mimeType": "text/plain", "text": long},
        {"uri": "file:///b", "mimeType": "text/markdown", "text": "short"},
        {"uri": "file:///c", "text": long}
    ]});
    let budget = 600;
    let fitted = fitted(contents, budget);
    assert!(fitted.to_string().len() <= budget, "{fitted}");
    let items = fitted["contents"].as_array().expect("contents");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["uri"], "file:///a");
    assert_eq!(items[0]["mimeType"], "text/plain");
    assert_eq!(
        items[1],
        json!({"uri": "file:///b", "mimeType": "text/markdown", "text": "short"})
    );
    assert_eq!(items[2]["uri"], "file:///c");
    // The two long texts are cut alike, each in its own content.
    let first = items[0]["text"].as_str().expect("text");
    let last = items[2]["text"].as_str().expect("text");
    assert_eq!(first, last);
    assert!(
        first.starts_with("xxx") && first.ends_with(" cut>"),
        "{first}"
    );
}

#[test]
fn a_text_json_escapes_still_fits() {
    let contents = json!({"contents": [
        {"uri": "file:///a", "text": "\n".repeat(1_000)}
    ]});
    let budget = 300;
    let fitted = fitted(contents, budget);
    assert!(fitted.to_string().len() <= budget, "{fitted}");
    let text = fitted["contents"][0]["text"].as_str().expect("text");
    assert!(text.starts_with('\n') && text.ends_with(" cut>"), "{text}");
}

#[test]
fn room_is_shared_among_the_texts_that_need_it() {
    assert_eq!(text_shares(&[1_000, 5, 1_000], 605), vec![300, 5, 300]);
    assert_eq!(text_shares(&[10, 20], 100), vec![10, 20]);
    assert_eq!(text_shares(&[10, 0, 20], 0), vec![0, 0, 0]);
    assert_eq!(text_shares(&[], 10), Vec::<usize>::new());
}
