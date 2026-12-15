// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `asyncRewake` hooks of Claude Code's settings files: a background hook whose exit code 2
//! wakes the idle session with what it wrote.

use std::fs;

use anyhow::Result;
use codex_features::Feature;
use codex_protocol::models::PermissionProfile;
use codex_protocol::protocol::EventMsg;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::test_codex;
use core_test_support::wait_for_event;
use pretty_assertions::assert_eq;
use serde_json::json;
use tempfile::TempDir;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn async_rewake_exit_code_two_wakes_the_idle_session() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let responses = mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("resp-1"),
                ev_assistant_message("msg-1", "on it"),
                ev_completed("resp-1"),
            ]),
            // Nobody types anything: this answers the turn the hook's exit starts.
            sse(vec![
                ev_response_created("resp-2"),
                ev_assistant_message("msg-2", "the tests failed"),
                ev_completed("resp-2"),
            ]),
        ],
    )
    .await;

    let gate = TempDir::new()?;
    let release = gate.path().join("release");
    let done = gate.path().join("done");
    // The hook waits until the first turn has ended, and runs to exit code 2 once only.
    let command = format!(
        "[ -f '{done}' ] && exit 0; while [ ! -f '{release}' ]; do sleep 0.05; done; touch '{done}'; echo 'tests failed' >&2; exit 2",
        done = done.display(),
        release = release.display(),
    );
    let settings_command = command.clone();
    let test = test_codex()
        .with_config(move |config| {
            config
                .features
                .enable(Feature::CodexHooks)
                .expect("enable hooks");
            config
                .features
                .enable(Feature::WakeOnAgentMessages)
                .expect("enable the wake");
            // The project's hooks run without Codex's trust prompt.
            config.bypass_hook_trust = true;
            let dir = config.cwd.join(".claude");
            fs::create_dir_all(&dir).expect("create .claude");
            fs::write(
                dir.join("settings.json"),
                json!({
                    "hooks": {
                        "UserPromptSubmit": [{ "hooks": [{
                            "type": "command",
                            "command": settings_command,
                            "asyncRewake": true,
                        }]}],
                    }
                })
                .to_string(),
            )
            .expect("write the project's settings");
        })
        .build(&server)
        .await?;

    test.submit_turn_with_permission_profile("run the tests", PermissionProfile::Disabled)
        .await?;
    assert_eq!(
        responses.requests().len(),
        1,
        "the first turn has ended alone"
    );

    fs::write(&release, "")?;
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;

    let requests = responses.requests();
    assert_eq!(requests.len(), 2, "the hook's exit started a turn");
    assert!(
        !requests[0].has_content_kinds(&["hooks.async_rewake"]),
        "the hook had not ended when the first turn did"
    );
    assert!(requests[1].has_content_kinds(&["hooks.async_rewake"]));
    assert!(
        requests[1].message_input_texts("user").contains(&format!(
            "<system-reminder>\nUserPromptSubmit hook blocking error from command \"{command}\": tests failed\n</system-reminder>"
        )),
        "the model reads what the hook wrote"
    );

    Ok(())
}
