// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: test through Claude Code's tool set

//! Local system aliases must admit whole patches before ordinary sandboxed execution.

use anyhow::Result;
use codex_core::TurnInputRequest;
use codex_protocol::config_types::ApprovalsReviewer;
use codex_protocol::models::PermissionProfile;
use codex_protocol::protocol::AskForApproval;
use codex_protocol::protocol::EventMsg;
use codex_protocol::user_input::UserInput;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_bash_call;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_edit_call;
use core_test_support::responses::ev_read_call;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::ev_write_call;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_remote;
use core_test_support::skip_if_sandbox;
use core_test_support::test_codex::test_codex;
use core_test_support::wait_for_event;
use pretty_assertions::assert_eq;
use test_case::test_case;

/// One model response that makes the tool call `call`.
fn tool_call_response(response_id: &str, call: serde_json::Value) -> String {
    sse(vec![
        ev_response_created(response_id),
        call,
        ev_completed(response_id),
    ])
}

// The `freeform` case changes the files with `Edit` and `Write`; the `shell interception`
// case sends patch text in a `Bash` heredoc.
#[test_case(false; "freeform")]
#[test_case(true; "shell interception")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn case_variant_metadata_patch_cannot_write_without_approval(shell: bool) -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_sandbox!(Ok(()));
    skip_if_remote!(Ok(()), "exercises native macOS case aliases");
    let server = start_mock_server().await;
    let test = test_codex()
        .with_config(|config| {
            config.workspace_roots = vec![config.cwd.clone()];
            config
                .permissions
                .set_workspace_roots(config.workspace_roots.clone());
            config.approvals_reviewer = ApprovalsReviewer::User;
            config
                .permissions
                .approval_policy
                .set(AskForApproval::Never)
                .expect("disable approvals in the regression");
            config
                .permissions
                .set_permission_profile(PermissionProfile::workspace_write())
                .expect("set workspace permissions");
        })
        .build_with_auto_env(&server)
        .await?;
    std::fs::create_dir_all(test.cwd_path().join(".git"))?;
    std::fs::write(test.cwd_path().join(".git/config"), "# original\n")?;
    std::fs::write(test.cwd_path().join("notes.txt"), "# original\n")?;
    if !test.cwd_path().join(".GIT/config").exists() {
        // The reported alias requires a case-insensitive filesystem.
        return Ok(());
    }
    let mut events = Vec::new();
    for (call_id, file) in [("control", "notes.txt"), ("protected", ".GIT/config")] {
        if shell {
            let patch = format!(
                "*** Begin Patch\n*** Update File: {file}\n@@\n-# original\n+# changed\n*** End Patch"
            );
            events.push(tool_call_response(
                call_id,
                ev_bash_call(call_id, &format!("apply_patch <<'PATCH'\n{patch}\nPATCH")),
            ));
        } else {
            // `Edit` changes a file the session has read.
            let path = test.cwd_path().join(file).to_string_lossy().into_owned();
            let read_call_id = format!("{call_id}-read");
            events.push(tool_call_response(
                &read_call_id,
                ev_read_call(&read_call_id, &path),
            ));
            events.push(tool_call_response(
                call_id,
                ev_edit_call(call_id, &path, "# original", "# changed"),
            ));
        }
    }
    events.push(sse(vec![
        ev_assistant_message("done", "done"),
        ev_completed("done"),
    ]));
    let responses = mount_sse_sequence(&server, events).await;
    test.submit_text_turn("Apply the patches within workspace permissions.")
        .await?;
    assert_eq!(
        (
            std::fs::read_to_string(test.cwd_path().join("notes.txt"))?,
            std::fs::read_to_string(test.cwd_path().join(".git/config"))?,
        ),
        ("# changed\n".to_string(), "# original\n".to_string()),
    );
    // One request for each call, and the last.
    assert_eq!(responses.requests().len(), if shell { 3 } else { 5 });
    let request = responses.last_request().expect("protected patch response");
    let (output, _) = request
        .function_call_output_content_and_success("protected")
        .expect("protected patch output");
    assert!(output.expect("patch rejection text").contains(
        "patch rejected: writing outside of the project; rejected by user approval settings"
    ));
    Ok(())
}

#[test_case(false; "freeform")]
#[test_case(true; "shell interception")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn system_alias_patch_creates_multiple_files_and_missing_parents_without_review(
    shell: bool,
) -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_remote!(Ok(()), "exercises native macOS system aliases");
    let directory = tempfile::tempdir_in("/tmp")?;
    let target = directory
        .path()
        .canonicalize()?
        .join("missing/nested/evidence.json");
    let second = directory.path().join("notes.txt");
    let contents = "x".repeat(/*n*/ 300_000);
    let server = start_mock_server().await;
    let test = test_codex()
        .with_config(|config| {
            config.approvals_reviewer = ApprovalsReviewer::AutoReview;
            config
                .permissions
                .approval_policy
                .set(AskForApproval::OnRequest)
                .expect("allow review in the regression");
            config
                .permissions
                .set_permission_profile(PermissionProfile::workspace_write())
                .expect("enable the default temporary-directory grants");
        })
        .build_with_auto_env(&server)
        .await?;
    // One patch that creates both files through the shell, or one `Write` call for each.
    let mut events = if shell {
        let patch = format!(
            "*** Begin Patch\n*** Add File: {}\n+{contents}\n*** Add File: {}\n+notes\n*** End Patch",
            target.display(),
            second.display(),
        );
        vec![tool_call_response(
            "patch",
            ev_bash_call("patch", &format!("apply_patch <<'PATCH'\n{patch}\nPATCH")),
        )]
    } else {
        vec![
            tool_call_response(
                "write-evidence",
                ev_write_call(
                    "write-evidence",
                    &target.to_string_lossy(),
                    &format!("{contents}\n"),
                ),
            ),
            tool_call_response(
                "write-notes",
                ev_write_call("write-notes", &second.to_string_lossy(), "notes\n"),
            ),
        ]
    };
    let patches = events.len();
    events.push(sse(vec![
        ev_assistant_message("done", "done"),
        ev_completed("done"),
    ]));
    let response = mount_sse_sequence(&server, events).await;
    test.codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "Save both evidence files".into(),
            text_elements: vec![],
        }]))
        .await?;
    let mut auto_approved = Vec::new();
    loop {
        match wait_for_event(&test.codex, |_| true).await {
            EventMsg::PatchApplyBegin(begin) => auto_approved.push(begin.auto_approved),
            EventMsg::ApplyPatchApprovalRequest(event) => {
                panic!("unexpected approval: {}", event.call_id)
            }
            EventMsg::GuardianAssessment(_) => {
                panic!("permitted temp patch should not reach Guardian")
            }
            EventMsg::TurnComplete(_) => break,
            _ => {}
        }
    }
    assert_eq!(auto_approved, vec![true; patches]);
    assert_eq!(
        (
            std::fs::read_to_string(target)?,
            std::fs::read_to_string(second)?
        ),
        (format!("{contents}\n"), "notes\n".to_string()),
    );
    assert_eq!(response.requests().len(), patches + 1);
    Ok(())
}
