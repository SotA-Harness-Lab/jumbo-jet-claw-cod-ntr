// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_wine_exec;
use pretty_assertions::assert_eq;
use test_case::test_case;

// WINDOWS-REMNANT
#[cfg_attr(windows, ignore = "no Bash on Windows")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_mode_exec_without_nested_limit_preserves_result_variable_before_configured_history_truncation()
-> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    // TODO(anp): Remove after Wine exec returns complete nested-tool output to code mode.
    skip_if_wine_exec!(
        Ok(()),
        "only part of nested Bash stdout reaches the code-mode result"
    );
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    let (_test, second_mock) = run_code_mode_turn_with_model_and_config(
        &server,
        "use Bash from code mode",
        r#"// @exec: {"max_output_tokens": 20000}
const result = await tools.Bash({
  command: "printf '%50000s' '' | tr ' ' x"
});
const resultVariableWasTruncated = result.stdout.length !== 50000;
text(`Variable truncated: ${resultVariableWasTruncated ? "True" : "False"}. Variable: ${result.stdout}`);
"#,
        TOKEN_POLICY_TEST_MODEL,
        |config| {
            claude_tools_on(config);
            config.tool_output_token_limit = Some(50);
        },
    )
    .await?;

    let items = custom_tool_output_items(&second_mock.single_request(), "call-1");
    let output = text_item(&items, /*index*/ 1);
    // The 50-token override must shrink this 50,000-character value far below
    // what the default 10,000-token history cap would retain.
    assert!(
        output.len() < 1_000,
        "expected configured history cap to truncate the emitted value, got {} bytes",
        output.len()
    );
    assert_regex_match(
        r"^Variable truncated: False\. Variable: x+…\d+ tokens truncated…x+$",
        output,
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_mode_can_decode_mcp_resources_larger_than_the_model_output_limit() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    use serde_json::json;

    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    AppsTestServer::mount(&server).await?;
    let blob = BASE64_STANDARD.encode([0xab; 8_192]);
    Mock::given(method("POST"))
        .and(body_partial_json(json!({"method": "resources/read"})))
        .respond_with(move |request: &Request| {
            let body: Value = request.body_json().unwrap();
            ResponseTemplate::new(200).set_body_json(json!({
                "jsonrpc": "2.0",
                "id": body["id"],
                "result": {"contents": [{"uri": "file:///data", "blob": blob}]},
            }))
        })
        .with_priority(1)
        .mount(&server)
        .await;

    let url = format!("{}/api/codex/ps/mcp", server.uri());
    let code = r#"
const resource = await tools.ReadMcpResourceTool({ server: "files", uri: "file:///data" });
const read = typeof resource === "string" ? JSON.parse(resource) : resource;
text(read.contents[0].blobSavedTo);
"#;
    let (_, follow_up) =
        run_code_mode_turn_with_config(&server, "Read the binary resource", code, move |config| {
            claude_tools_on(config);
            config.tool_output_token_limit = Some(1_000);
            let files = serde_json::from_value(json!({"url": url})).unwrap();
            config
                .mcp_servers
                .set(HashMap::from([("files".to_string(), files)]))
                .unwrap();
        })
        .await?;
    // `ReadMcpResourceTool` saves a binary resource whole, as Claude Code does, however small
    // the output budget.
    let (output, _) = custom_tool_output_body_and_success(&follow_up.single_request(), "call-1");
    assert_eq!(std::fs::read(output.trim())?, vec![0xab; 8_192]);
    Ok(())
}

#[test_case("codex_app", "codex_app__hidden_dynamic_tool"; "named_namespace")]
#[test_case("functions", "hidden_dynamic_tool"; "functions_namespace")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_mode_search_normalizes_and_calls_deferred_dynamic_tools(
    namespace: &str,
    code_mode_name: &str,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_model_info_override("gpt-5.5", |model_info| {
            model_info.supports_search_tool = true;
            model_info.tool_mode = Some(ToolMode::CodeMode);
            let tools = model_info
                .model_messages
                .get_or_insert_default()
                .tools
                .get_or_insert_default();
            tools.indirect_description_prefixes = Some(
                serde_json::from_value(serde_json::json!({
                    "builtin_tool_namespaces": {"functions": "Builtin."}
                }))
                .unwrap(),
            );
            tools.functions_namespace_functions_description_prefixes =
                Some(std::collections::BTreeMap::from([(
                    "hidden-dynamic-tool".into(),
                    "Function guidance.".into(),
                )]));
        })
        .with_config(|config| {
            let _ = config.features.enable(Feature::CodeMode);
            let _ = config.features.enable(Feature::CodeModeToolSearch);
            config.code_mode.excluded_tool_namespaces = vec!["blocked".to_string()];
        });
    let base_test = builder.build_with_auto_env(&server).await?;
    let new_thread = base_test
        .thread_manager
        .start_thread(StartThreadOptions {
            dynamic_tools: vec![
                DynamicToolSpec::Namespace(DynamicToolNamespaceSpec {
                    name: "blocked".to_string(),
                    description: "Blocked hidden dynamic tools.".to_string(),
                    tools: vec![DynamicToolNamespaceTool::Function(
                        DynamicToolFunctionSpec {
                            output_schema: None,
                            name: "hidden-dynamic-tool".to_string(),
                            description: "A blocked hidden dynamic tool.".to_string(),
                            input_schema: serde_json::json!({ "type": "object" }),
                            defer_loading: true,
                        },
                    )],
                }),
                DynamicToolSpec::Namespace(DynamicToolNamespaceSpec {
                    name: namespace.to_string(),
                    description: "Codex app tools.".to_string(),
                    tools: vec![DynamicToolNamespaceTool::Function(
                        DynamicToolFunctionSpec {
                            output_schema: None,
                            name: "hidden-dynamic-tool".to_string(),
                            description: "A hidden dynamic tool.".to_string(),
                            input_schema: serde_json::json!({
                                    "type": "object",
                                    "properties": {
                                        "city": { "type": "string" }
                                    },
                                "required": ["city"],
                                "additionalProperties": false,
                            }),
                            defer_loading: true,
                        },
                    )],
                }),
            ],
            ..StartThreadOptions::new(base_test.config.clone())
        })
        .await?;
    let mut test = base_test;
    test.codex = new_thread.thread;
    test.session_configured = new_thread.session_configured;

    let code = r#"
const errors = [];
for (const args of [
  { query: " " }, { query: "hidden", limit: 0 },
]) {
  try { await tools.tool_search(args); } catch (error) { errors.push(String(error)); }
}
const { tools: matches } = await tools.tool_search({ query: "blocked hidden-dynamic-tool", limit: 1 });
const tool = matches[0];
const out = await tools[tool.name]({ city: "Paris" });
text(
  JSON.stringify({
    name: tool?.name ?? null,
    builtinLabel: ALL_TOOLS.find(t => t.name === "Read").description.startsWith("Builtin.\n\n"),
    dynamicLabel: ALL_TOOLS.find(t => t.name === tool.name).description.includes("Builtin."),
    searchLabel: tool.description.includes("Builtin."),
    description: tool?.description ?? null,
    out,
    recoveredFromInvalidArguments: errors.length === 2,
  })
);
"#;

    responses::mount_sse_once(
        &server,
        sse(vec![
            responses::ev_tool_search_call(
                "find",
                &serde_json::json!({"query": "hidden-dynamic-tool"}),
            ),
            ev_completed("search"),
        ]),
    )
    .await;
    let search_response = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_custom_tool_call("call-1", "exec", code),
            ev_completed("resp-1"),
        ]),
    )
    .await;

    let second_mock = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-2"),
        ]),
    )
    .await;

    let cwd = test.config.cwd.clone();
    let (sandbox_policy, permission_profile) =
        turn_permission_fields(PermissionProfile::Disabled, cwd.as_path());

    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "use exec to inspect and call hidden tools".into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                environments: Some(codex_protocol::protocol::TurnEnvironmentRequests::new(
                    cwd,
                    Vec::new(),
                )),
                approval_policy: Some(AskForApproval::Never),
                sandbox_policy: Some(sandbox_policy),
                permission_profile,
                collaboration_mode: Some(CollaborationMode {
                    mode: ModeKind::Default,
                    settings: Settings {
                        model: test.session_configured.model.clone(),
                        reasoning_effort: None,
                        developer_instructions: None,
                    },
                }),
                ..Default::default()
            }),
        )
        .await?;

    let turn_id = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::TurnStarted(event) => Some(event.turn_id.clone()),
        _ => None,
    })
    .await;
    let request = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::DynamicToolCallRequest(request) => Some(request.clone()),
        _ => None,
    })
    .await;
    assert_eq!(request.namespace.as_deref(), Some(namespace));
    assert_eq!(request.tool, "hidden-dynamic-tool");
    assert_eq!(request.arguments, serde_json::json!({ "city": "Paris" }));
    test.codex
        .submit(Op::DynamicToolResponse {
            id: request.call_id,
            response: DynamicToolResponse {
                content_items: vec![DynamicToolCallOutputContentItem::InputText {
                    text: "hidden-ok".to_string(),
                }],
                success: true,
            },
        })
        .await?;
    wait_for_event(&test.codex, |event| match event {
        EventMsg::TurnComplete(event) => event.turn_id == turn_id,
        _ => false,
    })
    .await;

    let req = second_mock.single_request();
    let (output, success) = custom_tool_output_body_and_success(&req, "call-1");
    assert_ne!(
        success,
        Some(false),
        "exec hidden dynamic tool call failed unexpectedly: {output}"
    );

    let parsed: Value = serde_json::from_str(
        &custom_tool_output_last_non_empty_text(&req, "call-1")
            .expect("exec hidden dynamic tool lookup should emit JSON"),
    )?;
    assert_eq!(
        parsed.get("name"),
        Some(&Value::String(code_mode_name.to_string()))
    );
    assert_eq!(
        parsed.get("out"),
        Some(&Value::String("hidden-ok".to_string()))
    );
    assert_eq!(parsed["recoveredFromInvalidArguments"], true);
    assert_eq!(parsed["builtinLabel"], false);
    assert_eq!(parsed["dynamicLabel"], false);
    assert_eq!(parsed["searchLabel"], false);
    let loaded = search_response.single_request().tool_search_output("find");
    let loaded = loaded["tools"]
        .as_array()
        .expect("loaded tools")
        .iter()
        .find(|tool| tool["name"] == namespace)
        .expect("loaded namespace");
    assert_eq!(
        loaded["description"],
        if namespace == "functions" {
            "Builtin.\n\nCodex app tools."
        } else {
            "Codex app tools."
        }
    );
    assert_eq!(
        loaded["tools"][0]["description"],
        if namespace == "functions" {
            "Function guidance.\n\nA hidden dynamic tool."
        } else {
            "A hidden dynamic tool."
        }
    );
    assert_eq!(
        parsed["description"]
            .as_str()
            .expect("tool description")
            .contains("Function guidance.\n\nA hidden dynamic tool."),
        namespace == "functions",
    );
    assert!(
        parsed
            .get("description")
            .and_then(Value::as_str)
            .is_some_and(|description| {
                description.contains("Codex app tools.")
                    && description.contains("A hidden dynamic tool.")
                    && description.contains("declare const tools:")
                    && description.contains(&format!("{code_mode_name}(args:"))
            })
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_mode_only_restricts_prompt_tools() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    let resp_mock = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-1"),
        ]),
    )
    .await;

    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_config(|config| {
            let _ = config.features.enable(Feature::CodeModeOnly);
        });
    let test = builder.build(&server).await?;
    test.submit_turn("list tools in code mode only").await?;

    let first_body = resp_mock.single_request().body_json();
    assert_eq!(
        tool_names(&first_body),
        vec![
            "exec".to_string(),
            "wait".to_string(),
            "AskUserQuestion".to_string(),
            "web_search".to_string()
        ]
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[test_case(false, None; "catalog_search")]
#[test_case(true, None; "ranked_search")]
#[test_case(true, Some(30_000); "ranked_search_expanded_schema")]
async fn code_mode_only_searches_and_calls_deferred_app_tools(
    ranked_search: bool,
    schema_max_bytes: Option<usize>,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    // Repeated refs keep the MCP schema small while its declaration exceeds the default budget.
    let properties = (0..8)
        .map(|index| {
            (
                format!("option{index}"),
                serde_json::json!({"$ref": "#/$defs/option"}),
            )
        })
        .chain(std::iter::once((
            "timezone".to_string(),
            serde_json::json!({"type": "string"}),
        )))
        .collect::<serde_json::Map<_, _>>();
    let input_schema = serde_json::json!({
        "type": "object",
        "properties": properties,
        "$defs": {"option": {"type": "object", "properties": {"term": {"type": "string", "description": format!("{}schema_budget_marker", "reference guidance ".repeat(120))}}}},
    });
    let tools = (0..100).map(|index| serde_json::json!({
        "name": format!("calendar_timezone_option_{index}"),
        "description": format!("Read timezone option {index}."),
        "annotations": {"readOnlyHint": true},
        "inputSchema": if index == 99 { input_schema.clone() } else { serde_json::json!({"type": "object"}) },
        "_meta": {"connector_id": "calendar", "connector_name": "Calendar", "connector_description": "Plan events and manage your calendar."},
    })).collect();
    let apps_server =
        AppsTestServer::mount_with_tools(&server, Arc::new(Mutex::new(tools))).await?;
    let originating_item_id = "ctc_code_mode_origin";
    let lookup = if ranked_search {
        r#"
const { tools: matches } = await tools.tool_search({
  query: "calendar_timezone_option_99", limit: 1,
});
const tool = matches[0];
"#
    } else {
        r#"
const tool = ALL_TOOLS.find(
  ({ name }) => name === "mcp__codex_apps__calendar_timezone_option_99"
);
"#
    };
    let call = r#"
if (!tool) {
  text(JSON.stringify({ found: false }));
} else {
  const result = await tools[tool.name]({ timezone: "UTC" });
  text(JSON.stringify({
    found: true,
    rankedSearchAvailable: typeof tools.tool_search === "function",
    name: tool.name,
    hasDeclaration: tool.description.includes("mcp__codex_apps__calendar_timezone_option_99(args:"),
    hasSchemaDescription: tool.description.includes("schema_budget_marker"),
    hasNamespacePrefix: tool.description.startsWith("Calendar search context.\n\n"),
    descriptionPrefix: tool.description.split("\n\nexec tool declaration:")[0],
    matchesCatalog: tool.description === ALL_TOOLS.find(({ name }) => name === tool.name)?.description,
    isError: Boolean(result.isError),
    text: result.content?.[0]?.text ?? "",
  }));
}
"#;
    let mut exec_call = ev_custom_tool_call(
        "call-1",
        "exec",
        &format!("const tool = load(\"deferredAppTool\");\n{call}"),
    );
    exec_call["item"]["id"] = serde_json::json!(originating_item_id);
    let resp_mock = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_custom_tool_call(
                "search-1",
                "exec",
                &format!("{lookup}\nstore(\"deferredAppTool\", tool ?? null);"),
            ),
            ev_completed("resp-1"),
        ]),
    )
    .await;
    let call_mock = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-2"),
            exec_call,
            ev_completed("resp-2"),
        ]),
    )
    .await;
    let follow_up_mock = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-3"),
        ]),
    )
    .await;

    let apps_base_url = apps_server.chatgpt_base_url.clone();
    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_auth(CodexAuth::create_dummy_chatgpt_auth_for_testing())
        .with_config(move |config| {
            config
                .features
                .enable(Feature::Apps)
                .expect("test config should allow feature update");
            config
                .features
                .enable(Feature::CodeMode)
                .expect("test config should allow feature update");
            config
                .features
                .enable(Feature::CodeModeOnly)
                .expect("test config should allow feature update");
            config.code_mode.tool_input_schema_max_bytes = schema_max_bytes;
            if ranked_search {
                config
                    .features
                    .enable(Feature::CodeModeToolSearch)
                    .expect("ranked Code Mode search should be enabled");
            }
            let mut model_catalog =
                bundled_models_response().expect("bundled models.json should parse");
            let model = model_catalog
                .models
                .iter_mut()
                .find(|model| model.slug == "gpt-5.5")
                .expect("gpt-5.5 exists in bundled models.json");
            config.chatgpt_base_url = apps_base_url;
            config.model = Some("gpt-5.5".to_string());
            model.supports_search_tool = true;
            model
                .model_messages
                .as_mut()
                .expect("model messages")
                .tools
                .get_or_insert_with(Default::default)
                .indirect_description_prefixes = Some(
                serde_json::from_value(serde_json::json!({
                    "mcp_servers": {"codex_apps": "  Calendar search context.  "},
                }))
                .expect("indirect namespace prefixes"),
            );
            config.model_catalog = Some(model_catalog);
        });
    let test = builder.build_with_auto_env(&server).await?;
    test.submit_turn("inspect tools in code mode only").await?;

    let first_body = resp_mock.single_request().body_json();
    assert_eq!(
        tool_names(&first_body),
        vec![
            "exec".to_string(),
            "wait".to_string(),
            "AskUserQuestion".to_string(),
            "web_search".to_string()
        ]
    );

    let exec_description = first_body
        .get("tools")
        .and_then(Value::as_array)
        .and_then(|tools| {
            tools.iter().find_map(|tool| {
                if tool
                    .get("name")
                    .or_else(|| tool.get("type"))
                    .and_then(Value::as_str)
                    == Some("exec")
                {
                    tool.get("description").and_then(Value::as_str)
                } else {
                    None
                }
            })
        })
        .expect("exec description should be present");
    assert!(exec_description.contains("filter `ALL_TOOLS` by `name` and `description`"));
    let has_ranked_search = exec_description.contains("await tools.tool_search(");
    assert_eq!(has_ranked_search, ranked_search);
    assert!(exec_description.contains("Shared MCP Types:"));
    assert!(!exec_description.contains("calendar_timezone_option_99"));

    let request = follow_up_mock.single_request();
    let (output, success) = custom_tool_output_body_and_success(&request, "call-1");
    assert_ne!(
        success,
        Some(false),
        "code_mode_only deferred app tool call failed unexpectedly: {output}"
    );
    let parsed: Value = serde_json::from_str(&output).unwrap_or_else(|error| {
        panic!("deferred app call-1 output was not JSON: {error}\n{output}")
    });
    assert_eq!(
        parsed,
        serde_json::json!({
            "found": true,
            "rankedSearchAvailable": ranked_search,
            "name": "mcp__codex_apps__calendar_timezone_option_99",
            "hasDeclaration": true,
            "hasSchemaDescription": schema_max_bytes.is_some(),
            "hasNamespacePrefix": true,
            "descriptionPrefix": "Calendar search context.\n\nRead timezone option 99.\n\nPlan events and manage your calendar.",
            "matchesCatalog": true,
            "isError": false,
            "text": "called calendar_timezone_option_99 for  at  with ",
        })
    );
    assert!(request.inputs_of_type("tool_search_output").is_empty());
    assert!(request.inputs_of_type("tool_search_call").is_empty());
    let call_body = call_mock.single_request().body_json();
    let apps_tool_calls = recorded_apps_tool_calls(&server).await;
    assert!(
        apps_tool_calls.iter().any(|call| {
            call.pointer("/params/_meta/itemId") == Some(&serde_json::json!(originating_item_id))
                && call.pointer("/params/_meta/sessionId")
                    == Some(&serde_json::json!(test.session_configured.session_id))
                && call.pointer("/params/_meta/windowId")
                    == Some(&call_body["client_metadata"]["x-codex-window-id"])
        }),
        "the nested MCP call should inherit its code cell's originating Responses item"
    );

    Ok(())
}

/// A background cell resumed on a later turn runs a `Bash` command that leaves the sandbox,
/// which stands for an escalated `exec_command`.
// WINDOWS-REMNANT
#[cfg_attr(windows, ignore = "no Bash on Windows")]
#[test_case(false; "wait_after_approval")]
#[test_case(true; "wait_during_approval")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_mode_background_keeps_running_on_later_turn(
    wait_during_approval: bool,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = responses::start_mock_server().await;
    let gate = Arc::new(BackgroundApprovalGate::default());
    let mut extensions = ExtensionRegistryBuilder::<Config>::new();
    extensions.tool_lifecycle_contributor(gate.clone());
    let mut builder = test_codex()
        .with_extensions(Arc::new(extensions.build()))
        .with_model("test-gpt-5.1-codex")
        .with_config(|config| {
            claude_tools_on(config);
            config.features.enable(Feature::CodeMode).unwrap();
            config.features.enable(Feature::CriticalPathTiming).unwrap();
        });
    let test = builder.build(&server).await?;
    let resumed_file = test.workspace_path("code-mode-yield-resumed.txt");
    let resumed_file_quoted = shlex::try_join([resumed_file.to_string_lossy().as_ref()])?;
    let write_file_command = format!("printf resumed > {resumed_file_quoted}");
    let wait_for_file_command =
        format!("while [ ! -f {resumed_file_quoted} ]; do sleep 0.01; done; printf ready");
    let code = format!(
        r#"
text("before yield");
yield_control();
await tools.test_sync_tool({{}});
await tools.Bash({{
    command: {write_file_command:?}, dangerouslyDisableSandbox: true,
    description: "write the resumed file",
}});
text("after yield");
"#
    );

    responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_custom_tool_call("call-1", "exec", &code),
            ev_completed("resp-1"),
        ]),
    )
    .await;
    let first_completion = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_assistant_message("msg-1", "exec yielded"),
            ev_completed("resp-2"),
        ]),
    )
    .await;

    let start = Instant::now();
    let (_, origin) = tokio::try_join!(
        test.submit_turn_with_approval_and_permission_profile(
            "start yielded exec",
            AskForApproval::OnRequest,
            PermissionProfile::read_only(),
        ),
        async {
            tokio::time::timeout(Duration::from_secs(20), gate.exec_started.notified()).await?;
            let timing = codex_core::test_support::observe_turn_timing(&test.codex)
                .await
                .expect("active originating turn");
            gate.release_exec.notify_one();
            Ok(timing)
        }
    )?;
    let yielded = Instant::now();
    let frozen = origin(start, yielded).expect("complete yielded exec");

    let first_request = first_completion.single_request();
    let first_items = custom_tool_output_items(&first_request, "call-1");
    assert_eq!(first_items.len(), 2);
    assert_regex_match(
        concat!(
            r"(?s)\A",
            r"Script running with cell ID \d+\nWall time \d+\.\d seconds\nOutput:\n\z"
        ),
        text_item(&first_items, /*index*/ 0),
    );
    assert_eq!(text_item(&first_items, /*index*/ 1), "before yield");

    // In the control the file must appear without a wait. This also proves the
    // command's approval has cleared before the model asks for the cell result.
    if !wait_during_approval {
        responses::mount_sse_once(
            &server,
            sse(vec![
                ev_response_created("resp-file"),
                core_test_support::claude_tools::ev_bash_call("check-file", &wait_for_file_command),
                ev_completed("resp-file"),
            ]),
        )
        .await;
    }
    let cell_id = extract_running_cell_id(text_item(&first_items, /*index*/ 0));
    let args = serde_json::json!({"cell_id": cell_id, "yield_time_ms": 30_000});
    let wait = responses::mount_function_call_agent_response(
        &server,
        "wait-cell",
        &args.to_string(),
        "wait",
    )
    .await;

    test.codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "wait for resumed file".to_string(),
            text_elements: Vec::new(),
        }]))
        .await?;
    let servicing_turn = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::TurnStarted(turn) => Some(turn.turn_id.clone()),
        _ => None,
    })
    .await;
    let approval = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::ExecApprovalRequest(request) => Some(request.clone()),
        _ => None,
    })
    .await;
    assert_ne!(approval.turn_id, servicing_turn);
    let servicing = codex_core::test_support::observe_turn_timing(&test.codex)
        .await
        .expect("active servicing turn");
    test.codex
        .submit(Op::ExecApproval {
            id: approval.effective_approval_id(),
            turn_id: Some(approval.turn_id),
            decision: ReviewDecision::Approved,
        })
        .await?;
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;

    if !wait_during_approval {
        let output = wait
            .function_call
            .single_request()
            .function_call_output_text("check-file")
            .expect("shell output");
        assert!(output.ends_with("ready"), "{output}");
    }
    let items = function_tool_output_items(&wait.completion.single_request(), "wait-cell");
    assert_eq!(text_item(&items, /*index*/ 1), "after yield");
    assert_eq!(
        servicing(yielded, Instant::now()).is_none(),
        wait_during_approval
    );
    assert_eq!(origin(start, yielded), Some(frozen));
    assert_eq!(fs::read_to_string(&resumed_file)?, "resumed");

    Ok(())
}
