// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The model is told when the branch or HEAD changed under it, after what it was sent before,
//! and not when its own Git command did it.

use std::path::Path;
use std::process::Command;
use std::process::Stdio;

use anyhow::Result;
use codex_protocol::models::PermissionProfile;
use core_test_support::request_prefix::report;
use core_test_support::responses::ResponsesRequest;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_bash_call;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::TestCodexBuilder;
use core_test_support::test_codex::test_codex;
use pretty_assertions::assert_eq;

const COMMIT: &str = "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false commit -q --allow-empty -m x";

fn run(dir: &Path, command: &str) {
    let status = Command::new("sh")
        .args(["-c", command])
        .current_dir(dir)
        .stdin(Stdio::null())
        .status()
        .expect("run a command");
    assert!(status.success(), "{command}");
}

fn notes(request: &ResponsesRequest) -> Vec<String> {
    request
        .message_input_texts("developer")
        .into_iter()
        .filter(|text| text.contains("<git_head_change>"))
        .collect()
}

fn builder(enabled: Option<bool>) -> TestCodexBuilder {
    test_codex().with_config(move |config| config.mod_config.harness.git_head_notes = enabled)
}

fn says(step: usize) -> String {
    sse(vec![
        ev_response_created(&format!("resp-{step}")),
        ev_assistant_message(&format!("msg-{step}"), "Done."),
        ev_completed(&format!("resp-{step}")),
    ])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_change_from_outside_is_told() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mock = mount_sse_sequence(
        &server,
        vec![
            says(0),
            says(1),
            sse(vec![
                ev_response_created("resp-2"),
                ev_bash_call("call-commit", COMMIT),
                ev_completed("resp-2"),
            ]),
            says(3),
            says(4),
        ],
    )
    .await;
    let test = builder(/*enabled*/ None).build(&server).await?;
    run(test.cwd_path(), "git init -q");
    run(test.cwd_path(), "git symbolic-ref HEAD refs/heads/main");
    run(test.cwd_path(), COMMIT);
    let turn = |prompt: &'static str| {
        test.submit_turn_with_permission_profile(prompt, PermissionProfile::Disabled)
    };

    turn("first").await?;
    run(test.cwd_path(), "git checkout -q -b topic");
    run(test.cwd_path(), COMMIT);
    turn("second").await?;
    turn("commit").await?;
    run(test.cwd_path(), "git checkout -q main");
    turn("third").await?;

    let requests = mock.requests();
    assert_eq!(
        requests
            .iter()
            .map(|request| notes(request).len())
            .collect::<Vec<_>>(),
        vec![0, 1, 1, 1, 2]
    );
    let told = notes(&requests[4]);
    assert!(
        told[0].contains("- Branch: `main` -> `topic`\n- HEAD: "),
        "{told:?}"
    );
    assert!(
        told[1].contains("- Branch: `topic` -> `main`\n- HEAD: "),
        "{told:?}"
    );
    for (index, pair) in requests.windows(2).enumerate() {
        let shared = report(
            &format!("request {}", index + 1),
            &pair[0].body_json(),
            &pair[1].body_json(),
        );
        assert!(shared.is_whole(), "request {}", index + 1);
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_setting_turns_the_notes_off() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mock = mount_sse_sequence(&server, vec![says(0), says(1)]).await;
    let test = builder(Some(false)).build(&server).await?;
    run(test.cwd_path(), "git init -q");
    run(test.cwd_path(), COMMIT);
    test.submit_turn("first").await?;
    run(test.cwd_path(), COMMIT);
    test.submit_turn("second").await?;

    assert_eq!(
        mock.requests().iter().map(notes).collect::<Vec<_>>(),
        vec![Vec::<String>::new(), Vec::new()]
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_resumed_session_is_told_of_a_change_made_while_it_was_closed() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let repo = tempfile::tempdir()?;
    run(repo.path(), "git init -q");
    run(repo.path(), "git symbolic-ref HEAD refs/heads/main");
    run(repo.path(), COMMIT);
    let in_repo = || {
        let cwd = repo.path().to_path_buf();
        builder(/*enabled*/ None)
            .with_config(move |config| config.cwd = cwd.try_into().expect("absolute path"))
    };

    let server = start_mock_server().await;
    let mock = mount_sse_sequence(&server, vec![says(0), says(1)]).await;
    let test = in_repo().build(&server).await?;
    test.submit_turn("first").await?;
    run(repo.path(), "git checkout -q -b topic");
    let resumed = in_repo().restart(&server, &test).await?;
    resumed.submit_turn("second").await?;

    let requests = mock.requests();
    assert_eq!(notes(&requests[0]), Vec::<String>::new());
    let told = notes(&requests[1]);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("- Branch: `main` -> `topic`"), "{told:?}");
    Ok(())
}
