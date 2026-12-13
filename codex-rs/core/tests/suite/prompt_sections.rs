// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The user's text for a section of a model's instructions is in a session's requests from the
//! first one on, and a change of it leaves the requests of a resumed session as they were.

use anyhow::Result;
use codex_protocol::openai_models::ToolMode;
use core_test_support::request_prefix::report;
use core_test_support::responses::ResponsesRequest;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::TestCodexBuilder;
use core_test_support::test_codex::test_codex;
use test_case::test_case;

const INSTRUCTIONS: &str =
    "You are an agent.\n\n# Style\n\nOriginal style text.\n\n# Work\n\nOriginal work text.\n";

/// A session whose `style` section is `text`. `responses_lite` puts the instructions into the
/// history, where other models take them in a field of the request.
fn builder(responses_lite: bool, text: &'static str) -> TestCodexBuilder {
    test_codex()
        .with_model_info_override("gpt-5.4", move |model| {
            model.use_responses_lite = responses_lite;
            if responses_lite {
                model.tool_mode = Some(ToolMode::CodeMode);
            }
            model
                .model_messages
                .get_or_insert_default()
                .instructions_template = Some(INSTRUCTIONS.into());
        })
        .with_pre_build_hook(move |home| {
            let dir = home.join("prompt-sections");
            std::fs::create_dir_all(&dir).expect("create prompt-sections");
            std::fs::write(dir.join("style.md"), format!("# Style\n\n{text}\n"))
                .expect("write the section");
        })
}

#[test_case(false; "instructions field")]
#[test_case(true; "instructions in the history")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_keeps_the_sections_it_started_with(responses_lite: bool) -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let reply = |step: usize| {
        sse(vec![
            ev_response_created(&format!("resp-{step}")),
            ev_assistant_message(&format!("msg-{step}"), "Done."),
            ev_completed(&format!("resp-{step}")),
        ])
    };
    let mock = mount_sse_sequence(&server, vec![reply(0), reply(1), reply(2)]).await;
    let test = builder(responses_lite, "First text of the user.")
        .build_with_auto_env(&server)
        .await?;
    test.submit_text_turn("first").await?;
    let resumed = builder(responses_lite, "Second text of the user.")
        .restart_with_auto_env(&server, &test)
        .await?;
    resumed.submit_text_turn("second").await?;
    let fresh = builder(responses_lite, "Second text of the user.")
        .build_with_auto_env(&server)
        .await?;
    fresh.submit_text_turn("third").await?;

    let bodies = mock
        .requests()
        .iter()
        .map(ResponsesRequest::body_json)
        .collect::<Vec<_>>();
    for (index, body) in bodies.iter().enumerate() {
        let body = body.to_string();
        let first = index < 2;
        assert_eq!(body.contains("First text of the user."), first, "{index}");
        assert_eq!(body.contains("Second text of the user."), !first, "{index}");
        assert!(!body.contains("Original style text."), "{index}");
        assert!(body.contains("Original work text."), "{index}");
    }
    assert!(report("resume", &bodies[0], &bodies[1]).is_whole());
    Ok(())
}
