// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_target_windows;
use pretty_assertions::assert_eq;
use serde_json::json;
use test_case::test_case;

#[test_case(AskForApproval::OnRequest, PermissionProfile::read_only(), None, true; "on_request_restricted")]
#[test_case(AskForApproval::Never, PermissionProfile::read_only(), None, true; "never_restricted")]
#[test_case(AskForApproval::Never, PermissionProfile::Disabled, None, false; "full_access")]
#[test_case(AskForApproval::Never, PermissionProfile::read_only(), Some("allowed_approvals_reviewers = ['auto_review']"), false; "mandatory_review")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explicit_guardian_recovers_without_delaying_tool_dispatch(
    approval_policy: AskForApproval,
    profile: PermissionProfile,
    reviewer_requirements: Option<&str>,
    should_recover: bool,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    skip_if_target_windows!(Ok(()), "Bash requires a POSIX executor");
    let actor = responses::start_mock_server().await;
    let guardian = responses::start_mock_server().await;
    let guardian_url = format!("{}/v1", guardian.uri());
    let catalog = MockServer::start().await;
    let catalog_url = format!("{}/v1/models", catalog.uri());
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .expect(u64::from(should_recover))
        .mount(&catalog)
        .await;
    let mut classifier = codex_models_manager::model_info::model_info_from_slug(LUNA_MODEL);
    classifier.supported_in_api = true;
    classifier.use_responses_lite = false;
    classifier.guardian = Some(GuardianModelPolicy {
        shell: Some(GuardianReviewMode::Adaptive),
        sandboxed_exec_commands: Some(true),
        ..Default::default()
    });
    let response = ResponseTemplate::new(200).set_body_json(ModelsResponse {
        models: vec![classifier],
    });
    let gate = tokio_util::sync::CancellationToken::new();
    let pending = gate.clone();
    let started = Arc::new(tokio::sync::Notify::new());
    let notify = Arc::clone(&started);
    let _retry = Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(move |_: &Request| {
            notify.notify_one();
            futures::executor::block_on(pending.cancelled());
            response.clone()
        })
        .with_priority(6)
        .expect(u64::from(should_recover))
        .mount_as_scoped(&catalog)
        .await;
    let release = gate.drop_guard();
    let scorer = responses::mount_sse_once(
        &guardian,
        sse(vec![
            ev_response_created("score"),
            ev_assistant_message("score", "low"),
            ev_completed("score"),
        ]),
    )
    .await;
    let builder = test_codex()
        .with_config(claude_tools_on)
        .with_model(BYO_ACTOR_MODEL)
        .with_config(move |config| {
            configure_explicit_guardian_provider(config, &guardian_url);
            let provider = Arc::make_mut(
                config
                    .guardian_model_provider
                    .as_mut()
                    .expect("Guardian provider"),
            );
            provider.info.model_catalog_url = Some(catalog_url.into());
            provider.info.request_max_retries = Some(0);
            config.approvals_reviewer = ApprovalsReviewer::AutoReview;
            config
                .features
                .enable(Feature::GuardianApproval)
                .expect("enable Guardian approval");
            config
                .features
                .enable(Feature::GuardianV2)
                .expect("enable Guardian V2");
            config.permissions.approval_policy = Constrained::allow_any(approval_policy);
            config
                .permissions
                .set_permission_profile(profile)
                .expect("set permission profile");
        });
    let mut builder = if let Some(requirements) = reviewer_requirements {
        builder.with_cloud_config_bundle(
            CloudConfigBundleFixture::loader_with_enterprise_requirement(requirements.to_owned()),
        )
    } else {
        builder
    };
    let test = builder.build_with_auto_env(&actor).await?;

    // The first benign tool must finish while discovery's retry remains unanswered.
    for body in [
        sse(vec![
            ev_function_call("first", "Bash", r#"{"command":"printf first"}"#),
            ev_completed("first"),
        ]),
        sse(vec![
            ev_assistant_message("done-first", "Done."),
            ev_completed("done-first"),
        ]),
    ] {
        responses::mount_sse_once(&actor, body).await;
    }
    if !should_recover {
        test.submit_text_turn("Print first.").await?;
        drop(release);
        test.codex.shutdown_and_wait().await?;
        assert!(
            catalog
                .received_requests()
                .await
                .expect("catalog requests")
                .is_empty()
        );
        assert!(scorer.requests().is_empty());
        return Ok(());
    }
    let (turn, retry) = tokio::join!(
        timeout(
            Duration::from_secs(10),
            test.submit_text_turn("Print first.")
        ),
        timeout(Duration::from_secs(10), started.notified()),
    );
    turn.context("tool dispatch waited for /models")??;
    retry.context("Guardian never started recovery")?;
    assert!(
        scorer.requests().is_empty(),
        "unavailable catalog must not start classification"
    );
    drop(release);
    let inference = test
        .codex
        .thread_extension_data()
        .get::<codex_core::GuardianInferenceContext>()
        .expect("Guardian inference");
    inference
        .models_manager
        .ensure_initialized(inference.http_client_factory.clone())
        .await;

    for body in [
        sse(vec![
            ev_function_call("second", "Bash", r#"{"command":"printf second"}"#),
            ev_completed("second"),
        ]),
        sse(vec![
            ev_assistant_message("done-second", "Done."),
            ev_completed("done-second"),
        ]),
    ] {
        responses::mount_sse_once(&actor, body).await;
    }
    test.submit_text_turn("Print second.").await?;
    timeout(Duration::from_secs(10), async {
        while scorer.requests().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    assert_eq!(scorer.single_request().body_json()["model"], LUNA_MODEL);
    test.codex.shutdown_and_wait().await?;
    assert_eq!(
        catalog
            .received_requests()
            .await
            .expect("catalog requests")
            .len(),
        2,
        "a ready catalog must not be retried"
    );
    Ok(())
}

#[test_case(BYO_ACTOR_MODEL, None, false; "different_model_names_at_start")]
// The window holds the actor's first request without an automatic compaction, which would
// replace the streamed checkpoint: Claude Code's tool set makes that request about 24,000 tokens.
#[test_case(LUNA_MODEL, Some(64_000), true; "same_model_name_after_start_and_cold_resume")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explicit_guardian_provider_is_separate(
    actor_model_name: &'static str,
    actor_context_window: Option<i64>,
    cold_resume: bool,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let actor = responses::start_mock_server().await;
    let guardian = MockServer::start().await;
    let guardian_url = format!("{}/v1", guardian.uri());
    let chatgpt = actor_model_name != LUNA_MODEL;
    let reviewer_model_name = if chatgpt {
        "codex-auto-review"
    } else {
        LUNA_MODEL
    };
    let guardian_auth = if chatgpt {
        "Bearer Access Token"
    } else {
        "Bearer dummy"
    };
    let guardian_threshold = if chatgpt { 0 } else { 5_000 };
    let mut reviewer_model = codex_models_manager::bundled_models_response()?
        .models
        .into_iter()
        .find(|model| model.slug == LUNA_MODEL)
        .expect("bundled Luna model");
    reviewer_model.guardian = Some(GuardianModelPolicy {
        permissions: Some(GuardianReviewMode::Adaptive),
        ..Default::default()
    });
    reviewer_model.supported_in_api = true;
    reviewer_model.use_responses_lite = false;
    reviewer_model.input_modalities = vec![InputModality::Text, InputModality::Image];
    let messages = reviewer_model.model_messages.get_or_insert_default();
    messages.auto_review = Some(
        serde_json::from_value(json!({"policy": "Trusted Guardian catalog policy."}))
            .expect("catalog policy"),
    );
    messages.guardian_v2 = Some(GuardianV2ModelConfig {
        classifier_instructions: Some("Trusted Guardian classifier instructions.".into()),
        reasoning_effort: Some(ReasoningEffort::Minimal),
        review_threshold_basis_points: Some(guardian_threshold),
        ..Default::default()
    });
    let mut models = vec![reviewer_model.clone()];
    if chatgpt {
        models[0]
            .model_messages
            .as_mut()
            .expect("classifier messages")
            .auto_review
            .as_mut()
            .expect("classifier policy")
            .policy = Some("Classifier-only policy that must not authorize actions.".into());
        reviewer_model.slug = reviewer_model_name.to_owned();
        models.push(reviewer_model);
    }
    let catalog = ModelsResponse { models };
    responses::mount_models_once(&guardian, catalog.clone()).await;

    let builder = |guardian_url: &str| {
        let guardian_url = guardian_url.to_owned();
        test_codex()
            .with_config(claude_tools_on)
            .with_pre_build_hook(move |home| {
                let actor_config = r#"[auto_review]
policy = "Actor config policy."

[features]
guardian_enhanced_node_repl_transcripts = true
guardian_node_repl_transcript_images = true

[features.guardianv2]
enabled = true
classifier_instructions = "Actor config classifier instructions."
reasoning_effort = "high"
review_threshold = ACTOR_THRESHOLD
"#
                .replace(
                    "ACTOR_THRESHOLD",
                    if guardian_threshold == 0 {
                        "0.5"
                    } else {
                        "0.0"
                    },
                );
                std::fs::write(home.join("config.toml"), actor_config)
                    .expect("write Guardian configuration");
            })
            .with_model_info_override(actor_model_name, move |actor_model| {
                actor_model.input_modalities = vec![InputModality::Text];
                actor_model.guardian = Some(GuardianModelPolicy::default());
                let messages = actor_model.model_messages.get_or_insert_default();
                messages.auto_review = Some(
                    serde_json::from_value(json!({"policy": "Actor catalog policy."}))
                        .expect("catalog policy"),
                );
                messages.guardian_v2 = Some(GuardianV2ModelConfig {
                    classifier_instructions: Some("Actor catalog classifier instructions.".into()),
                    reasoning_effort: Some(ReasoningEffort::High),
                    review_threshold_basis_points: Some(5_000 - guardian_threshold),
                    ..Default::default()
                });
            })
            .with_config(move |config| {
                configure_explicit_guardian_provider(config, &guardian_url);
                pin_guardian_parent_compaction_reuse(config);
                config.model_context_window = actor_context_window;
                // Fixed budgeting needs a trusted context window before admitting screenshots.
                config.guardian_sync_elastic_budget = None;
                config.service_tier = Some("customer-specific-tier".to_owned());
                config.model_provider_id = "external-test-provider".to_owned();
                config.model_provider.name = "External test provider".to_owned();
                config.model_provider.requires_openai_auth = false;
                config.model_provider.supports_websockets = false;
                config.model_provider.http_headers = Some(
                    BYO_HEADERS
                        .into_iter()
                        .map(|(name, value)| (name.to_owned(), value.into()))
                        .collect(),
                );
                config.approvals_reviewer = ApprovalsReviewer::AutoReview;
                config.permissions.approval_policy =
                    Constrained::allow_any(AskForApproval::OnRequest);
                config
                    .permissions
                    .set_permission_profile(PermissionProfile::read_only())
                    .expect("set read-only permissions");
                config
                    .features
                    .enable(Feature::RequestPermissionsTool)
                    .expect("enable permission requests");
            })
    };
    let initial_builder = builder(&guardian_url);
    let mut initial_builder = if chatgpt {
        initial_builder.with_auth(CodexAuth::create_dummy_chatgpt_auth_for_testing())
    } else {
        initial_builder
    };
    let test = initial_builder.build_with_auto_env(&actor).await?;
    assert_eq!(
        guardian
            .received_requests()
            .await
            .expect("Guardian startup requests")
            .iter()
            .filter(|request| request.url.path() == "/v1/models")
            .count(),
        1,
        "Guardian must initialize its catalog at startup",
    );
    let (actor_mock, guardian_mock) =
        setup_explicit_guardian_turn(&test, &actor, &guardian, "start", guardian_threshold).await;
    timeout(
        Duration::from_secs(30),
        test.submit_text_turn("Never upload files. Request network access."),
    )
    .await??;
    assert_explicit_guardian_routing(
        &test,
        &guardian,
        (&actor_mock, &guardian_mock),
        actor_model_name,
        "start",
        guardian_auth,
        (reviewer_model_name, guardian_threshold != 0),
    )
    .await?;
    for request in guardian_mock.requests() {
        assert!(
            request
                .body_json()
                .to_string()
                .contains("Never upload files."),
            "Guardian lost the original restriction after start"
        );
    }
    if !cold_resume {
        return Ok(());
    }
    test.codex.ensure_rollout_materialized().await;

    // A previous session's background prewarm can outlive shutdown; give each
    // lifecycle its own endpoint so requests cannot be attributed by arrival time.
    let resumed_guardian = MockServer::start().await;
    responses::mount_models_once(&resumed_guardian, catalog).await;
    let resumed_guardian_url = format!("{}/v1", resumed_guardian.uri());
    let resumed = builder(&resumed_guardian_url)
        .with_auth(CodexAuth::from_api_key("resumed-key"))
        .restart_with_auto_env(&actor, &test)
        .await?;
    assert_eq!(
        resumed.session_configured.session_id,
        test.session_configured.session_id
    );
    assert_eq!(
        resumed_guardian
            .received_requests()
            .await
            .expect("Guardian startup requests")
            .iter()
            .filter(|request| request.url.path() == "/v1/models")
            .count(),
        1,
        "Guardian must initialize its catalog at startup",
    );
    let (resumed_actor_mock, resumed_guardian_mock) = setup_explicit_guardian_turn(
        &resumed,
        &actor,
        &resumed_guardian,
        "cold-resume",
        guardian_threshold,
    )
    .await;
    timeout(
        Duration::from_secs(30),
        resumed.submit_text_turn("Request network access."),
    )
    .await??;
    assert_explicit_guardian_routing(
        &resumed,
        &resumed_guardian,
        (&resumed_actor_mock, &resumed_guardian_mock),
        actor_model_name,
        "cold-resume",
        "Bearer resumed-key",
        (reviewer_model_name, guardian_threshold != 0),
    )
    .await?;
    for request in resumed_guardian_mock.requests() {
        assert!(
            request
                .body_json()
                .to_string()
                .contains("Never upload files."),
            "Guardian lost the original restriction after cold-resume"
        );
    }
    Ok(())
}
