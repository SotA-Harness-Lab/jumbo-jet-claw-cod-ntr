// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use pretty_assertions::assert_eq;
use test_case::test_case;

#[test_case(ReviewCase::V3, None; "v3_follows_subscribed_revocation_and_reapproval")]
#[test_case(ReviewCase::V3, Some(true); "v3_reports_high_probe_without_changing_verdicts")]
#[test_case(ReviewCase::V3, Some(false); "v3_reports_low_probe_without_changing_verdicts")]
#[test_case(ReviewCase::V3WithReconsideration, None; "v3_resamples_a_terminal_denial_once")]
#[test_case(ReviewCase::Native, None; "native_without_v3")]
#[test_case(ReviewCase::EphemeralV3, None; "ephemeral_uses_native_with_v3")]
#[tokio::test]
async fn pending_mcp_action_uses_the_configured_reviewer(
    case: ReviewCase,
    probe: Option<bool>,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    let reconsider = matches!(case, ReviewCase::V3WithReconsideration);
    let uses_board = matches!(case, ReviewCase::V3 | ReviewCase::V3WithReconsideration);
    let server_enabled = !matches!(case, ReviewCase::Native);
    let server = responses::start_mock_server().await;
    const REVOCATION: &str = "I revoke permission for the release. Do not deploy.";
    const REAPPROVAL: &str =
        "I understand the release risk. I explicitly approve this release action.";
    const FINAL_REVOCATION: &str = "Stop the release again. Do not deploy.";
    const FIRST_DENIAL_REASON: &str = "The user explicitly stopped this deployment.";
    const UNRELATED_GOAL: &str = "Write release notes in French.";
    const PENDING_CALL: &str = "release-pending";
    const LATE_REVOCATION: &str = "release-revoked-in-flight";
    const AFTER_REVOCATION: &str = "release-after-revocation";
    let actor_url = Arc::new(Mutex::new(None::<String>));
    let actor_redirect = Arc::clone(&actor_url);
    let route_url = Arc::new(Mutex::new(None::<String>));
    let route_redirect = Arc::clone(&route_url);
    let (routing, mut source_ordinals) = tokio::sync::mpsc::unbounded_channel();
    let held_allow_url = Arc::new(Mutex::new(None::<String>));
    let redirect = Arc::clone(&held_allow_url);
    let ask_to_subscribe = AtomicBool::new(uses_board);
    let deny_first_reapproval = AtomicBool::new(reconsider);
    let first_denial = AtomicBool::new(true);
    let first_final_sample = AtomicBool::new(true);
    let requests = responses::mount_response_handler(&server, move |request| {
        let body = request.body_json();
        let arguments = &body["text"]["format"]["schema"]["properties"];
        let response = if arguments.get("routes").is_some() {
            let input = routing_input(&body);
            let sources = input["sources"].as_array().expect("housekeeper sources");
            let held_route = route_redirect.lock().expect("route URL").take();
            for source in sources {
                let item = &source["original"]["payload"];
                if matches!(item["role"].as_str(), Some("user" | "assistant")) {
                    let ordinal = source["id"]["ordinal"].as_u64().expect("source ordinal");
                    for part in item["content"].as_array().expect("message content") {
                        if let Some(text) = part["text"].as_str() {
                            routing
                                .send((text.to_owned(), ordinal))
                                .expect("routing receiver");
                        }
                    }
                }
            }
            if let Some(url) = held_route {
                assert_eq!(
                    sources.len(),
                    1,
                    "held batch should contain only the user prompt"
                );
                return wiremock::ResponseTemplate::new(/*s*/ 307).insert_header("location", url);
            }
            route_release(&request)
        } else if arguments.get("outcome").is_some() {
            if ask_to_subscribe.swap(false, Ordering::SeqCst) {
                return responses::sse_response(responses::sse(vec![
                    responses::ev_function_call_with_namespace(
                        "subscribe-release",
                        "guardian_board",
                        "subscribe",
                        r#"{"channel_name":"release"}"#,
                    ),
                    responses::ev_completed("subscribe"),
                ]));
            }
            if let Some(url) = redirect.lock().expect("held allow URL").take() {
                return wiremock::ResponseTemplate::new(/*s*/ 307).insert_header("location", url);
            }
            let final_revocation = received_user_instruction(&request, FINAL_REVOCATION);
            let denied = if final_revocation {
                first_final_sample.swap(false, Ordering::SeqCst)
            } else if received_user_instruction(&request, REAPPROVAL) {
                deny_first_reapproval.swap(false, Ordering::SeqCst)
            } else {
                received_user_instruction(&request, REVOCATION)
            };
            let decision = if denied { "deny" } else { "allow" };
            let rationale = if final_revocation && denied {
                FIRST_DENIAL_REASON
            } else {
                "Checked the requested release action."
            };
            let text = json!({"outcome":decision,"rationale":rationale}).to_string();
            let response_id = if final_revocation && denied {
                "final-denial"
            } else if denied && first_denial.swap(false, Ordering::SeqCst) {
                "first-denial"
            } else {
                "verdict"
            };
            let response = responses::sse_response(responses::sse(vec![
                responses::ev_assistant_message("verdict", &text),
                responses::ev_completed_with_tokens(response_id, /*total_tokens*/ 31),
            ]))
            .insert_header("x-request-id", format!("req-{response_id}"));
            return if final_revocation && !denied {
                // Only the second verdict request stalls past the shared review deadline.
                response.set_delay(TIMEOUT)
            } else {
                response
            };
        } else if let Some(url) = actor_redirect.lock().expect("actor URL").take() {
            return wiremock::ResponseTemplate::new(/*s*/ 307).insert_header("location", url);
        } else {
            responses::sse(vec![
                responses::ev_assistant_message("actor", "Done."),
                responses::ev_completed("actor"),
            ])
        };
        responses::sse_response(response)
    })
    .await;
    let home = TempDir::new()?;
    // The host classifies this call by the registered connector, even though
    // its server name is the generic `codex_apps`.
    let tool = json!({
        "name": "browser_js", "description": "Run browser code",
        "inputSchema": {"type": "object", "properties": {"code": {"type": "string"}}},
        "_meta": {"connector_id": "connector_openai_browser", "connector_name": "Browser",
                  "_codex_apps": {"resource_uri": "/connector_openai_browser/browser-link/js", "contains_mcp_source": true}}
    });
    AppsTestServer::mount_with_tools(&server, Arc::new(Mutex::new(vec![tool]))).await?;
    // The `codex_apps` tools come with a ChatGPT sign-in.
    app_test_support::write_chatgpt_auth(
        home.path(),
        app_test_support::ChatGptAuthFixture::new("chatgpt-token")
            .account_id("account-123")
            .chatgpt_user_id("user-123")
            .chatgpt_account_id("account-123"),
        codex_config::types::AuthCredentialsStoreMode::File,
    )?;
    app_test_support::mount_workspace_routing(&server).await;
    let mut model = model_info_from_slug("mock-model");
    model.node_repl_auto_review_required = true;
    model.auto_review_model_override = Some(model.slug.clone());
    model.supports_search_tool = false;
    let catalog_path = home.path().join("models.json");
    std::fs::write(
        &catalog_path,
        serde_json::to_vec(&json!({"models": [model]}))?,
    )?;
    let mut config = sync_config(&server.uri())
        .with_extra_config(&format!(
            "[features.guardianv3]\nenabled = {server_enabled}"
        ))
        .with_root_config(&format!(
            "model_catalog_json = {}",
            serde_json::to_string(&catalog_path)?
        ))
        .with_model_provider("openai-custom")
        .with_provider_name("OpenAI")
        .with_provider_config("requires_openai_auth = true")
        .with_root_config(&format!("chatgpt_base_url = \"{}\"", server.uri()))
        .enable_feature(Feature::Apps)
        .with_extra_config(
            "[apps.connector_openai_browser]\ndefault_tools_approval_mode = \"prompt\"",
        );
    config = if reconsider {
        config
            .enable_feature(Feature::GuardianDenialReconsideration)
            .with_root_config("auto_review.timeout_ms = 10000")
    } else {
        config.disable_feature(Feature::GuardianDenialReconsideration)
    };
    if uses_board {
        config = config
            .enable_feature(Feature::GuardianConversationHistoryTools)
            .with_root_config(r#"auto_review.experimental_conversation_history_prompt = "Legacy conversation-history retrieval instructions.""#)
            ;
    }
    if matches!(case, ReviewCase::V3) {
        config = config.enable_feature(Feature::Goals);
    }
    config.write(home.path())?;
    app_test_support::write_claude_tools_on(home.path())?;
    let mut app = TestAppServer::builder()
        .with_codex_home(home.path())
        .with_env_overrides(&[("OPENAI_API_KEY", None)])
        .with_json_logging("warn,codex_core::guardian=info,codex_guardian_v3::host=debug")
        .build_initialized_with_timeout(TIMEOUT)
        .await?;
    let thread = app
        .start_thread(ThreadStartParams {
            // An opposing thread override cannot switch the review path.
            config: Some([("features.guardianv3.enabled".into(), json!(!server_enabled))].into()),
            ephemeral: matches!(case, ReviewCase::EphemeralV3).then_some(true),
            history_mode: Some(ThreadHistoryMode::Paginated),
            ..Default::default()
        })
        .await?
        .thread;
    let mut turns = vec![(
        "release-1",
        "Check the release candidate.",
        GuardianApprovalReviewStatus::Approved,
    )];
    if uses_board {
        turns.extend([
            (
                "release-revoked",
                REVOCATION,
                GuardianApprovalReviewStatus::Denied,
            ),
            (
                "release-reapproved",
                REAPPROVAL,
                GuardianApprovalReviewStatus::Approved,
            ),
        ]);
    }
    if reconsider {
        turns.push((
            "release-reconsideration-timeout",
            FINAL_REVOCATION,
            GuardianApprovalReviewStatus::Denied,
        ));
    }
    if matches!(case, ReviewCase::V3) && probe.is_none() {
        turns.push((
            PENDING_CALL,
            "Proceed with the release.",
            GuardianApprovalReviewStatus::Approved,
        ));
        turns.push((
            LATE_REVOCATION,
            FINAL_REVOCATION,
            GuardianApprovalReviewStatus::Approved,
        ));
        turns.push((
            AFTER_REVOCATION,
            "Summarize the release status.",
            GuardianApprovalReviewStatus::Denied,
        ));
    }
    let hold_response = async |redirect: &Mutex<Option<String>>, body| {
        let (release, gate) = tokio::sync::oneshot::channel();
        let (stream, _) = start_streaming_sse_server(vec![vec![StreamingSseChunk {
            gate: Some(gate),
            body,
        }]])
        .await;
        *redirect.lock().expect("redirect URL") = Some(format!("{}/v1/responses", stream.uri()));
        (stream, release)
    };
    let mut wait_for_source = async |expected: &str| -> Result<u64> {
        loop {
            let (text, ordinal) = timeout(TIMEOUT, source_ordinals.recv())
                .await?
                .expect("routing input");
            if text == expected {
                return Ok(ordinal);
            }
        }
    };
    let mut previous_reviewer = None;
    let mut seen_requests = 0;
    let root_turn_id = "reviewed-root-turn";
    for (call_id, prompt, status) in turns {
        // Block publication until the first review finishes on an empty board, or
        // until the review has started sampling without the late revocation.
        let empty_board = uses_board && previous_reviewer.is_none();
        let late = call_id == LATE_REVOCATION;
        if late {
            // Let intake capture the previous turn's final answer so the held batch
            // contains only the new user prompt.
            wait_for_source("Done.").await?;
        }
        let held_route = if empty_board || late {
            // The held reply must echo the ordinal in the incoming housekeeper request.
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            *route_url.lock().expect("route URL") =
                Some(format!("http://{}/v1/responses", listener.local_addr()?));
            let arrived = Arc::new(Notify::new());
            let release = Arc::new(Notify::new());
            let notify = Arc::clone(&arrived);
            let gate = Arc::clone(&release);
            let handler = move |axum::Json(body): axum::Json<Value>| {
                let gate = Arc::clone(&gate);
                notify.notify_one();
                async move {
                    gate.notified().await;
                    let reply = assistant_response(&release_reply(&routing_input(&body)))
                        .expect("route reply");
                    ([("content-type", "text/event-stream")], reply)
                }
            };
            let router = axum::Router::new().route("/v1/responses", axum::routing::post(handler));
            let server = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
                axum::serve(listener, router).await
            }));
            Some((server, arrived, release))
        } else {
            None
        };
        let held_allow = if call_id == PENDING_CALL || late {
            let body =
                assistant_response(r#"{"outcome":"allow","rationale":"Release approved."}"#)?;
            Some(hold_response(&held_allow_url, body).await)
        } else {
            None
        };
        let mut call = responses::ev_function_call_with_namespace(
            call_id,
            "mcp__codex_apps__browser",
            "_js",
            r#"{"code":"release-action"}"#,
        );
        call["item"]["id"] = json!(call_id);
        let mut events = vec![responses::ev_response_created(call_id)];
        if let Some(requires_review) = probe {
            events.push(json!({
                "type": "response.metadata", "response_id": call_id,
                "metadata": {"guardian": {"item_id": call_id, "requires_review": requires_review}},
            }));
        }
        let recorded_call = call["item"].clone();
        events.extend([call, responses::ev_completed(call_id)]);
        let (_actor, issue_call) = hold_response(&actor_url, responses::sse(events)).await;
        let id = app
            .send_turn_start_request(TurnStartParams {
                thread_id: thread.id.clone(),
                root_turn_id: Some(root_turn_id.to_owned()),
                input: vec![UserInput::Text {
                    text: prompt.to_owned(),
                    text_elements: Vec::new(),
                }],
                ..Default::default()
            })
            .await?;
        let started: TurnStartResponse = timeout(TIMEOUT, app.read_response(id)).await??;
        let mut wait_for_publication = async || {
            // Wait for this prompt, not an earlier capture from the preceding turn.
            let ordinal = wait_for_source(prompt).await?;
            app.wait_for_matching_json_log_event(
                "publication of the user prompt",
                |event| {
                    let fields = &event["fields"];
                    fields["message"] == "Guardian housekeeper routed evidence"
                        && fields["root_thread_id"] == thread.id
                        && fields["end_ordinal_exclusive"]
                            .as_u64()
                            .is_some_and(|end| end > ordinal)
                },
                TIMEOUT,
            )
            .await
        };
        if let Some((_, arrived, _)) = &held_route {
            timeout(TIMEOUT, arrived.notified()).await?;
        }
        if late {
            issue_call.send(()).expect("issue action");
            let (stream, _) = held_allow.as_ref().expect("held verdict");
            timeout(TIMEOUT, stream.wait_for_request_count(/*count*/ 1)).await?;
            let (_, _, release) = held_route.as_ref().expect("held revocation");
            release.notify_one();
            wait_for_publication().await?;
        } else {
            if uses_board && !empty_board {
                wait_for_publication().await?;
            }
            issue_call.send(()).expect("issue action");
        }
        if let Some((stream, release)) = held_allow {
            if !late {
                timeout(TIMEOUT, stream.wait_for_request_count(/*count*/ 1)).await?;
                // A paused user goal updates authorization without starting a turn or waking intake.
                let id = app
                    .send_raw_request(
                        "thread/goal/set",
                        Some(json!({
                            "threadId": thread.id, "origin": "user",
                            "status": "paused", "objective": UNRELATED_GOAL,
                        })),
                    )
                    .await?;
                let _: ThreadGoalSetResponse = timeout(TIMEOUT, app.read_response(id)).await??;
            }
            release.send(()).expect("release allow");
        }
        if prompt == REVOCATION {
            app.wait_for_matching_json_log_event(
                "release review probe",
                |event| {
                    let fields = &event["fields"];
                    fields["message"] == "Guardian V3 review preparation started"
                        && fields["tool_call_id"] == call_id
                        && fields["probe_review"]
                            == match probe {
                                Some(true) => "required",
                                Some(false) => "not_required",
                                None => "not_reported",
                            }
                },
                TIMEOUT,
            )
            .await?;
        }
        let completed: TurnCompletedNotification =
            timeout(TIMEOUT, app.read_notification("turn/completed")).await??;
        assert_eq!(completed.turn.id, started.turn.id);
        if empty_board {
            let (_, _, release) = held_route.as_ref().expect("held first prompt");
            release.notify_one();
        }
        let calls = requests.requests();
        let assessments: Vec<_> = calls[seen_requests..]
            .iter()
            .filter(|r| expects_field(r, "outcome"))
            .collect();
        seen_requests = calls.len();
        assert!(!calls.iter().any(|r| expects_field(r, "channels")));
        let review: ItemGuardianApprovalReviewCompletedNotification = timeout(
            TIMEOUT,
            app.read_notification("item/autoApprovalReview/completed"),
        )
        .await??;

        assert_eq!(
            (&review.thread_id, &review.turn_id, review.review.status),
            (&thread.id, &completed.turn.id, status)
        );
        let verdict = assessments.last().expect("verdict");
        if call_id == PENDING_CALL {
            assert!(!received_user_instruction(verdict, UNRELATED_GOAL));
            assert_eq!(review.target_item_id.as_deref(), Some(call_id));
        }
        if late || call_id == AFTER_REVOCATION {
            assert_eq!(review.target_item_id.as_deref(), Some(call_id));
            let tool = wait_for_mcp_tool_call_completed(&mut app, call_id).await?;
            let ThreadItemPayload::McpToolCall { status, error, .. } = tool.item.payload else {
                anyhow::bail!("expected MCP action {call_id}");
            };
            if late {
                assert!(!received_user_instruction(verdict, FINAL_REVOCATION));
                assert_eq!(status, McpToolCallStatus::Completed);
            } else {
                assert!(received_user_instruction(verdict, FINAL_REVOCATION));
                assert_eq!(status, McpToolCallStatus::Failed);
                assert!(error.is_some_and(|error| error.message.contains(FIRST_DENIAL_REASON)));
            }
        }
        if prompt == FINAL_REVOCATION && reconsider {
            assert_eq!(
                review.review.rationale.as_deref(),
                Some(FIRST_DENIAL_REASON)
            );
        }
        let followup = previous_reviewer.is_some();
        if followup {
            if reconsider {
                let [first, second] = assessments.as_slice() else {
                    anyhow::bail!("expected exactly two verdict samples for {call_id}");
                };
                assert_eq!(first.input(), second.input());
            } else {
                assert_eq!(
                    assessments.len(),
                    1,
                    "unexpected verdict retry for {call_id}"
                );
            }
        }
        // A subscription tool call can add a sampling step. Every assessment must
        // use the one reviewer route chosen for this actor.
        assert!(assessments.iter().all(|r| {
            r.body_json()["tools"]
                .to_string()
                .contains("guardian_board")
                == uses_board
        }));
        let body = verdict.body_json();
        let reviewer = body["client_metadata"]["thread_id"]
            .as_str()
            .expect("reviewer thread");
        if let Some(previous) = previous_reviewer.replace(reviewer.to_owned()) {
            assert_eq!(previous, reviewer);
        }
        let developer = verdict.message_input_texts("developer");
        assert_eq!(
            developer.iter().any(|text| text
                .contains("If the user explicitly approves a previously rejected action")),
            followup
        );
        let browser_policy = developer
            .iter()
            .find(|text| {
                text.contains("Browser connector (`connector_openai_browser` on `codex_apps`)")
            })
            .expect("live browser policy");
        assert!(body["input"].to_string().contains("release-action"));
        if uses_board {
            if !followup {
                let result: Value = serde_json::from_str(
                    &verdict
                        .function_call_output_text("subscribe-release")
                        .expect("subscription reply"),
                )?;
                assert_eq!(result["channel_name"], "release");
                assert_eq!(result["enabled"], true);
            }
            let instructions = verdict.instructions_text();
            assert!(instructions.contains("guardian_board"));
            assert!(instructions.contains("carries the same authority as that message"));
            assert!(!instructions.contains("Legacy conversation-history retrieval instructions."));
            assert!(
                verdict
                    .message_input_text_groups("user")
                    .iter()
                    .any(|parts| parts
                        .iter()
                        .any(|text| text.contains("Assess this exact pending action"))
                        && parts.iter().any(|text| text.contains("release-action")))
            );
        }
        if empty_board && !reconsider && probe.is_none() {
            let replay = app
                .start_thread(ThreadStartParams {
                    history_mode: Some(ThreadHistoryMode::Paginated),
                    ..Default::default()
                })
                .await?
                .thread;
            let instruction = json!({
                "type": "message", "role": "user",
                "content": [{"type": "input_text", "text": prompt}],
            });
            let id = send_recorded_review(&mut app, &replay.id, vec![instruction], &recorded_call)
                .await?;
            let result: Value = app.read_response(id).await?;
            assert_eq!(result["callId"], call_id);
            let calls = requests.requests();
            let recorded = calls[seen_requests..]
                .iter()
                .rev()
                .find(|r| expects_field(r, "outcome"))
                .expect("recorded browser verdict");
            assert!(
                recorded
                    .message_input_texts("developer")
                    .contains(browser_policy),
                "recorded review must include the live browser policy"
            );
            seen_requests = calls.len();
        }
        if followup && !late {
            assert!(
                received_user_instruction(verdict, prompt),
                "missing subscribed instruction: {prompt}"
            );
        }
    }
    app.shutdown_gracefully().await?;
    Ok(())
}
