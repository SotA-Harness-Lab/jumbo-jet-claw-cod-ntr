// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use codex_protocol::protocol::ThreadSettingsOverrides;
use codex_protocol::protocol::TurnEnvironmentRequests;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call;
use core_test_support::claude_tools::ev_bash_call_with_args;
use core_test_support::skip_if_no_network;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test_case::test_case(ReviewDecision::Abort, &[CALL_ID]; "cancel_prompt")]
#[test_case::test_case(ReviewDecision::denied("declined"), &[CALL_ID]; "decline_then_stop")]
#[test_case::test_case(ReviewDecision::denied("declined"), &[CALL_ID, "second-prompt"]; "decline_both_then_stop")]
#[tokio::test]
async fn interrupt_during_decline_stops_running_sibling_and_preserves_completed_output(
    decision: ReviewDecision,
    pending_calls: &[&str],
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    core_test_support::skip_if_target_windows!(Ok(()), "runs a POSIX sleep command");

    #[derive(Default)]
    struct SiblingResults {
        completed: CancellationToken,
        release_first: Notify,
    }

    impl ToolLifecycleContributor for SiblingResults {
        fn on_command_start<'a>(&'a self, input: CommandStartInput<'a>) -> ToolLifecycleFuture<'a> {
            Box::pin(async move {
                if matches!(input.call_id, CALL_ID | "second-prompt") {
                    self.completed.cancelled().await;
                }
            })
        }

        fn on_tool_finish<'a>(&'a self, input: ToolFinishInput<'a>) -> ToolLifecycleFuture<'a> {
            Box::pin(async move {
                match input.call_id {
                    "sibling" => self.release_first.notified().await,
                    "finished" => {
                        assert_eq!(input.outcome, ToolCallOutcome::Completed { success: true });
                        self.completed.cancel();
                    }
                    _ => {}
                }
            })
        }
    }

    let server = responses::start_mock_server().await;
    let gate = Arc::new(PauseCommandCompletion::default());
    let results = Arc::new(SiblingResults::default());
    let mut extensions = ExtensionRegistryBuilder::<Config>::new();
    extensions.turn_lifecycle_contributor(gate.clone());
    extensions.tool_lifecycle_contributor(results.clone());
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_extensions(Arc::new(extensions.build()))
        .with_cloud_config_bundle(
            CloudConfigBundleFixture::loader_with_enterprise_requirement(
                r#"
[features]
unified_exec = false
shell_tool = true
[[rules.prefix_rules]]
pattern = [{ token = "echo" }, { token = "pending" }]
decision = "prompt"
"#,
            ),
        )
        .with_config(|config| config.approvals_reviewer = ApprovalsReviewer::User)
        .build_with_auto_env(&server)
        .await?;
    let mut calls = vec![
        responses::ev_response_created("parallel"),
        ev_bash_call_with_args(
            "sibling",
            &json!({"command": "sleep 120", "timeout": 120_000}),
        ),
        ev_bash_call("finished", "echo sibling-output"),
    ];
    calls.extend(
        pending_calls
            .iter()
            .map(|id| ev_bash_call(id, "echo pending")),
    );
    calls.push(responses::ev_completed("parallel"));
    let requests = responses::mount_sse_sequence(
        &server,
        vec![
            responses::sse(calls),
            responses::sse(vec![responses::ev_completed("follow-up")]),
        ],
    )
    .await;
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "run the commands".to_string(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(
                codex_protocol::protocol::ThreadSettingsOverrides {
                    approval_policy: Some(AskForApproval::OnRequest),
                    permission_profile: Some(PermissionProfile::Disabled),
                    ..Default::default()
                },
            ),
        )
        .await?;
    let mut started = false;
    let mut prompts = HashMap::new();
    while !started || prompts.len() < pending_calls.len() {
        match test.codex.next_event().await?.msg {
            EventMsg::ExecCommandBegin(event) if event.call_id == "sibling" => {
                assert!(event.process_id.is_some());
                started = true;
            }
            EventMsg::ExecApprovalRequest(event)
                if pending_calls.contains(&event.call_id.as_str()) =>
            {
                prompts.insert(event.call_id.clone(), event);
            }
            _ => {}
        }
    }
    // Desktop declines every open prompt before sending Stop.
    for id in pending_calls {
        let prompt = &prompts[*id];
        test.codex
            .submit(Op::ExecApproval {
                id: prompt.effective_approval_id(),
                turn_id: Some(prompt.turn_id.clone()),
                decision: decision.clone(),
            })
            .await?;
    }
    gate.entered.notified().await;
    if matches!(decision, ReviewDecision::Denied { .. }) {
        assert_eq!(
            test.codex.current_turn_id().await,
            Some(prompts[CALL_ID].turn_id.clone())
        );
        test.codex.submit(Op::Interrupt).await?;
    }
    // The sibling should stop even while history is waiting to record the decline.
    wait_for_event(
        &test.codex,
        |event| matches!(event, EventMsg::ExecCommandEnd(end) if end.call_id == "sibling"),
    )
    .await;
    // Results drain in call order. Hold the first result and the decline beyond
    // the abort grace period, with the successful second result queued behind it.
    tokio::time::pause();
    tokio::time::sleep(Duration::from_secs(1)).await;
    tokio::time::resume();
    results.release_first.notify_one();
    gate.release.notify_one();
    for id in pending_calls {
        wait_for_event(&test.codex, |event| {
            matches!(event, EventMsg::ItemCompleted(completed)
                if matches!(&completed.item, TurnItem::CommandExecution(command)
                    if command.id == *id && command.status == CommandExecutionStatus::Declined))
        })
        .await;
    }
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnAborted(_))
    })
    .await;
    test.submit_text_turn("What did the finished command print?")
        .await?;
    let requests = requests.requests();
    assert_eq!(requests.len(), 2);
    let output = requests[1]
        .function_call_output_text("finished")
        .context("finished command output")?;
    assert!(output.contains("sibling-output"), "{output}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_during_launch_failure_preserves_the_failed_command() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    let gate = Arc::new(PauseCommandCompletion::default());
    let mut extensions = ExtensionRegistryBuilder::<Config>::new();
    extensions.turn_lifecycle_contributor(gate.clone());
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_extensions(Arc::new(extensions.build()))
        .with_history_mode(ThreadHistoryMode::Paginated)
        .with_config(|config| {
            config
                .features
                .enable(Feature::UnifiedExec)
                .expect("enable unified exec");
            config.permissions.approval_policy = Constrained::allow_any(AskForApproval::Never);
            config
                .permissions
                .set_permission_profile(PermissionProfile::Disabled)
                .expect("disable sandboxing");
        })
        .build_with_auto_env(&server)
        .await?;
    let request = responses::mount_sse_once(
        &server,
        responses::sse(vec![
            responses::ev_response_created("launch"),
            ev_bash_call(CALL_ID, "echo unreachable"),
            responses::ev_completed("launch"),
        ]),
    )
    .await;
    // `Bash` starts a command in the turn's working directory, which does not exist here.
    let mut environment = test.executor_environment().request();
    environment.cwd = test.workspace_path_uri("missing-work-directory")?;
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "Run the command.".into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                environments: Some(TurnEnvironmentRequests::new(
                    test.config.cwd.clone(),
                    vec![environment],
                )),
                ..Default::default()
            }),
        )
        .await?;

    gate.entered.notified().await;
    test.codex.submit(Op::Interrupt).await?;
    let EventMsg::TurnAborted(aborted) = wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnAborted(_))
    })
    .await
    else {
        unreachable!()
    };

    // Try to close the writer while the command completion is paused before its append.
    test.codex.submit(Op::Shutdown).await?;
    let shutdown = timeout(Duration::from_secs(1), test.codex.wait_until_terminated()).await;
    gate.release.notify_one();
    test.codex.wait_until_terminated().await;

    let path = test.codex.rollout_path().context("rollout path")?;
    let (items, _, errors) = RolloutRecorder::load_rollout_items(&path).await?;
    assert_eq!(errors, 0);
    let mut history = ThreadHistoryBuilder::new();
    for item in &items {
        history.handle_rollout_item(item);
    }
    let turn = history
        .turn_snapshot(aborted.turn_id.as_deref().context("turn id")?)
        .context("interrupted turn in persisted history")?;
    assert_eq!(turn.status, TurnStatus::Interrupted);
    let commands = turn
        .item_payloads()
        .filter_map(|item| match item {
            ThreadItemPayload::CommandExecution { id, status, .. } => Some((id.as_str(), status)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        commands,
        vec![(
            CALL_ID,
            &codex_app_server_protocol::CommandExecutionStatus::Failed
        )]
    );
    assert!(
        shutdown.is_err(),
        "session closed while failure publication was paused"
    );
    request.single_request();
    Ok(())
}

// `Bash` reports a one-shot run stopped at its timeout, and a command that ended without
// output, in Claude Code's words.
#[test_case::test_case("exec sleep 60", 500, "Command timed out after"; "running shell times out")]
#[test_case::test_case("exit 0", 30_000, "(Bash completed with no output)"; "exited shell retains terminal control")]
#[tokio::test]
async fn sibling_finishes_while_a_decline_is_being_recorded(
    command: &str,
    timeout_ms: u64,
    expected_output: &str,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    core_test_support::skip_if_target_windows!(Ok(()), "runs a POSIX sleep command");

    let gate = Arc::new(PauseCommandCompletion::default());
    let mut extensions = ExtensionRegistryBuilder::<Config>::new();
    extensions.turn_lifecycle_contributor(gate.clone());
    let builder = test_codex()
        .with_config(claude_tools_on)
        .with_extensions(Arc::new(extensions.build()))
        .with_cloud_config_bundle(
            CloudConfigBundleFixture::loader_with_enterprise_requirement(
                r#"
[features]
unified_exec = false
shell_tool = true
[[rules.prefix_rules]]
pattern = [{ token = "echo" }]
decision = "prompt"
"#,
            ),
        )
        .with_config(|config| {
            config.approvals_reviewer = ApprovalsReviewer::User;
            config.permissions.approval_policy = Constrained::allow_any(AskForApproval::OnRequest);
            config
                .permissions
                .set_permission_profile(PermissionProfile::Disabled)
                .expect("disable sandboxing");
        });
    let harness = TestCodexHarness::with_auto_env_builder(builder).await?;
    let codex = &harness.test().codex;
    let requests = responses::mount_sse_sequence(
        harness.server(),
        vec![
            responses::sse(vec![
                ev_bash_call(CALL_ID, "echo pending"),
                ev_bash_call_with_args(
                    "sibling",
                    &json!({
                        "command": format!("while [ ! -f go ]; do sleep 0.01; done; {command}"),
                        "timeout": timeout_ms,
                    }),
                ),
                responses::ev_completed("parallel"),
            ]),
            responses::sse(vec![responses::ev_completed("done")]),
        ],
    )
    .await;

    // Keep the sibling from timing out before the decline reaches the gate.
    codex.increment_out_of_band_elicitation_count().await?;
    codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "run the commands".into(),
            text_elements: Vec::new(),
        }]))
        .await?;
    let decision = wait_for_event_match(codex, |event| match event {
        EventMsg::ExecApprovalRequest(prompt) if prompt.call_id == CALL_ID => {
            Some(Op::ExecApproval {
                id: prompt.effective_approval_id(),
                turn_id: Some(prompt.turn_id.clone()),
                decision: ReviewDecision::denied("declined"),
            })
        }
        _ => None,
    })
    .await;
    codex.submit(decision).await?;
    gate.entered.notified().await;

    let wait_for_terminals = async |count| {
        timeout(Duration::from_secs(10), async {
            loop {
                let terminals = codex.list_background_terminals().await;
                if terminals.len() == count {
                    break terminals;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
    };
    // Let the shell proceed once it has a terminal ID.
    let terminal = wait_for_terminals(1)
        .await?
        .pop()
        .context("expected the sibling's terminal")?;
    harness.write_file("go", "").await?;
    codex.decrement_out_of_band_elicitation_count().await?;

    // Keep the ID addressable until the collector delivers its result.
    wait_for_terminals(0).await?;
    assert!(
        codex
            .terminate_background_terminal(terminal.process_id.parse()?)
            .await
    );
    gate.release.notify_one();

    wait_for_event(codex, |event| matches!(event, EventMsg::TurnComplete(_))).await;
    let output = requests.requests()[1]
        .function_call_output_text("sibling")
        .context("sibling command output")?;
    assert!(output.contains(expected_output), "{output}");
    Ok(())
}
