// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use serde_json::json;

#[tokio::test]
async fn goal_deferral_preserves_client_tool_search() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let server = responses::start_mock_server().await;
    let mock = responses::mount_sse_once(&server, responses::sse_completed("resp-1")).await;
    let home = TempDir::new()?;
    MockResponsesConfig::new(&server.uri())
        .with_model("gpt-5.5")
        .disable_feature(Feature::Collab)
        .with_extra_config("[features.tool_registry]\nerror_on_tool_collisions = true")
        .write(home.path())?;
    app_test_support::write_claude_tools_on(home.path())?;
    let mut app = TestAppServer::builder()
        .with_codex_home(home.path())
        .without_managed_config()
        .build_initialized()
        .await?;
    let thread = app
        .start_thread(ThreadStartParams {
            dynamic_tools: Some(vec![DynamicToolSpec::Function(DynamicToolFunctionSpec {
                output_schema: None,
                name: "tool_search".into(),
                description: "Search the client's tools".into(),
                input_schema: json!({"type": "object", "properties": {}}),
                defer_loading: false,
            })]),
            ..Default::default()
        })
        .await?;
    app.start_turn_and_wait_for_completion(TurnStartParams {
        thread_id: thread.thread.id,
        input: vec![V2UserInput::Text {
            text: "Find a tool.".into(),
            text_elements: vec![],
        }],
        ..Default::default()
    })
    .await?;
    let request = mock.single_request().body_json();
    let tools = request["tools"].as_array().expect("initial tools");
    assert!(
        tools
            .iter()
            .any(|tool| tool["type"] == "function" && tool["name"] == "tool_search")
    );
    // `AskUserQuestion` takes the place of `request_user_input`, which a discoverable turn
    // would defer into `message_user`, and is offered directly.
    assert!(tools.iter().any(|tool| tool["name"] == "AskUserQuestion"));
    for name in ["create_goal", "get_goal", "update_goal"] {
        assert!(
            responses::namespace_child_tool(&request, "goals", name).is_some(),
            "missing {name}"
        );
    }
    Ok(())
}
