// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call;
use pretty_assertions::assert_eq;

/// The reviewer inspects with `Bash`, which stands for `exec_command`.
#[tokio::test(flavor = "multi_thread")]
async fn guardian_reviewer_skips_executor_capability_discovery() -> Result<()> {
    const INSPECTION_CALL_ID: &str = "guardian-inspection";
    const DENIAL_RATIONALE: &str = "The user denied network access.";

    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    let executor = Executor::start(/*supports_v2*/ true, DiscoveryFailure::None).await?;
    let environment = TestEnv::local_with_exec_server_url(Some(executor.url.clone())).await?;
    let model = responses::start_mock_server().await;
    let test = test_codex()
        .with_model_info_override("guardian-executor-discovery", |info| {
            info.guardian = None;
            info.auto_review_model_override = Some(info.slug.clone());
        })
        .with_config(|config| {
            claude_tools_on(config);
            #[cfg(windows)]
            config.set_windows_sandbox_enabled(/*value*/ true);
            config.project_doc_max_bytes = 0;
            config.permissions.approval_policy = Constrained::allow_any(AskForApproval::OnRequest);
            config.approvals_reviewer = ApprovalsReviewer::User;
            config
                .permissions
                .set_permission_profile(PermissionProfile::read_only())
                .expect("set read-only permissions");
            config
                .features
                .enable(Feature::ExecutorCapabilityDiscoveryV2)
                .expect("enable executor discovery");
            config
                .features
                .enable(Feature::RequestPermissionsTool)
                .expect("enable permission requests");
            config
                .features
                .disable(Feature::DeferredExecutor)
                .expect("resolve the executor during startup");
        })
        .build_with_environment(&model, environment)
        .await?;
    let parent_discoveries = executor.discovery_count().await;
    assert!(
        parent_discoveries > 0,
        "the parent discovers executor capabilities"
    );

    let responses = responses::mount_sse_sequence(
        &model,
        vec![
            responses::sse(vec![
                responses::ev_function_call(
                    "permission",
                    "request_permissions",
                    &json!({
                        "permissions": {"network": {"enabled": true}},
                        "reason": "Request network access for the review fixture.",
                    })
                    .to_string(),
                ),
                responses::ev_completed("parent"),
            ]),
            responses::sse(vec![
                ev_bash_call(INSPECTION_CALL_ID, "true"),
                responses::ev_completed("inspect"),
            ]),
            responses::sse(vec![
                responses::ev_assistant_message(
                    "deny",
                    &json!({
                        "outcome": "deny",
                        "rationale": DENIAL_RATIONALE,
                    })
                    .to_string(),
                ),
                responses::ev_completed("review"),
            ]),
            responses::sse(vec![responses::ev_completed("done")]),
        ],
    )
    .await;
    // The parent starts with user approvals so the first Guardian review starts a fresh reviewer.
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "Deny network access.".to_string(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                approvals_reviewer: Some(ApprovalsReviewer::AutoReview),
                ..Default::default()
            }),
        )
        .await?;
    let rationale = core_test_support::wait_for_event_match(&test.codex, |event| match event {
        EventMsg::GuardianAssessment(assessment)
            if assessment.status == GuardianAssessmentStatus::Denied =>
        {
            Some(assessment.rationale.clone())
        }
        _ => None,
    })
    .await;
    assert_eq!(rationale.as_deref(), Some(DENIAL_RATIONALE));
    core_test_support::wait_for_successful_turn(&test.codex).await;
    test.codex.shutdown_and_wait().await?;
    assert_eq!(
        executor.discovery_count().await,
        parent_discoveries,
        "only the parent sends a discovery request"
    );
    let requests = executor.requests.lock().await;
    let process_starts: Vec<_> = requests
        .iter()
        .filter(|request| request["method"] == "process/start")
        .collect();
    let [start] = process_starts.as_slice() else {
        anyhow::bail!("expected one process/start from the reviewer");
    };
    assert_eq!(
        start["params"]["metadata"]["toolCallId"],
        json!(INSPECTION_CALL_ID)
    );
    let sandbox: codex_exec_server::FileSystemSandboxContext =
        serde::Deserialize::deserialize(&start["params"]["sandbox"])?;
    assert_eq!(sandbox.permissions, PermissionProfile::read_only());
    assert!(
        responses.requests().iter().any(|request| request
            .function_call_output_text(INSPECTION_CALL_ID)
            // `Bash` reports a command that succeeded and wrote nothing in these words.
            .is_some_and(|output| output.contains("Bash completed with no output"))),
        "the reviewer receives the command result before returning its verdict"
    );
    Ok(())
}
