// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call;
use core_test_support::skip_if_no_network;
use pretty_assertions::assert_eq;
use serde_json::json;
use test_case::test_case;

#[cfg_attr(windows, ignore = "no Bash on Windows")]
#[test_case(false; "http")]
#[test_case(true; "websocket")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connector_capture_does_not_publish_shell_metadata(websocket: bool) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_config(|config| {
            config
                .features
                .disable(Feature::CodeMode)
                .expect("disable code mode");
            config
                .features
                .disable(Feature::CodeModeOnly)
                .expect("disable code-mode-only tools");
            config
                .features
                .enable(Feature::UnifiedExec)
                .expect("enable unified exec");
            config
                .features
                .disable(Feature::ExecutedToolCallMetadata)
                .expect("disable tool-call metadata");
            config
                .features
                .enable(Feature::ConnectorToolResultPassthrough)
                .expect("enable connector result passthrough");
        });
    let call = |id| {
        let mut call = ev_bash_call(id, "echo connector-capture-shell-marker");
        call["item"]["id"] = json!(format!("fc_{id}"));
        call
    };
    let events = vec![
        vec![
            ev_response_created("shell"),
            call("shell-only"),
            ev_completed("shell"),
        ],
        vec![
            ev_response_created("second-shell"),
            call("second-shell"),
            ev_completed("second-shell"),
        ],
        vec![ev_response_created("done"), ev_completed("done")],
    ];
    let http_server = if websocket {
        None
    } else {
        Some(start_mock_server().await)
    };
    let http_mock = if let Some(server) = &http_server {
        Some(mount_sse_sequence(server, events.iter().cloned().map(sse).collect()).await)
    } else {
        None
    };
    let websocket_server = if websocket {
        let mut responses = vec![vec![ev_response_created("warmup"), ev_completed("warmup")]];
        responses.extend(events);
        Some(start_websocket_server(vec![responses]).await)
    } else {
        None
    };
    let test = if let Some(server) = &websocket_server {
        builder.build_with_websocket_server(server).await?
    } else {
        builder
            .build_with_auto_env(http_server.as_ref().expect("HTTP test server"))
            .await?
    };
    test.submit_turn("Run the shell command").await?;
    let request = if let Some(server) = &websocket_server {
        let connection = server.single_connection();
        assert_eq!(connection.len(), 4);
        assert_eq!(connection[2].body_json()["previous_response_id"], "shell");
        let request = connection[3].body_json();
        assert_eq!(request["previous_response_id"], "second-shell");
        request
    } else {
        let requests = http_mock
            .as_ref()
            .expect("HTTP response sequence")
            .requests();
        assert_eq!(requests.len(), 3);
        requests[2].body_json()
    };
    let outputs = request["input"]
        .as_array()
        .expect("follow-up input")
        .iter()
        .filter(|item| item["type"] == "function_call_output")
        .collect::<Vec<_>>();
    assert_eq!(outputs.len(), if websocket { 1 } else { 2 });
    for output in outputs {
        assert!(
            output["output"]
                .to_string()
                .contains("connector-capture-shell-marker")
        );
        assert_eq!(tool_call_metadata(output.clone()), json!({}));
    }
    test.codex.shutdown_and_wait().await?;
    if let Some(server) = websocket_server {
        server.shutdown().await;
    }
    Ok(())
}
