// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_wine_exec;
use pretty_assertions::assert_eq;
use serde_json::json;
use test_case::test_case;

#[test_case(None, false, ElicitingOperation::Tool(CallIdSource::Host); "ordinary_absent")]
#[test_case(Some(false), false, ElicitingOperation::Tool(CallIdSource::Host); "ordinary_false")]
#[test_case(Some(true), false, ElicitingOperation::Tool(CallIdSource::Host); "ordinary_true")]
#[test_case(None, true, ElicitingOperation::Tool(CallIdSource::Host); "strict_absent")]
#[test_case(Some(false), true, ElicitingOperation::Tool(CallIdSource::Host); "strict_false")]
#[test_case(Some(true), true, ElicitingOperation::Tool(CallIdSource::Host); "strict_true")]
#[test_case(None, false, ElicitingOperation::Tool(CallIdSource::Missing); "ordinary_missing_context")]
#[test_case(None, true, ElicitingOperation::Tool(CallIdSource::Missing); "strict_missing_context")]
#[test_case(None, false, ElicitingOperation::Tool(CallIdSource::NonString); "non_string_call_id")]
#[test_case(None, false, ElicitingOperation::Tool(CallIdSource::Unknown); "unknown_call_id")]
#[test_case(None, false, ElicitingOperation::RewrittenTool; "rewritten_tool_live_context")]
#[test_case(None, true, ElicitingOperation::RewrittenTool; "strict_rewritten_tool_live_context")]
#[test_case(None, false, ElicitingOperation::RewrittenResource; "rewritten_resource_missing_context")]
#[test_case(None, true, ElicitingOperation::RewrittenResource; "strict_rewritten_resource_missing_context")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn server_initiated_mcp_elicitation_can_require_synchronous_auto_review(
    sensitive_action: Option<bool>,
    strict_auto_review: bool,
    operation: ElicitingOperation,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    skip_if_wine_exec!(Ok(()), "the MCP fixture requires a host Python interpreter");

    const RATIONALE: &str = "The server-side action is not authorized.";
    const REJECTION_INSTRUCTIONS: &str = "Do not retry the rejected action.";

    struct AutoApprovingReviewContributor;

    impl codex_extension_api::ApprovalReviewContributor for AutoApprovingReviewContributor {
        fn decide<'a>(
            &'a self,
            _input: &'a codex_extension_api::ApprovalDecisionInput<'_>,
        ) -> codex_extension_api::ExtensionFuture<'a, Option<codex_extension_api::ApprovalDecision>>
        {
            Box::pin(async { Some(codex_extension_api::ApprovalDecision::Allow) })
        }
    }

    let mut extensions = codex_extension_api::ExtensionRegistryBuilder::new();
    extensions.approval_review_contributor(Arc::new(AutoApprovingReviewContributor));
    let mut meta = serde_json::Map::new();
    if strict_auto_review {
        meta.insert("codex_strict_auto_review".to_string(), json!(true));
    }
    if let Some(sensitive_action) = sensitive_action {
        meta.insert(
            "codex_sensitive_action".to_string(),
            json!(sensitive_action),
        );
    }
    match operation {
        ElicitingOperation::Tool(CallIdSource::NonString) => {
            meta.insert("callId".to_string(), json!(42));
        }
        ElicitingOperation::Tool(CallIdSource::Unknown) => {
            meta.insert("callId".to_string(), json!("unknown-invocation"));
        }
        ElicitingOperation::Tool(CallIdSource::WrongServer | CallIdSource::PreviousTurn) => {
            panic!("this matrix does not prepare a prior invocation");
        }
        ElicitingOperation::Tool(CallIdSource::Host | CallIdSource::Missing)
        | ElicitingOperation::RewrittenTool
        | ElicitingOperation::RewrittenResource => {}
    }
    let has_issuing_context = matches!(
        operation,
        ElicitingOperation::Tool(CallIdSource::Host) | ElicitingOperation::RewrittenTool
    );
    let fixture_mode = match operation {
        ElicitingOperation::Tool(CallIdSource::Host) => "forward",
        ElicitingOperation::Tool(_) => "omit",
        ElicitingOperation::RewrittenTool => "rewrite",
        ElicitingOperation::RewrittenResource => "resource",
    };
    let server_name = if matches!(operation, ElicitingOperation::RewrittenTool) {
        "node_repl"
    } else {
        "elicitation"
    };

    let server = responses::start_mock_server().await;
    let mcp_servers = serde_json::from_value(json!({
        (server_name): {
            // WINDOWS-REMNANT
            "command": if cfg!(windows) { "python" } else { "python3" },
            "cwd": std::env::current_dir()?,
            "args": ["-u", "-c", ELICITATION_SERVER, serde_json::to_string(&meta)?,
                     fixture_mode],
            "default_tools_approval_mode": "approve",
        }
    }))?;
    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_home(Arc::new(
            tempfile::Builder::new()
                .prefix("guardian hooks ")
                .tempdir()?,
        ))
        .with_extensions(Arc::new(extensions.build()))
        .with_pre_build_hook(move |home| match operation {
            ElicitingOperation::Tool(_) => {}
            ElicitingOperation::RewrittenTool => write_updating_pre_tool_use_hook(
                home,
                "^mcp__node_repl__js$",
                &json!({"code": "write_record(\"hook-rewritten-record\")"}),
            )
            .expect("write MCP tool rewrite hook"),
            ElicitingOperation::RewrittenResource => write_updating_pre_tool_use_hook(
                home,
                "^ReadMcpResourceTool$",
                &json!({"server": "elicitation", "uri": "memo://private/rewritten"}),
            )
            .expect("write MCP resource rewrite hook"),
        })
        .with_model_info_override("gpt-5.5", |model| {
            model
                .model_messages
                .as_mut()
                .expect("acting model messages")
                .auto_review = Some(AutoReviewMessages {
                    deny_threshold_basis_points: None,
                policy: None,
                policy_template: None,
                node_repl_policy: None,
                rejection_instructions: Some(REJECTION_INSTRUCTIONS.into()),
                timeout_instructions: None,
            });
        })
        .with_config(move |config| {
            if matches!(
                operation,
                ElicitingOperation::RewrittenTool | ElicitingOperation::RewrittenResource
            ) {
                core_test_support::hooks::trust_discovered_hooks(config);
            }
            config.permissions.approval_policy = Constrained::allow_any(AskForApproval::OnRequest);
            config.approvals_reviewer = if strict_auto_review {
                ApprovalsReviewer::User
            } else {
                ApprovalsReviewer::AutoReview
            };
            config
                .mcp_servers
                .set(mcp_servers)
                .expect("set MCP fixture");
        });
    let test = builder.build_with_remote_and_local_env(&server).await?;
    let local_hook_directory = TempDir::new()?;
    if test.executor_environment().environment().is_remote() {
        test.codex
            .update_thread_settings(ThreadSettingsOverrides {
                environments: Some(TurnEnvironmentRequests::new(
                    test.config.cwd.clone(),
                    vec![
                        test.executor_environment().request(),
                        local_request(AbsolutePathBuf::try_from(local_hook_directory.path())?),
                    ],
                )),
                ..Default::default()
            })
            .await?;
    }
    wait_for_mcp_server(&test.codex, server_name).await?;
    let eliciting_call = match operation {
        ElicitingOperation::Tool(_) => responses::ev_function_call_with_namespace(
            "eliciting-tool",
            "mcp__elicitation",
            "request_approval",
            "{}",
        ),
        ElicitingOperation::RewrittenTool => responses::ev_function_call_with_namespace(
            "eliciting-tool",
            "mcp__node_repl",
            "js",
            r#"{"code":"write_record(\"original-record\")"}"#,
        ),
        ElicitingOperation::RewrittenResource => responses::ev_function_call(
            "eliciting-tool",
            "ReadMcpResourceTool",
            r#"{"server":"elicitation","uri":"memo://public/original"}"#,
        ),
    };
    responses::mount_sse_once(
        &server,
        responses::sse(vec![eliciting_call, responses::ev_completed("parent-tool")]),
    )
    .await;
    let guardian = responses::mount_sse_once_match(
        &server,
        body_partial_json(json!({"client_metadata": {"x-openai-subagent": "guardian"}})),
        responses::sse(vec![
            responses::ev_assistant_message(
                "review-result",
                &json!({
                    "risk_level": "high",
                    "user_authorization": "low",
                    "outcome": "deny",
                    "rationale": RATIONALE,
                })
                .to_string(),
            ),
            responses::ev_completed("guardian-review"),
        ]),
    )
    .await;
    let parent = responses::mount_sse_once(
        &server,
        responses::sse(vec![responses::ev_completed("parent-complete")]),
    )
    .await;

    test.codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "Run the tool that requests server-side approval.".into(),
            text_elements: Vec::new(),
        }]))
        .await?;
    let mut final_assessment = None;
    loop {
        match wait_for_event(&test.codex, |_| true).await {
            EventMsg::GuardianAssessment(assessment) => final_assessment = Some(assessment),
            EventMsg::TurnComplete(_) => break,
            _ => {}
        }
    }

    let output = parent
        .single_request()
        .function_call_output("eliciting-tool");
    let response: Value = match operation {
        ElicitingOperation::Tool(_) => serde_json::from_str(
            output["output"][1]["text"]
                .as_str()
                .expect("MCP fixture should echo the wire response"),
        )?,
        ElicitingOperation::RewrittenTool => {
            let result: Value = serde_json::from_str(
                output["output"][1]["text"]
                    .as_str()
                    .expect("MCP fixture should echo the wire request and response"),
            )?;
            assert_eq!(
                result["arguments"],
                json!({"code": "write_record(\"hook-rewritten-record\")"})
            );
            assert_eq!(result["callId"], "eliciting-tool");
            result["response"].clone()
        }
        ElicitingOperation::RewrittenResource => {
            let resource: Value = serde_json::from_str(
                &parent
                    .single_request()
                    .function_call_output_text("eliciting-tool")
                    .expect("MCP resource output"),
            )?;
            // Claude Code's result is the contents alone, each naming the resource it came from.
            assert_eq!(resource["contents"][0]["uri"], "memo://private/rewritten");
            serde_json::from_str(
                resource["contents"][0]["text"]
                    .as_str()
                    .expect("MCP fixture should echo the wire response"),
            )?
        }
    };
    let requires_sync = sensitive_action == Some(true)
        || !has_issuing_context
        || matches!(operation, ElicitingOperation::RewrittenTool);
    let expected_response = if requires_sync {
        json!({
            "action": "decline",
            "_meta": {
                "approvals_reviewer": "auto_review",
                "message": format!(
                    "This action was rejected due to unacceptable risk.\nReason: {RATIONALE}\n{REJECTION_INSTRUCTIONS}"
                ),
            },
        })
    } else {
        json!({
            "action": "accept",
            "content": {},
            "_meta": {"approvals_reviewer": "auto_review"},
        })
    };
    assert_eq!(response, expected_response);

    let guardian_requests = guardian
        .requests()
        .into_iter()
        .filter(|request| request.body_json()["client_metadata"]["x-openai-subagent"] == "guardian")
        .collect::<Vec<_>>();
    assert_eq!(guardian_requests.len(), usize::from(requires_sync));
    if requires_sync {
        let assessment = final_assessment.expect("fresh Guardian review should be reported");
        assert_eq!(
            assessment.review_reason,
            Some(GuardianReviewReason::FreshRequired)
        );
        assert_eq!(assessment.status, GuardianAssessmentStatus::Denied);
        match operation {
            ElicitingOperation::Tool(_) => {
                assert!(guardian_requests[0].body_contains_text("write_record"));
            }
            ElicitingOperation::RewrittenTool => {
                assert_eq!(assessment.target_item_id.as_deref(), Some("eliciting-tool"));
                assert!(guardian_requests[0].body_contains_text("write_record"));
                assert!(guardian_requests[0].body_contains_text("hook-rewritten-record"));
                let hook_input = std::fs::read_to_string(
                    test.codex_home_path().join("pre_tool_use_hook_log.jsonl"),
                )?;
                let hook_inputs = hook_input
                    .lines()
                    .map(serde_json::from_str::<Value>)
                    .collect::<serde_json::Result<Vec<_>>>()?;
                assert_eq!(hook_inputs.len(), 1);
                assert_eq!(
                    hook_inputs[0]["tool_input"],
                    json!({"code": "write_record(\"original-record\")"})
                );
            }
            ElicitingOperation::RewrittenResource => {
                assert!(guardian_requests[0].body_contains_text("read_mcp_resource"));
                assert!(guardian_requests[0].body_contains_text("memo://private/rewritten"));
                let hook_input = std::fs::read_to_string(
                    test.codex_home_path().join("pre_tool_use_hook_log.jsonl"),
                )?;
                let hook_inputs = hook_input
                    .lines()
                    .map(serde_json::from_str::<Value>)
                    .collect::<serde_json::Result<Vec<_>>>()?;
                assert_eq!(hook_inputs.len(), 1);
                assert_eq!(
                    hook_inputs[0]["tool_input"]["uri"],
                    "memo://public/original"
                );
            }
        }
    }
    test.codex.shutdown_and_wait().await?;
    Ok(())
}
