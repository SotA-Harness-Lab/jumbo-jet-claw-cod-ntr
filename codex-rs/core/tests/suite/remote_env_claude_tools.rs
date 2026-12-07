// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call;
use core_test_support::claude_tools::ev_bash_call_with_args;
use core_test_support::claude_tools::ev_claude_tool_call;
use pretty_assertions::assert_eq;
use serde_json::json;
use test_case::test_case;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deferred_executor_updates_only_its_own_context_when_startup_completes() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server = start_mock_server().await;
    let apps = core_test_support::apps_test_server::AppsTestServer::mount(&server).await?;
    let mcp_url = format!("{}/api/codex/ps/mcp", apps.chatgpt_base_url);
    let response_mock = mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("warmup"),
                ev_assistant_message("warmup-message", "ready"),
                ev_completed("warmup"),
            ]),
            sse(vec![
                ev_response_created("before-promotion"),
                ev_bash_call("ambiguous-command", "echo wrong-executor"),
                ev_bash_call_with_args(
                    "unavailable-command",
                    &json!({"command": "echo wrong-executor", "environment_id": "remote"}),
                ),
                pause_question_call(
                    "pause-for-environment",
                    "Continue after the environment starts?",
                ),
                ev_completed("before-promotion"),
            ]),
            sse(vec![
                ev_response_created("after-promotion"),
                ev_assistant_message("after-promotion-message", "done"),
                ev_completed("after-promotion"),
            ]),
        ],
    )
    .await;
    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_exec_server_url(format!("ws://{}", listener.local_addr()?))
        .with_model_info_override("gpt-5.4", |model| model.supports_search_tool = false)
        .with_config(move |config| {
            config
                .mcp_servers
                .set(HashMap::from([(
                    "deferred".to_string(),
                    serde_json::from_value(json!({
                        "url": mcp_url,
                        "environment_id": REMOTE_ENVIRONMENT_ID,
                        "startup_timeout_sec": 60,
                    }))
                    .expect("MCP server config"),
                )]))
                .expect("set MCP server");
            config.project_doc_max_bytes = 0;
            config
                .features
                .enable(Feature::PerEnvironmentContext)
                .unwrap();
            assert!(config.features.enable(Feature::DeferredExecutor).is_ok());
            assert!(
                config
                    .features
                    .enable(Feature::DefaultModeRequestUserInput)
                    .is_ok()
            );
        });
    let test = builder.build_with_remote_and_local_env(&server).await?;
    let local_selection = local(test.config.cwd.clone());
    let remote_selection = TurnEnvironmentSelection {
        selected_capability_roots: Default::default(),
        environment_id: REMOTE_ENVIRONMENT_ID.to_string(),
        cwd: PathUri::from_abs_path(&test.config.cwd),
        workspace_roots: vec![PathUri::from_abs_path(&test.config.cwd)],
        config: EnvironmentConfigState::FromThread,
    };

    test.submit_turn_with_environments(
        "warm the local environment",
        Some(vec![local_selection.clone(), remote_selection.clone()]),
    )
    .await?;
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "wait for the remote environment".into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                environments: Some(TurnEnvironmentRequests::new(
                    test.config.cwd.clone(),
                    vec![
                        remote_selection.into_request(),
                        local_selection.into_request(),
                    ],
                )),
                ..Default::default()
            }),
        )
        .await?;
    let request = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::RequestUserInput(request) => Some(request.clone()),
        _ => None,
    })
    .await;

    let requests = response_mock.requests();
    let initial_context = requests[1]
        .message_input_texts("user")
        .into_iter()
        .rfind(|text| text.contains("<environment_context>"))
        .context("starting environment context")?;
    assert!(initial_context.contains("<environment id=\"local\">"));
    assert!(initial_context.contains("<environment id=\"remote\">"));
    assert!(initial_context.contains("<status>starting</status>"));
    assert!(
        requests[1]
            .tool_by_name("mcp__deferred", "calendar_list_events")
            .is_none()
    );

    let mut websocket = accept_initialized_exec_server(listener).await;
    // Forward MCP HTTP through the fake executor while keeping startup under test control.
    let http_client =
        codex_exec_server::Environment::create_for_tests(/*exec_server_url*/ None)?
            .get_http_client();
    let executor = tokio::spawn(async move {
        loop {
            let request = read_exec_server_json(&mut websocket).await;
            let Some(id) = request.get("id") else {
                continue;
            };
            let mut messages = Vec::new();
            if request["method"] == "http/request" {
                let params = serde_json::from_value(request["params"].clone()).unwrap();
                let mut response =
                    serde_json::to_value(http_client.http_request(params).await.unwrap()).unwrap();
                if request["params"]["streamResponse"] == true {
                    let body = response["bodyBase64"].take();
                    response["bodyBase64"] = json!("");
                    messages.push(json!({
                        "method": "http/request/bodyDelta",
                        "params": { "requestId": request["params"]["requestId"], "seq": 1,
                            "deltaBase64": body, "done": true }
                    }));
                }
                messages.insert(0, json!({ "id": id, "result": response }));
            } else if request["method"] == "environment/info" {
                messages.push(json!({ "id": id,
                    "result": { "shell": { "name": "zsh", "path": "/bin/zsh" } }
                }));
            } else {
                messages.push(
                    json!({ "id": id, "error": { "code": -32601, "message": "unsupported" } }),
                );
            }
            for message in messages {
                websocket
                    .send(Message::Text(message.to_string().into()))
                    .await
                    .unwrap();
            }
        }
    });
    core_test_support::wait_for_mcp_server(&test.codex, "deferred").await?;
    test.codex
        .submit(Op::UserInputAnswer {
            id: request.turn_id,
            response: pause_answer(),
        })
        .await?;
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;

    let requests = response_mock.requests();
    assert!(
        requests[2]
            .tool_by_name("mcp__deferred", "calendar_list_events")
            .is_some()
    );
    // `Bash` keeps `exec_command`'s environment selection and its errors.
    for (id, expected) in [
        (
            "ambiguous-command",
            "environment_id is required when multiple environments are selected.",
        ),
        (
            "unavailable-command",
            "Selected environment `remote` is unavailable.",
        ),
    ] {
        let (output, _) = requests[2]
            .function_call_output_content_and_success(id)
            .unwrap();
        assert_eq!(output.as_deref(), Some(expected));
    }
    let updated_context = requests[2]
        .message_input_texts("user")
        .into_iter()
        .rfind(|text| text.contains("<environment_context>"))
        .context("updated remote environment context")?;
    assert!(!updated_context.contains("<environment id=\"local\""));
    assert!(updated_context.contains("<environment id=\"remote\">"));
    assert!(updated_context.contains("<shell>zsh</shell>"));

    test.codex.ensure_rollout_materialized().await;
    test.codex.flush_rollout().await?;
    let rollout = fs::read_to_string(test.codex.rollout_path().context("rollout path")?)?;
    let world_state_patch = rollout
        .lines()
        .map(codex_rollout::parse_rollout_line)
        .collect::<serde_json::Result<Vec<_>>>()?
        .into_iter()
        .filter_map(|line| match line.item {
            RolloutItem::WorldState(item) if !item.full => Some(Value::Object(item.state)),
            _ => None,
        })
        .find(|patch| {
            patch.pointer("/environments/environments/remote/status") == Some(&json!("available"))
        })
        .context("environment readiness patch")?;
    assert_eq!(
        world_state_patch.pointer("/environments/environments/local"),
        None
    );

    executor.abort();
    let _ = executor.await;
    Ok(())
}

#[test_case(false; "v1")]
#[test_case(true; "v2")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deferred_executor_spawn_agent_inherits_ready_step_environments(
    multi_agent_v2: bool,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server = start_mock_server().await;
    let wait_call_id = "wait-for-spawn-environment";
    let spawn_call_id = "spawn-in-ready-environment";
    let message = "inspect the ready step environment";
    // Started in the background, so that the parent's turn goes on beside the child's.
    let spawn_arguments = json!({
        "description": "worker",
        "prompt": message,
        "run_in_background": true,
    });
    let response_mock = mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("resp-wait"),
                ev_function_call(
                    wait_call_id,
                    "wait_for_environment",
                    &json!({ "environment_id": REMOTE_ENVIRONMENT_ID }).to_string(),
                ),
                ev_completed("resp-wait"),
            ]),
            sse(vec![
                ev_response_created("resp-spawn"),
                ev_claude_tool_call(spawn_call_id, "Agent", &spawn_arguments),
                ev_completed("resp-spawn"),
            ]),
            sse(vec![
                ev_response_created("resp-done-1"),
                ev_assistant_message("msg-done-1", "done"),
                ev_completed("resp-done-1"),
            ]),
            sse(vec![
                ev_response_created("resp-done-2"),
                ev_assistant_message("msg-done-2", "done"),
                ev_completed("resp-done-2"),
            ]),
        ],
    )
    .await;
    // If the child finishes after the parent's last request, its completion
    // notification triggers one more parent request. Allow either ordering.
    mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-child-completion"),
            ev_assistant_message("msg-child-completion", "done"),
            ev_completed("resp-child-completion"),
        ]),
    )
    .await;
    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_exec_server_url(format!("ws://{}", listener.local_addr()?))
        .with_config(move |config| {
            config.project_doc_max_bytes = 0;
            config
                .permissions
                .set_permission_profile(PermissionProfile::workspace_write())
                .expect("thread should allow workspace writes");
            assert!(config.features.enable(Feature::DeferredExecutor).is_ok());
            assert!(config.features.enable(Feature::Collab).is_ok());
            if multi_agent_v2 {
                assert!(config.features.enable(Feature::MultiAgentV2).is_ok());
            } else {
                assert!(config.features.disable(Feature::MultiAgentV2).is_ok());
            }
        });
    let (attach_tx, attach_rx) = tokio::sync::oneshot::channel();
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
    let exec_server = tokio::spawn(serve_environment_with_agents_md(
        listener,
        "",
        attach_rx,
        shutdown_rx,
    ));
    let test = expect_startup(builder.build_with_remote_and_local_env(&server)).await;
    let owner_active_profile = ActivePermissionProfile::new("owner-read-only");
    let owner_profile_workspace_root = test.config.cwd.join("owner-profile-root");
    let remote_selection = TurnEnvironmentSelection {
        selected_capability_roots: Default::default(),
        environment_id: REMOTE_ENVIRONMENT_ID.to_string(),
        cwd: PathUri::from_abs_path(&test.config.cwd),
        workspace_roots: vec![PathUri::from_abs_path(&test.config.cwd)],
        config: EnvironmentConfigState::Ready(EnvironmentConfig {
            environment_hooks: Default::default(),
            allow_login_shell: test.config.permissions.allow_login_shell,
            workspace_roots: vec![PathUri::from_abs_path(&test.config.cwd)],
            permission_profile: PermissionProfileSnapshot::active_with_profile_workspace_roots(
                PermissionProfile::read_only(),
                owner_active_profile,
                vec![owner_profile_workspace_root.into()],
            ),
            shell_environment_policy: Default::default(),
            windows_sandbox_level: WindowsSandboxLevel::from_config(&test.config),
            windows_sandbox_type: test.config.permissions.windows_sandbox_type,
            use_legacy_landlock: test.config.features.use_legacy_landlock(),
            exec_policy: None,
            plugins: Default::default(),
            mcp_policy: None,
            network_policy: None,
            selected_capability_roots: Vec::new(),
        }),
    };
    let mut expected_environments = vec![remote_selection, local(test.config.cwd.clone())];
    let mut created_threads = test.thread_manager.subscribe_thread_created();

    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "spawn after the environment becomes ready".into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                environments: Some(TurnEnvironmentRequests::new(
                    test.config.cwd.clone(),
                    expected_environments
                        .clone()
                        .into_iter()
                        .map(TurnEnvironmentSelection::into_request)
                        .collect(),
                )),
                ..Default::default()
            }),
        )
        .await?;
    wait_for_response_request_count(&response_mock, /*expected_count*/ 1).await;
    attach_tx.send(()).expect("attach remote environment");
    // A subagent started by `Agent` is closed once it has finished: take hold of its thread
    // as soon as it exists.
    let child_thread_id = timeout(Duration::from_secs(30), created_threads.recv())
        .await
        .context("timed out waiting for the subagent thread")??;
    let child_thread = test.thread_manager.get_thread(child_thread_id).await?;
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;
    wait_for_response_request_count(&response_mock, /*expected_count*/ 4).await;
    expected_environments.sort_by(|a, b| a.environment_id.cmp(&b.environment_id));
    assert_eq!(
        child_thread.environment_selections().await,
        expected_environments
    );
    let child_snapshot = child_thread.config_snapshot().await;
    let parent_snapshot = test.codex.config_snapshot().await;
    assert_eq!(
        (
            child_snapshot.permission_profile,
            child_snapshot.active_permission_profile,
            child_snapshot.profile_workspace_roots,
        ),
        (
            parent_snapshot.permission_profile,
            parent_snapshot.active_permission_profile,
            parent_snapshot.profile_workspace_roots,
        )
    );
    assert!(
        response_mock.requests()[1]
            .function_call_output_content_and_success(wait_call_id)
            .is_some(),
        "the spawn request should follow the ready-environment step"
    );

    shutdown_tx
        .send(())
        .expect("stop remote environment server");
    exec_server.await?;

    Ok(())
}

/// An `AskUserQuestion` call that holds the turn until the test answers it.
fn pause_question_call(call_id: &str, question: &str) -> Value {
    ev_claude_tool_call(
        call_id,
        "AskUserQuestion",
        &json!({
            "questions": [{
                "question": question,
                "header": "Continue",
                "options": [{
                    "label": "Yes (Recommended)",
                    "description": "Continue the test."
                }, {
                    "label": "No",
                    "description": "Stop the test."
                }],
                "multiSelect": false
            }]
        }),
    )
}

/// The answer that lets a turn held by [`pause_question_call`] go on. `AskUserQuestion`
/// hands its questions to the question panel under ids of its own.
fn pause_answer() -> RequestUserInputResponse {
    RequestUserInputResponse {
        answers: HashMap::from([(
            "question_1".to_string(),
            RequestUserInputAnswer {
                answers: vec!["Yes (Recommended)".to_string()],
            },
        )]),
    }
}
