// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_claude_tool_call;
use core_test_support::skip_if_no_network;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test_case::test_case("ultrafast", true, true, Some("default"); "child requests ultrafast from default root")]
#[test_case::test_case("priority", true, false, None; "fast mode enabled")]
#[test_case::test_case("priority", false, true, None; "fast mode disabled")]
#[test_case::test_case("ultrafast", false, true, None; "ultrafast mode enabled")]
#[test_case::test_case("ultrafast", true, false, None; "ultrafast mode disabled")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn spawned_agent_uses_effective_service_tier_from_handshake_through_first_request(
    tier: &'static str,
    fast_mode_enabled: bool,
    ultrafast_mode_enabled: bool,
    different_root_tier: Option<&'static str>,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let mut args = json!({
        "description": "worker",
        "prompt": "hello",
        "run_in_background": true,
    });
    // A fork takes the tier its call asks for, as a full-history fork of `spawn_agent` does.
    if different_root_tier.is_some() {
        args["service_tier"] = json!(tier);
        args["subagent_type"] = json!("fork");
    }
    let root_tier = different_root_tier.unwrap_or(tier);
    let server = start_websocket_server(vec![
        vec![
            vec![ev_response_created("root-warm"), ev_completed("root-warm")],
            vec![
                ev_response_created("root-spawn"),
                // A background agent: the root turn ends while the worker starts.
                ev_claude_tool_call("spawn-worker", "Agent", &args),
                ev_completed("root-spawn"),
            ],
            vec![ev_response_created("root-done"), ev_completed("root-done")],
        ],
        vec![
            vec![
                ev_response_created("child-warm"),
                ev_completed("child-warm"),
            ],
            vec![
                ev_response_created("child-done"),
                ev_completed("child-done"),
            ],
        ],
    ])
    .await;
    let tier_enabled = if tier == "ultrafast" {
        ultrafast_mode_enabled
    } else {
        fast_mode_enabled
    };
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_model("gpt-5.4")
        .with_auth(CodexAuth::create_dummy_chatgpt_auth_for_testing())
        .with_model_info_override("gpt-5.4", move |model| {
            model.service_tiers.push(ModelServiceTier {
                id: tier.to_string(),
                name: "Fast".to_string(),
                description: "Priority processing".to_string(),
            });
        })
        .with_config(move |config| {
            config.multi_agent_v2.expose_spawn_agent_service_tier = different_root_tier.is_some();
            for feature in [Feature::Collab, Feature::MultiAgentV2] {
                config.features.enable(feature).expect("spawn feature");
            }
            if fast_mode_enabled {
                config
                    .features
                    .enable(Feature::FastMode)
                    .expect("fast mode");
            } else {
                config
                    .features
                    .disable(Feature::FastMode)
                    .expect("fast mode");
            }
            config
                .features
                .set_enabled(Feature::UltrafastMode, ultrafast_mode_enabled)
                .expect("configure Ultra Fast mode");
            config.service_tier = Some(root_tier.to_string());
        })
        .build_with_websocket_server(&server)
        .await?;
    let mut created_threads = test.thread_manager.subscribe_thread_created();
    tokio::time::timeout(
        Duration::from_secs(5),
        server.wait_for_request(/*connection_index*/ 0, /*request_index*/ 0),
    )
    .await?;
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "spawn a worker".to_string(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                service_tier: Some(Some(root_tier.to_string())),
                ..Default::default()
            }),
        )
        .await?;
    let child_thread_id =
        tokio::time::timeout(Duration::from_secs(5), created_threads.recv()).await??;
    let child = test.thread_manager.get_thread(child_thread_id).await?;

    assert!(
        server
            .wait_for_handshakes(/*expected*/ 2, Duration::from_secs(5))
            .await,
        "child startup should connect before its first turn"
    );
    let handshakes = server.handshakes();
    let expected_hint = if tier_enabled {
        format!("model=gpt-5.4;tier={tier}")
    } else {
        "model=gpt-5.4".to_string()
    };
    assert_eq!(
        handshakes[1].header(X_CODEX_ROUTING_HINT_HEADER),
        Some(expected_hint)
    );
    let child_warmup = tokio::time::timeout(
        Duration::from_secs(5),
        server.wait_for_request(/*connection_index*/ 1, /*request_index*/ 0),
    )
    .await?
    .body_json();
    assert_eq!(child_warmup["generate"], false);
    assert_eq!(
        child_warmup["service_tier"].as_str(),
        tier_enabled.then_some(tier)
    );
    let child_request = tokio::time::timeout(
        Duration::from_secs(5),
        server.wait_for_request(/*connection_index*/ 1, /*request_index*/ 1),
    )
    .await?
    .body_json();
    assert_eq!(
        child_request["service_tier"].as_str(),
        tier_enabled.then_some(tier)
    );
    assert_eq!(server.handshakes().len(), 2);
    child.shutdown_and_wait().await?;
    test.codex.shutdown_and_wait().await?;
    server.shutdown().await;
    Ok(())
}
