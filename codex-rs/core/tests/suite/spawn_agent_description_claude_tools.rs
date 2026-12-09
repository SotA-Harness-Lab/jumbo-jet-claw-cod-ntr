// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::responses::ev_function_call;
use pretty_assertions::assert_eq;
use test_case::test_case;

const AGENT_TOOL_NAME: &str = "Agent";

/// The description of `Agent`, which stands for `spawn_agent`.
fn agent_description(body: &Value) -> Option<String> {
    body.get("tools")
        .and_then(Value::as_array)
        .and_then(|tools| {
            tools
                .iter()
                .find(|tool| tool.get("name").and_then(Value::as_str) == Some(AGENT_TOOL_NAME))
        })
        .and_then(|tool| tool.get("description"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// `Agent` lists the visible models in its description, or leaves them to the conversation's
/// model catalog, and its error for an unknown model names the same ones.
#[test_case(false, true; "schema")]
#[test_case(true, false; "context")]
#[test_case(true, true; "hidden")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn expanded_spawn_model_catalog_and_error_preserve_the_visible_limit(
    model_catalog_in_context: bool,
    hide_model_catalog_in_context: bool,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let server = start_mock_server().await;
    let long_description = "x".repeat(300);
    let mut models = (1..=17)
        .map(|index| {
            let slug = format!("picker-model-{index:02}");
            let description = if index == 1 {
                long_description.as_str()
            } else {
                "Picker model"
            };
            let mut model = test_model_info(
                &slug,
                &slug,
                description,
                ModelVisibility::List,
                ReasoningEffort::Low,
                Vec::new(),
                Vec::new(),
            );
            model.priority = index;
            model
        })
        .collect::<Vec<_>>();
    let mut hidden = models[0].clone();
    hidden.slug = "hidden-model".to_string();
    hidden.visibility = ModelVisibility::Hide;
    hidden.priority = -2;
    let mut disabled = models[0].clone();
    disabled.slug = "disabled-model".to_string();
    disabled.multi_agent_version = Some(MultiAgentVersion::Disabled);
    disabled.priority = -1;
    models.extend([hidden, disabled]);
    mount_models_once(&server, ModelsResponse { models }).await;

    const CALL_ID: &str = "unknown-spawn-model";
    let responses = mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("resp1"),
                ev_function_call(
                    CALL_ID,
                    AGENT_TOOL_NAME,
                    &serde_json::json!({
                        "description": "worker",
                        "prompt": "Do the task",
                        "name": "worker",
                        "model": "missing-model",
                    })
                    .to_string(),
                ),
                ev_completed("resp1"),
            ]),
            sse(vec![ev_response_created("resp2"), ev_completed("resp2")]),
        ],
    )
    .await;
    let test = test_codex()
        .with_auth(CodexAuth::create_dummy_chatgpt_auth_for_testing())
        .with_model("picker-model-01")
        .with_config(move |config| {
            claude_tools_on(config);
            config.features.enable(Feature::Collab).unwrap();
            config.features.enable(Feature::MultiAgentV2).unwrap();
            config
                .features
                .set_enabled(Feature::ModelCatalogInContext, model_catalog_in_context)
                .unwrap();
            config
                .features
                .set_enabled(
                    Feature::HideModelCatalogInContext,
                    hide_model_catalog_in_context,
                )
                .expect("configure world-state listing");
            config.multi_agent_v2.hide_spawn_agent_metadata = false;
        })
        .build_with_auto_env(&server)
        .await?;
    wait_for_model_available(&test.thread_manager.get_models_manager(), "picker-model-01").await;
    test.submit_turn("hello").await?;

    let requests = responses.requests();
    assert_eq!(requests.len(), 2);
    let description = agent_description(&requests[0].body_json()).expect("Agent description");
    let catalog = requests[0]
        .message_input_texts("developer")
        .into_iter()
        .find(|message| message.starts_with("<model_catalog>"));
    let show_catalog = model_catalog_in_context && !hide_model_catalog_in_context;
    assert_eq!(catalog.is_some(), show_catalog);
    // `Agent` lists the models itself or leaves them to the conversation: its description
    // never points to the `<model_catalog>` listing.
    assert!(!description.contains("<model_catalog>"));
    let expected = (1..=16)
        .map(|index| format!("picker-model-{index:02}"))
        .collect::<Vec<_>>();
    let listing = catalog.as_deref().unwrap_or(&description);
    let listed = listing
        .lines()
        .filter_map(|line| line.strip_prefix("- `"))
        .filter_map(|line| line.split_once('`').map(|(slug, _)| slug.to_string()))
        .collect::<Vec<_>>();
    if model_catalog_in_context && hide_model_catalog_in_context {
        assert!(listed.is_empty());
    } else {
        assert_eq!(listed, expected);
    }
    if model_catalog_in_context {
        assert!(!listing.contains(&"x".repeat(251)));
    } else {
        assert!(listing.contains(&long_description));
    }

    let (output, _) = requests[1]
        .function_call_output_content_and_success(CALL_ID)
        .expect("Agent error output");
    assert_eq!(
        output,
        Some(format!(
            "Unknown model `missing-model` for spawn_agent. Available models: {}",
            expected.join(", ")
        ))
    );
    Ok(())
}
