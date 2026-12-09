// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_claude_tool_call;
use pretty_assertions::assert_eq;

/// A host restriction survives the websocket warmup with `TodoWrite`, which stands for
/// `update_plan`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_restriction_survives_websocket_warmup() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let plan = |id: &str| {
        ev_claude_tool_call(
            id,
            "TodoWrite",
            &json!({"todos": [{
                "content": "inspect",
                "status": "in_progress",
                "activeForm": "Inspecting",
            }]}),
        )
    };
    let blocked = plan("blocked");
    let server = responses::start_websocket_server(vec![vec![
        vec![responses::ev_completed("warmup")],
        vec![blocked.clone(), responses::ev_completed("restricted")],
        vec![plan("restored"), responses::ev_completed("unrestricted")],
        vec![responses::ev_completed("done")],
    ]])
    .await;
    let release = server.gate_response_event(&blocked);
    let restricted = Arc::new(AtomicBool::new(true));
    let fixture = host_policy_fixture(Arc::clone(&restricted))
        .with_config(claude_tools_on)
        // `TodoWrite` is offered when the policy allows both it and `update_plan`, whose
        // runtime it delegates to.
        .with_thread_extension(ToolPolicy {
            allowed_tools: Some(vec![
                ToolName::namespaced("functions", "update_plan"),
                ToolName::plain("TodoWrite"),
            ]),
            ..Default::default()
        })
        .build_with_websocket_server(&server)
        .await?;
    fixture
        .codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "Update the plan".to_string(),
            text_elements: Vec::new(),
        }]))
        .await?;
    let first = tokio::time::timeout(
        Duration::from_secs(10),
        server.wait_for_request(/*connection_index*/ 0, /*request_index*/ 1),
    )
    .await?
    .body_json();
    let warmup = server.single_connection()[0].body_json();
    assert_eq!(warmup["generate"], false);
    assert_eq!(warmup["tools"], first["tools"]);
    assert_ne!(first["generate"], false);
    assert_eq!(first["tools"], json!([]));
    // The first sampling request keeps its policy even if the gate changes before dispatch.
    restricted.store(false, Ordering::Relaxed);
    release.send(()).expect("release first model response");
    wait_for_event(&fixture.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;
    let requests = server.single_connection();
    assert_eq!(requests.len(), 4);
    let next = requests[2].body_json();
    assert_eq!(next["tools"].as_array().unwrap().len(), 1);
    assert_eq!(next["tools"][0]["name"], "TodoWrite");
    for (request, id, expected) in [
        (&requests[2], "blocked", "unsupported call: TodoWrite"),
        (
            &requests[3],
            "restored",
            codex_claude_compat::tools::todo_write::RESULT_MESSAGE,
        ),
    ] {
        let body = request.body_json();
        let output = body["input"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["type"] == "function_call_output" && item["call_id"] == id)
            .expect("tool output");
        assert_eq!(output["output"], expected);
    }
    fixture.codex.shutdown_and_wait().await?;
    Ok(())
}
