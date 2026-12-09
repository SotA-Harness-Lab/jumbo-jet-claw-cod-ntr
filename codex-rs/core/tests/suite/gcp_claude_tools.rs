// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use pretty_assertions::assert_eq;
use test_case::test_case;

/// Code mode on Vertex describes `Bash`, which stands for `exec_command`, inside `exec`.
#[test_case("gpt-6-astra", true; "astra")]
#[test_case("gpt-6-luna", true; "luna")]
#[test_case("gpt-6.1-sol", true; "sol")]
#[test_case("gpt-6.1-terra", true; "terra")]
#[test_case("gpt-6.2-astra", true; "astra_62")]
#[test_case("gpt-6.2-sol", true; "sol_62")]
#[test_case("gpt-6.1-sol", false; "sol_without_incremental_tools")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vertex_requests_use_responses_lite_and_code_mode_only(
    model: &str,
    incremental_tools: bool,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    let response = responses::mount_sse_sequence(
        &server,
        ["resp-1", "resp-2"]
            .into_iter()
            .map(|id| {
                responses::sse(vec![
                    responses::ev_response_created(id),
                    responses::ev_completed(id),
                ])
            })
            .collect(),
    )
    .await;
    let auth_fixture = ProviderAuthCommandFixture::fixed_token("vertex-access-token")?;
    let mut provider = ModelProviderInfo::create_gcp_provider();
    provider.base_url = Some(format!(
        "{}/v1/projects/example-project/locations/global/publishers/openai/v1",
        server.uri()
    ));
    provider.auth = Some(auth_fixture.auth());

    let mut test = test_codex()
        .with_model(model)
        .with_config(move |config| {
            claude_tools_on(config);
            config.model_provider_id = GCP_PROVIDER_ID.to_string();
            config.model_provider = provider;
            config.base_instructions = Some("Vertex test instructions".to_string());
            config.allow_persistent_dynamic_tool_updates = true;
            if !incremental_tools {
                config
                    .features
                    .disable(Feature::IncrementalTools)
                    .expect("disable Responses Lite incremental tools");
            }
        })
        .build_with_auto_env(&server)
        .await?;
    let input_schema = json!({
        "type": "object",
        "properties": {},
        "additionalProperties": false,
    });
    let mut records = DynamicToolNamespaceSpec {
        name: "records".to_string(),
        description: "Record tools.".to_string(),
        tools: vec![
            DynamicToolNamespaceTool::Function(DynamicToolFunctionSpec {
                name: "status".to_string(),
                description: "Get record service status.".to_string(),
                input_schema: input_schema.clone(),
                output_schema: None,
                defer_loading: false,
            }),
            DynamicToolNamespaceTool::Function(DynamicToolFunctionSpec {
                name: "lookup".to_string(),
                description: "Look up a record.".to_string(),
                input_schema,
                output_schema: None,
                defer_loading: true,
            }),
        ],
    };
    let thread = test
        .thread_manager
        .start_thread(StartThreadOptions {
            dynamic_tools: vec![DynamicToolSpec::Namespace(records.clone())],
            ..test.start_thread_options().await
        })
        .await?;
    test.codex = thread.thread;
    test.session_configured = thread.session_configured;

    test.submit_turn("Look up a record").await?;
    let DynamicToolNamespaceTool::Function(status) = &mut records.tools[0];
    status.name = "updated_status".to_string();
    test.codex
        .replace_dynamic_tools(vec![DynamicToolSpec::Namespace(records)])
        .await?;
    test.submit_turn("Refresh the record status").await?;

    let requests = response.requests();
    let [request, updated_request] = requests.as_slice() else {
        anyhow::bail!("expected two Vertex requests, got {}", requests.len());
    };
    assert_eq!(
        request.path(),
        "/v1/projects/example-project/locations/global/publishers/openai/v1/responses"
    );
    assert_eq!(
        request.header("authorization").as_deref(),
        Some("Bearer vertex-access-token")
    );
    assert_eq!(
        request
            .header("x-openai-internal-codex-responses-lite")
            .as_deref(),
        Some("true")
    );
    let body = request.body_json();
    assert_eq!(body["model"], model);
    assert_eq!(body["reasoning"]["context"], "all_turns");
    assert_eq!(body["parallel_tool_calls"], false);
    assert_eq!(body.get("tools"), None);
    assert_eq!(request.instructions_text(), "Vertex test instructions");
    assert_eq!(
        test.codex.multi_agent_version(),
        Some(MultiAgentVersion::V2)
    );
    let initial_declarations = request.inputs_of_type("additional_tools");
    let (initial_declaration, exec) = initial_declarations
        .iter()
        .find_map(|declaration| {
            responses::namespace_child_tool(declaration, "functions", "exec")
                .map(|exec| (declaration, exec))
        })
        .context("Vertex request should advertise functions.exec")?;
    let description = exec["description"].as_str().context("exec description")?;
    assert_eq!(exec["type"], "custom");
    assert!(description.contains("Bash("));
    assert!(description.contains("records__status("));
    assert!(!description.contains("records__lookup("));
    assert!(initial_declarations.iter().any(|declaration| {
        declaration["tools"]
            .as_array()
            .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == "collaboration"))
    }));
    assert!(initial_declarations.iter().all(|declaration| {
        responses::namespace_child_tool(declaration, "functions", "Bash").is_none()
            && responses::namespace_child_tool(declaration, "records", "status").is_none()
    }));

    let updated_declarations = updated_request.inputs_of_type("additional_tools");
    assert_eq!(
        updated_declarations.contains(initial_declaration),
        incremental_tools,
        "only incremental tools retain the original declaration after replacement"
    );
    let updated_exec = updated_declarations
        .iter()
        .rev()
        .find_map(|declaration| responses::namespace_child_tool(declaration, "functions", "exec"))
        .context("Vertex request should advertise the replacement functions.exec")?;
    let updated_description = updated_exec["description"]
        .as_str()
        .context("updated exec description")?;
    assert!(updated_description.contains("records__updated_status("));
    assert!(!updated_description.contains("records__status("));

    Ok(())
}

/// A `Bash` call from code mode that leaves the sandbox goes to the Luna reviewer on Vertex.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vertex_guardian_requests_use_luna() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    let response = responses::mount_sse_sequence(
        &server,
        vec![
            responses::sse(vec![
                responses::ev_response_created("parent-tool"),
                responses::ev_custom_tool_call_with_namespace(
                    "reviewed-tool",
                    "functions",
                    "exec",
                    r#"text(await tools.Bash({command: "true", dangerouslyDisableSandbox: true, description: "test"}));"#,
                ),
                responses::ev_completed("parent-tool"),
            ]),
            responses::sse(vec![
                responses::ev_response_created("guardian-review"),
                responses::ev_assistant_message("guardian", r#"{"outcome":"deny"}"#),
                responses::ev_completed("guardian-review"),
            ]),
            responses::sse(vec![responses::ev_completed("parent-complete")]),
        ],
    )
    .await;
    let auth_fixture = ProviderAuthCommandFixture::fixed_token("vertex-access-token")?;
    let mut provider = ModelProviderInfo::create_gcp_provider();
    provider.base_url = Some(format!("{}/v1", server.uri()));
    provider.auth = Some(auth_fixture.auth());
    let test = test_codex()
        .with_model("gpt-6.1-sol")
        .with_config(move |config| {
            claude_tools_on(config);
            config.model_provider_id = GCP_PROVIDER_ID.to_string();
            config.model_provider = provider;
            config.permissions.approval_policy = Constrained::allow_any(AskForApproval::OnRequest);
            config.approvals_reviewer = ApprovalsReviewer::AutoReview;
        })
        .build_with_auto_env(&server)
        .await?;

    // The model picker does not depend on the tool set: upstream's test snapshots it.

    test.submit_text_turn("run a command").await?;

    let requests = response.requests();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.body_json()["model"].clone())
            .collect::<Vec<_>>(),
        vec![
            json!("gpt-6.1-sol"),
            json!("gpt-6-luna"),
            json!("gpt-6.1-sol")
        ]
    );
    let guardian_request = &requests[1];
    assert_eq!(guardian_request.path(), "/v1/responses");
    assert_eq!(
        guardian_request.header("authorization").as_deref(),
        Some("Bearer vertex-access-token")
    );

    Ok(())
}
