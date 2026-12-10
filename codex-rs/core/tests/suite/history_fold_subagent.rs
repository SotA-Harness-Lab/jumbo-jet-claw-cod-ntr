// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A subagent reads its parent's history by the parent's ids, and cannot fold it.

use std::time::Duration;

use anyhow::Result;
use codex_features::Feature;
use codex_protocol::protocol::EventMsg;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_claude_tool_call;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_once_match;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::test_codex;
use core_test_support::wait_for_event;
use serde_json::json;

const FIRST_PROMPT: &str = "Remember the code word.";
const CODE_WORD: &str = "needle-parent-4271";
const SPAWN_PROMPT: &str = "Start the reader.";
const SPAWN_CALL_ID: &str = "spawn-reader";
const CHILD_PROMPT: &str = "Read the parent's first turn back.";
const READ_CALL_ID: &str = "child-read-parent";
const FOLD_CALL_ID: &str = "child-fold-parent";

fn body_contains(request: &wiremock::Request, text: &str) -> bool {
    String::from_utf8_lossy(&request.body).contains(text)
}

/// The namespace of a thread's history ids: the last eight hex digits of its id.
fn namespace(thread_id: codex_protocol::ThreadId) -> String {
    let hex = thread_id
        .to_string()
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<Vec<char>>();
    hex[hex.len() - 8..].iter().collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_subagent_reads_its_parents_items_and_cannot_fold_them() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let test = test_codex()
        .with_config(|config| {
            for feature in [Feature::Collab, Feature::MultiAgentV2] {
                config.features.enable(feature).expect("enable multi-agent");
            }
            config
                .features
                .disable(Feature::EnableRequestCompression)
                .expect("disable request compression for mock matching");
            config.mod_config.harness.context_folding = Some(true);
        })
        .build_with_auto_env(&server)
        .await?;
    let parent = namespace(test.session_configured.thread_id);
    let range = format!("{parent}/1-100");

    mount_sse_once_match(
        &server,
        |request: &wiremock::Request| {
            body_contains(request, FIRST_PROMPT) && !body_contains(request, SPAWN_PROMPT)
        },
        sse(vec![
            ev_response_created("parent-first"),
            ev_assistant_message("parent-word", &format!("The code word is {CODE_WORD}.")),
            ev_completed("parent-first"),
        ]),
    )
    .await;
    let spawn_args = json!({
        "description": "parent reader",
        "prompt": CHILD_PROMPT,
        "run_in_background": true,
    });
    mount_sse_once_match(
        &server,
        |request: &wiremock::Request| {
            body_contains(request, SPAWN_PROMPT) && !body_contains(request, SPAWN_CALL_ID)
        },
        sse(vec![
            ev_response_created("parent-spawn"),
            ev_claude_tool_call(SPAWN_CALL_ID, "Agent", &spawn_args),
            ev_completed("parent-spawn"),
        ]),
    )
    .await;
    mount_sse_once_match(
        &server,
        |request: &wiremock::Request| body_contains(request, SPAWN_CALL_ID),
        sse(vec![
            ev_response_created("parent-done"),
            ev_assistant_message("parent-message", "The reader has started."),
            ev_completed("parent-done"),
        ]),
    )
    .await;
    mount_sse_once_match(
        &server,
        |request: &wiremock::Request| {
            body_contains(request, CHILD_PROMPT)
                && !body_contains(request, SPAWN_CALL_ID)
                && !body_contains(request, READ_CALL_ID)
        },
        sse(vec![
            ev_response_created("child-read"),
            ev_claude_tool_call(READ_CALL_ID, "read_history", &json!({ "ids": [range] })),
            ev_completed("child-read"),
        ]),
    )
    .await;
    let after_read = mount_sse_once_match(
        &server,
        |request: &wiremock::Request| {
            body_contains(request, READ_CALL_ID) && !body_contains(request, FOLD_CALL_ID)
        },
        sse(vec![
            ev_response_created("child-fold"),
            ev_claude_tool_call(
                FOLD_CALL_ID,
                "fold_history",
                &json!({ "folds": [{
                    "from": format!("{parent}/1"),
                    "to": format!("{parent}/100"),
                    "topic": "the parent's first turn",
                    "summary": "the code word",
                }] }),
            ),
            ev_completed("child-fold"),
        ]),
    )
    .await;
    let after_fold = mount_sse_once_match(
        &server,
        |request: &wiremock::Request| body_contains(request, FOLD_CALL_ID),
        sse(vec![
            ev_response_created("child-done"),
            ev_assistant_message("child-message", "Done."),
            ev_completed("child-done"),
        ]),
    )
    .await;

    test.submit_turn(FIRST_PROMPT).await?;
    let mut created_threads = test.thread_manager.subscribe_thread_created();
    test.submit_turn(SPAWN_PROMPT).await?;
    let child_id = tokio::time::timeout(Duration::from_secs(10), created_threads.recv()).await??;
    let child = test.thread_manager.get_thread(child_id).await?;
    wait_for_event(&child, |event| matches!(event, EventMsg::TurnComplete(_))).await;

    let read = after_read
        .single_request()
        .function_call_output_text(READ_CALL_ID)
        .expect("read_history output");
    assert!(read.contains(CODE_WORD), "{read}");
    let fold = after_fold
        .single_request()
        .function_call_output_text(FOLD_CALL_ID)
        .expect("fold_history output");
    assert!(
        fold.contains("names no item of this session's current context"),
        "{fold}"
    );
    Ok(())
}
