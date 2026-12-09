// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use pretty_assertions::assert_eq;
use test_case::test_case;

/// An awaited permission approval applies to the next `Bash` command in the same code-mode
/// cell. Strict review must also apply immediately, even to a command needing no additional
/// access.
#[test_case(PermissionGrantScope::Turn, false; "turn")]
#[test_case(PermissionGrantScope::Session, false; "session")]
#[test_case(PermissionGrantScope::Turn, true; "strict_review")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_mode_uses_permissions_approved_in_the_same_cell(
    scope: PermissionGrantScope,
    strict_auto_review: bool,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_wine_exec!(
        Ok(()),
        "Wine does not emulate Windows restricted-token and ACL sandbox semantics"
    );
    let codex_home = tempfile::TempDir::new()?;
    let server = responses::start_mock_server().await;
    MockResponsesConfig::new(&server.uri())
        .with_model("gpt-5.4")
        .with_approval_policy("on-request")
        .with_sandbox_mode("read-only")
        .with_root_config(r#"approvals_reviewer = "user""#)
        .enable_feature(Feature::RequestPermissionsTool)
        .enable_feature(Feature::CodeModeOnly)
        .enable_feature(Feature::GuardianApproval)
        .write(codex_home.path())?;
    app_test_support::write_claude_tools_on(codex_home.path())?;
    write_models_cache_with_models(codex_home.path(), vec![model_info_from_slug("gpt-5.4")])
        .await?;
    let mut app = TestAppServer::builder()
        .with_codex_home(codex_home.path())
        .build_initialized()
        .await?;
    let cwd = app.auto_env()?.selection().cwd.clone();
    let fs = app.auto_env()?.environment().get_filesystem();
    let ThreadStartResponse { thread, .. } = app.start_thread(ThreadStartParams::default()).await?;

    let command = if strict_auto_review {
        "echo same-cell-review"
    } else {
        "echo same-cell-grant > granted.txt"
    };
    let mut events = vec![responses::sse(vec![
        responses::ev_response_created("same-cell"),
        responses::ev_custom_tool_call(
            "same-cell",
            "exec",
            &format!(
                r#"// @exec: {{"yield_time_ms": 60000}}
await tools.permissions__request_permissions({{permissions: {{file_system: {{write: ["."]}}}}}});
text(await tools.Bash({{command: "{command}"}}));"#,
            ),
        ),
        responses::ev_completed("same-cell"),
    ])];
    if strict_auto_review {
        events.push(responses::sse(vec![
            responses::ev_response_created("guardian-review"),
            responses::ev_assistant_message(
                "guardian-review",
                r#"{"outcome":"deny","rationale":"same-cell command requires review"}"#,
            ),
            responses::ev_completed("guardian-review"),
        ]));
    }
    events.push(create_final_assistant_message_sse_response("done")?);
    let mock = responses::mount_sse_sequence(&server, events).await;
    let TurnStartResponse { turn } = app
        .request(|request_id| ClientRequest::TurnStart {
            request_id,
            params: TurnStartParams {
                thread_id: thread.id.clone(),
                input: vec![V2UserInput::Text {
                    text: "request permission, then run the command in the same cell".to_string(),
                    text_elements: Vec::new(),
                }],
                ..Default::default()
            },
        })
        .await?;
    let request = timeout(
        DEFAULT_READ_TIMEOUT,
        app.read_stream_until_request_message(),
    )
    .await??;
    let ServerRequest::PermissionsRequestApproval { request_id, params } = request else {
        anyhow::bail!("expected permission approval, got {request:?}");
    };
    assert_eq!((&params.thread_id, &params.turn_id), (&thread.id, &turn.id));
    app.send_response(
        request_id,
        json!({
            "permissions": params.permissions,
            "scope": scope,
            "strictAutoReview": strict_auto_review,
        }),
    )
    .await?;
    let mut command_approved = false;
    loop {
        match timeout(DEFAULT_READ_TIMEOUT, app.read_next_message()).await?? {
            JSONRPCMessage::Request(request)
                // WINDOWS-REMNANT
                if cfg!(windows) && !strict_auto_review && !command_approved =>
            {
                // Without a Windows sandbox backend, command approval is still required.
                // Check the grant before approving so stale same-cell permissions still fail.
                let ServerRequest::CommandExecutionRequestApproval {
                    request_id,
                    params: command_params,
                } = ServerRequest::try_from(request)?
                else {
                    anyhow::bail!("expected Windows command approval");
                };
                assert_eq!(
                    (
                        command_params.thread_id,
                        command_params.turn_id,
                        command_params.environment_id,
                        command_params.cwd,
                        command_params.additional_permissions,
                    ),
                    (
                        thread.id.clone(),
                        turn.id.clone(),
                        params.environment_id.clone(),
                        Some(params.cwd.clone()),
                        Some(AdditionalPermissionProfile {
                            network: params.permissions.network.clone(),
                            file_system: params.permissions.file_system.clone(),
                        }),
                    ),
                );
                app.send_response(
                    request_id,
                    serde_json::to_value(CommandExecutionRequestApprovalResponse {
                        decision: CommandExecutionApprovalDecision::Accept,
                    })?,
                )
                .await?;
                command_approved = true;
            }
            JSONRPCMessage::Request(request) => {
                anyhow::bail!(
                    "the approved command must not ask for another approval: {request:?}"
                );
            }
            JSONRPCMessage::Notification(notification)
                if notification.method == "turn/completed" =>
            {
                let completed: TurnCompletedNotification =
                    serde_json::from_value(notification.params.expect("turn/completed params"))?;
                assert_eq!(
                    (
                        completed.thread_id,
                        completed.turn.id,
                        completed.turn.status
                    ),
                    (thread.id, turn.id, TurnStatus::Completed),
                );
                break;
            }
            _ => {}
        }
    }

    let requests = mock.requests();
    let output = requests
        .last()
        .expect("model continuation")
        .custom_tool_call_output("same-cell");
    if strict_auto_review {
        assert_eq!(
            requests
                .iter()
                .filter(|request| {
                    request.body_json()["client_metadata"]["x-openai-subagent"] == "guardian"
                })
                .count(),
            1,
            "strict review must apply to the next command in the same cell; output: {output}",
        );
        assert!(
            output
                .to_string()
                .contains("same-cell command requires review")
        );
    } else {
        let contents = fs
            .read_file(
                &cwd.join("granted.txt")?,
                ReadFileOptions::default(),
                /*sandbox*/ None,
            )
            .await
            .with_context(|| {
                format!("the approved same-cell command must write the file; output: {output}")
            })?;
        assert_eq!(String::from_utf8(contents)?.trim(), "same-cell-grant");
    }
    Ok(())
}
