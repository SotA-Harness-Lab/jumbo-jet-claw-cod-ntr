// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_claude_tool_call;
use core_test_support::skip_if_no_network;
use pretty_assertions::assert_eq;

#[test_case::test_case(AMAZON_BEDROCK_PROVIDER_ID, "openai.gpt-5.6-sol"; "mantle")]
#[test_case::test_case(AMAZON_BEDROCK_RUNTIME_PROVIDER_ID, "global.openai.gpt-5.6-sol"; "runtime")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bedrock_catalog_selects_v2_and_rejects_unadvertised_flex(
    provider_id: &'static str,
    model: &'static str,
) -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    let server = responses::start_mock_server().await;
    const CALL_ID: &str = "spawn-worker";
    let mock = responses::mount_sse_sequence(
        &server,
        vec![
            responses::sse(vec![
                responses::ev_response_created("spawn"),
                ev_claude_tool_call(
                    CALL_ID,
                    "Agent",
                    &serde_json::json!({
                        "description": "worker",
                        "prompt": "Do the task",
                        "name": "worker",
                        "service_tier": "flex",
                    }),
                ),
                responses::ev_completed("spawn"),
            ]),
            responses::sse(vec![responses::ev_completed("done")]),
        ],
    )
    .await;
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_auth(CodexAuth::BedrockApiKey(BedrockApiKeyAuth {
            api_key: "dummy".to_string(),
            region: "us-east-1".to_string(),
        }))
        .with_model(model)
        .with_config(move |config| {
            let base_url = config.model_provider.base_url.clone();
            config.model_provider_id = provider_id.to_string();
            config.model_provider = built_in_model_providers(/*openai_base_url*/ None)
                .remove(provider_id)
                .expect("built-in Bedrock provider");
            config.model_provider.base_url = base_url;
            config.multi_agent_v2.expose_spawn_agent_service_tier = true;
        })
        .build_with_auto_env(&server)
        .await?;
    assert!(!test.config.features.enabled(Feature::MultiAgentV2));
    assert!(test.config.model_catalog.is_none());

    test.submit_text_turn("Spawn a worker on Flex").await?;

    assert_eq!(
        test.codex.multi_agent_version(),
        Some(MultiAgentVersion::V2)
    );
    let requests = mock.requests();
    assert_eq!(requests.len(), 2);
    let declarations = requests[0].inputs_of_type("additional_tools");
    // `Agent` starts agents in place of `spawn_agent`. It is a plain function tool, which a
    // Responses Lite catalog declares in the `functions` namespace.
    assert!(
        declarations
            .iter()
            .any(|item| responses::namespace_child_tool(item, "functions", "Agent").is_some()),
        "default Bedrock catalog should expose functions.Agent",
    );
    for tool in ["wait_agent", "followup_task"] {
        assert!(
            declarations
                .iter()
                .any(|item| responses::namespace_child_tool(item, "collaboration", tool).is_some()),
            "default Bedrock catalog should expose collaboration.{tool}",
        );
    }
    assert!(
        !declarations.iter().any(|item| {
            responses::namespace_child_tool(item, "collaboration", "spawn_agent").is_some()
        }),
        "Agent should stand for collaboration.spawn_agent",
    );
    let (output, _) = requests[1]
        .function_call_output_content_and_success(CALL_ID)
        .expect("Agent error output");
    assert_eq!(
        output,
        Some(format!(
            "Service tier `flex` is unavailable for model `{model}`. Omit service_tier to inherit the usual tier."
        ))
    );
    Ok(())
}
