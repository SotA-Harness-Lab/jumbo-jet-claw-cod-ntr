// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::responses::ev_function_call;
use pretty_assertions::assert_eq;
use serde_json::json;

#[tokio::test]
async fn websocket_disconnect_cancels_guardian_review_and_releases_thread() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let (release, gate) = tokio::sync::oneshot::channel();
    let (guardian, _) = start_streaming_sse_server(vec![vec![StreamingSseChunk {
        gate: Some(gate),
        body: sse(vec![ev_completed("review")]),
    }]])
    .await;
    let home = TempDir::new()?;
    app_test_support::MockResponsesConfig::new(guardian.uri())
        .with_approval_policy("on-request")
        .with_root_config("approvals_reviewer = \"auto_review\"")
        .with_extra_config("[auto_review]\ntimeout_ms = 0")
        .write(home.path())?;
    app_test_support::write_claude_tools_on(home.path())?;
    let (mut process, addr) = spawn_websocket_server(home.path()).await?;
    let mut owner = connect_websocket(addr).await?;
    let mut observer = connect_websocket(addr).await?;
    for client in [&mut owner, &mut observer] {
        send_request(
            client,
            "initialize",
            /*id*/ 1,
            Some(json!({
                "clientInfo": {"name":"guardian-test","version":"1"},
                "capabilities": {"experimentalApi":true}
            })),
        )
        .await?;
        read_response_for_id(client, /*id*/ 1).await?;
    }
    let thread_id = start_thread(&mut owner, /*id*/ 2).await?;
    send_request(&mut owner, "thread/guardianReview", /*id*/ 4, Some(json!({
        "threadId":thread_id, "toolCall":{
            "type":"function_call","name":"Bash","call_id":"review",
            "arguments":r#"{"command":"touch marker","dangerouslyDisableSandbox":true,"description":"create the marker"}"#
        }
    }))).await?;
    timeout(
        DEFAULT_READ_TIMEOUT,
        guardian.wait_for_request_count(/*count*/ 1),
    )
    .await?;
    owner.close(None).await?;
    drop(owner);

    send_request(&mut observer, "thread/inject_items", /*id*/ 5, Some(json!({
        "threadId":thread_id, "items":[{"type":"function_call_output","call_id":"review","output":"recorded"}]
    }))).await?;
    // Disconnect must release the thread before the 30-second connection drain timeout.
    let response = timeout(
        Duration::from_secs(10),
        read_response_for_id(&mut observer, /*id*/ 5),
    )
    .await??;
    assert_eq!(response.result, json!({}));
    drop(release);
    process.kill().await?;
    Ok(())
}

#[tokio::test]
async fn idle_child_unloads_while_message_board_stays_connected() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let done = app_test_support::create_final_assistant_message_sse_response("Ready.")?;
    let server = create_mock_responses_server_sequence_unchecked(vec![
        sse(vec![
            ev_function_call(
                "spawn-worker",
                "Agent",
                r#"{"description":"worker","prompt":"Say ready.","name":"worker","run_in_background":true}"#,
            ),
            ev_completed("spawn"),
        ]),
        done.clone(),
        done,
    ])
    .await;
    let codex_home = TempDir::new()?;
    MockResponsesConfig::new(&server.uri())
        .enable_feature(Feature::MultiAgentV2)
        .disable_feature(Feature::CodeMode)
        .disable_feature(Feature::CodeModeOnly)
        .with_root_config("thread_unload_delay_secs = 0")
        .write(codex_home.path())?;
    app_test_support::write_claude_tools_on(codex_home.path())?;
    let (mut process, address) = spawn_websocket_server(codex_home.path()).await?;
    let mut owner = connect_websocket(address).await?;
    send_initialize_request(&mut owner, /*id*/ 1, "ws_thread_owner").await?;
    read_response_for_id(&mut owner, /*id*/ 1).await?;
    let parent = start_thread(&mut owner, /*id*/ 2).await?;
    let mut board = connect_websocket(address).await?;
    send_initialize_request(&mut board, /*id*/ 1, MESSAGE_BOARD_CLIENT_NAME).await?;
    read_response_for_id(&mut board, /*id*/ 1).await?;

    send_request(
        &mut owner,
        "turn/start",
        /*id*/ 3,
        Some(json!({"threadId": parent, "input": [{"type": "text", "text": "Spawn a worker."}]})),
    )
    .await?;
    let mut child = None;
    for _ in 0..2 {
        let completed = read_notification_for_method(&mut owner, "turn/completed").await?;
        let params = completed.params.context("turn completion")?;
        assert_eq!(params["turn"]["status"], "completed");
        if params["threadId"] != parent {
            child = Some(params["threadId"].as_str().context("child ID")?.to_owned());
        }
    }
    let child = child.context("child turn must complete")?;
    send_request(
        &mut owner,
        "thread/unsubscribe",
        /*id*/ 4,
        Some(json!({"threadId": child})),
    )
    .await?;
    let (reply, closed) =
        read_response_and_notification_for_method(&mut owner, /*id*/ 4, "thread/closed")
            .await
            .context("idle child should unload with the board still connected")?;
    assert_eq!(reply.result, json!({"status": "unsubscribed"}));
    assert_eq!(closed.params, Some(json!({"threadId": child})));
    // Query over the original board socket to rule out a disconnect causing the unload.
    assert_loaded_threads(&mut board, /*id*/ 2, &[&parent]).await?;
    process.kill().await?;
    Ok(())
}
