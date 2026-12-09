// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use codex_protocol::protocol::MultiAgentVersion;
use core_test_support::claude_tools::claude_tools_on;
use pretty_assertions::assert_eq;

/// Cold follow-ups inherit their parent's environments with Claude Code's tool set on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cold_followups_inherit_environments_from_the_parent() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let server = start_mock_server().await;
    let configure = |config: &mut codex_core::config::Config| {
        claude_tools_on(config);
        config.model = Some(ROLE_MODEL.to_owned());
        for feature in [Feature::Collab, Feature::MultiAgentV2, Feature::Sqlite] {
            config
                .features
                .enable(feature)
                .expect("enable test feature");
        }
        config.multi_agent_v2.max_concurrent_threads_per_session = 4;
    };
    // `Agent` takes no `environment_ids`, so the team runs on multi-agent v3, whose turns keep
    // `spawn_agent`; its follow-up tool is `send_message`.
    let v3 = |model: &mut codex_protocol::openai_models::ModelInfo| {
        model.multi_agent_version = Some(MultiAgentVersion::V3)
    };
    let initial = test_codex()
        .with_model_info_override(ROLE_MODEL, v3)
        .with_config(move |config| {
            configure(config);
            config.multi_agent_v2.expose_spawn_agent_environment_ids = true;
        })
        .build_with_auto_env(&server)
        .await?;
    let environment = initial
        .executor_environment()
        .selection()
        .environment_id
        .clone();

    // Root -> worker -> two siblings. Only the second sibling has an executor.
    for (prompt, call, tool, args) in [
        (
            "start the team",
            "spawn-team",
            "spawn_agent",
            json!({"task_name": "worker", "message": "create siblings", "fork_turns": "none"}),
        ),
        (
            "create siblings",
            "spawn-first",
            "spawn_agent",
            json!({"task_name": "first", "message": "first task", "fork_turns": "none", "environment_ids": []}),
        ),
        (
            "spawn-first",
            "spawn-second",
            "spawn_agent",
            json!({"task_name": "second", "message": "second task", "fork_turns": "none", "environment_ids": [environment]}),
        ),
        (
            "restart the team",
            "wake-first",
            "send_message",
            json!({"target": "/root/worker/first", "message": "wake your sibling"}),
        ),
        (
            "wake your sibling",
            "wake-second",
            "send_message",
            json!({"target": "/root/worker/second", "message": "continue your task"}),
        ),
    ] {
        mount_sse_once_match(
            &server,
            move |request: &wiremock::Request| {
                // Match incoming messages and tool results, skipping the sender's tool arguments.
                let body: Value =
                    serde_json::from_slice(&decoded_body(request).expect("request body"))
                        .expect("Responses request");
                body["input"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item["type"] != "function_call" && item.to_string().contains(prompt)
                    })
                })
            },
            sse(vec![
                ev_response_created(call),
                ev_function_call_with_namespace(
                    call,
                    COLLABORATION_NAMESPACE,
                    tool,
                    &args.to_string(),
                ),
                ev_completed(call),
            ]),
        )
        .await;
    }
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .respond_with(sse_response(sse(vec![ev_completed("done")])))
        .with_priority(/*p*/ 10)
        .mount(&server)
        .await;
    let mut created = initial.thread_manager.subscribe_thread_created();
    initial.submit_turn("start the team").await?;
    let mut next_child =
        async || tokio::time::timeout(Duration::from_secs(10), created.recv()).await;
    let worker = next_child().await??;
    let first = next_child().await??;
    let second = next_child().await??;
    for id in [first, second, worker] {
        let child = initial.thread_manager.get_thread(id).await?;
        wait_for_event(&child, |event| matches!(event, EventMsg::TurnComplete(_))).await;
        child.shutdown_and_wait().await?;
    }
    let resumed = test_codex()
        .with_model_info_override(ROLE_MODEL, v3)
        .with_config(configure)
        .restart_with_auto_env(&server, &initial)
        .await?;
    assert_eq!(
        resumed.thread_manager.list_thread_ids().await,
        vec![resumed.session_configured.thread_id]
    );

    resumed.submit_turn("restart the team").await?;
    let first = resumed.thread_manager.get_thread(first).await?;
    wait_for_event(&first, |event| matches!(event, EventMsg::TurnComplete(_))).await;
    assert!(first.environment_selections().await.is_empty());
    let second = resumed.thread_manager.get_thread(second).await?;
    let worker = resumed.thread_manager.get_thread(worker).await?;
    assert_eq!(
        second.environment_selections().await,
        worker.environment_selections().await
    );
    assert_eq!(
        second
            .thread_settings_snapshot()
            .await
            .spawn_environment_ids,
        Some(vec![environment])
    );
    Ok(())
}
