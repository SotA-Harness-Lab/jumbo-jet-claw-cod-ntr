// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use pretty_assertions::assert_eq;

/// `Agent` is offered by itself, with Claude Code's parameters, in place of `spawn_agent`.
fn assert_agent_tool_replaces_spawn_agent(plan: &ToolPlanProbe, namespace: &str) {
    plan.assert_visible_contains(&["Agent"]);
    plan.assert_registered_contains(&["Agent"]);
    plan.assert_registered_lacks(&[&ToolName::namespaced(namespace, "spawn_agent").to_string()]);
    for property in ["description", "prompt", "subagent_type", "model", "effort"] {
        assert!(
            has_parameter(plan.visible_spec("Agent"), property),
            "expected Agent to expose `{property}`"
        );
    }
}

/// A single external sandbox blocks Guardian v2's execution tools but not the deferred lookup.
#[tokio::test]
async fn reviewer_tool_policy_require_managed_secondary_environments() {
    core_test_support::skip_if_claude_compat_off!();
    let external = codex_protocol::models::PermissionProfile::External {
        network: codex_protocol::permissions::NetworkSandboxPolicy::Restricted,
    };
    for (secondary_profile, defer, expected_tools) in [
        (
            codex_protocol::models::PermissionProfile::workspace_write(),
            true,
            vec!["environment_info", "Bash", "write_stdin", "Read"],
        ),
        (external.clone(), true, vec!["environment_info"]),
        (external, false, Vec::new()),
        (
            codex_protocol::models::PermissionProfile::Disabled,
            false,
            Vec::new(),
        ),
    ] {
        let (mut session, mut turn) = make_session_and_context().await;
        session.tool_policy = Arc::new(codex_guardian_reviewer::reviewer_tool_policy());
        set_feature(&mut turn, Feature::ViewImage, /*enabled*/ true);
        set_feature(&mut turn, Feature::DeferEnvironmentContext, defer);
        let TurnEnvironmentState::Ready(primary) = turn
            .initial_environments
            .environments
            .first_mut()
            .expect("default environment")
        else {
            panic!("default environment should be ready");
        };
        primary.config_mut().permission_profile =
            codex_protocol::models::PermissionProfileSnapshot::legacy(
                codex_protocol::models::PermissionProfile::workspace_write(),
            );
        duplicate_default_environment(&mut turn);
        let secondary_workspace_root =
            codex_utils_path_uri::PathUri::from_abs_path(&turn.config.cwd.join("secondary"));
        let TurnEnvironmentState::Ready(secondary) = turn
            .initial_environments
            .environments
            .get_mut(1)
            .expect("secondary environment")
        else {
            panic!("secondary environment should be ready");
        };
        secondary.config_mut().workspace_roots = vec![secondary_workspace_root];
        secondary.config_mut().permission_profile =
            codex_protocol::models::PermissionProfileSnapshot::legacy(secondary_profile);
        let turn = Arc::new(turn);
        let step_context = StepContext::for_test(Arc::clone(&turn));

        let router = super::super::build_tool_router(
            &session,
            step_context.turn.as_ref(),
            &step_context.settings.model_info,
            &step_context.environments,
            &step_context.mcp,
            /*apps_enabled*/ false,
            &turn.extension_data,
            /*tool_suggest_candidates*/ None,
            session.dynamic_tools().await.as_ref(),
        )
        .expect("build internal Guardian tool router");

        assert_eq!(
            router
                .model_visible_specs()
                .iter()
                .map(codex_tools::ToolSpec::name)
                .collect::<Vec<_>>(),
            expected_tools
        );
    }
}

#[tokio::test]
async fn ask_user_question_tool_respects_request_user_input_config_gate() {
    core_test_support::skip_if_claude_compat_off!();
    let enabled = probe(|_| {}).await;
    enabled.assert_visible_contains(&["AskUserQuestion"]);
    enabled.assert_registered_contains(&["AskUserQuestion"]);
    enabled.assert_registered_lacks(&["request_user_input"]);
    assert_eq!(
        enabled.exposure("AskUserQuestion"),
        ToolExposure::DirectModelOnly
    );

    let disabled = probe(|turn| {
        update_config(turn, |config| {
            config.experimental_request_user_input_enabled = false;
        });
    })
    .await;
    let question = ToolName::namespaced("message_user", "request_user_input").to_string();
    disabled.assert_visible_lacks(&["AskUserQuestion", "request_user_input", "message_user"]);
    disabled.assert_registered_lacks(&["AskUserQuestion", "request_user_input", &question]);
}

#[tokio::test]
async fn ask_user_question_stays_direct_with_a_direct_only_namespace_and_search() {
    core_test_support::skip_if_claude_compat_off!();
    let plan = probe(|turn| {
        update_turn_settings_for_test(turn, |settings| {
            let model = Arc::make_mut(&mut settings.model_info);
            model.tool_mode = Some(ToolMode::Direct);
            model.supports_search_tool = true;
        });
        update_config(turn, |config| {
            config.code_mode.direct_only_tool_namespaces = vec!["message_user".to_string()];
        });
    })
    .await;
    plan.assert_visible_contains(&["AskUserQuestion"]);
    plan.assert_visible_lacks(&["message_user"]);
    assert_eq!(
        plan.exposure("AskUserQuestion"),
        ToolExposure::DirectModelOnly
    );
}

#[tokio::test]
async fn ask_user_question_stays_direct_in_code_mode_only() {
    core_test_support::skip_if_claude_compat_off!();
    let plan = probe(|turn| {
        set_features(turn, &[Feature::CodeMode, Feature::CodeModeOnly]);
        update_turn_settings_for_test(turn, |settings| {
            Arc::make_mut(&mut settings.model_info).supports_search_tool = true;
        });
    })
    .await;

    plan.assert_visible_contains(&[
        "AskUserQuestion",
        codex_code_mode::PUBLIC_TOOL_NAME,
        codex_code_mode::WAIT_TOOL_NAME,
    ]);
    plan.assert_registered_contains(&["AskUserQuestion"]);
    assert_eq!(
        plan.exposure("AskUserQuestion"),
        ToolExposure::DirectModelOnly
    );

    let ToolSpec::Freeform(exec) = plan.visible_spec(codex_code_mode::PUBLIC_TOOL_NAME) else {
        panic!("expected code mode exec tool");
    };
    assert!(!exec.description.contains("AskUserQuestion"));
}

#[tokio::test]
async fn shell_family_registers_bash_with_unified_exec_controls() {
    core_test_support::skip_if_claude_compat_off!();
    let plan = probe(|turn| {
        set_features(turn, &[Feature::ShellTool]);
        update_turn_settings_for_test(turn, |settings| {
            Arc::make_mut(&mut settings.model_info).shell_type = ConfigShellToolType::UnifiedExec;
        });
    })
    .await;

    plan.assert_visible_contains(&["Bash", "write_stdin"]);
    plan.assert_registered_contains(&["Bash", "write_stdin"]);
    plan.assert_registered_lacks(&["exec_command"]);
    // `has_terminal_controls` looks for `exec_command`; `Bash` starts the terminal process here.
    plan.assert_visible_contains(&["Bash", "write_stdin"]);
    assert!(has_parameter(
        plan.visible_spec("Bash"),
        "run_in_background"
    ));
}

#[tokio::test]
async fn bash_guidance_follows_executor_platform_and_fallbacks() {
    core_test_support::skip_if_claude_compat_off!();
    // WINDOWS-REMNANT
    let opposite_host_os = if cfg!(windows) { "linux" } else { "windows" };
    for (platform_os, multiple_environments, expect_windows_guidance) in [
        (Some("windows"), false, true),
        (Some("linux"), false, false),
        // WINDOWS-REMNANT
        (None, false, cfg!(windows)),
        // WINDOWS-REMNANT
        (Some(opposite_host_os), true, cfg!(windows)),
    ] {
        let plan = probe(|turn| {
            set_features(turn, &[Feature::ShellTool, Feature::UnifiedExec]);
            update_turn_settings_for_test(turn, |settings| {
                Arc::make_mut(&mut settings.model_info).shell_type =
                    ConfigShellToolType::UnifiedExec;
            });
            let TurnEnvironmentState::Ready(environment) = turn
                .initial_environments
                .environments
                .first_mut()
                .expect("default environment")
            else {
                panic!("default environment should be ready");
            };
            environment.executor_platform_os = platform_os.map(str::to_string);
            if multiple_environments {
                duplicate_default_environment(turn);
            }
        })
        .await;

        assert_eq!(
            has_windows_shell_guidance(plan.visible_spec("Bash")),
            expect_windows_guidance,
            "unexpected guidance for executor platform {platform_os:?} with multiple_environments={multiple_environments}"
        );
    }
}

#[test_case::test_case(false; "legacy context")]
#[test_case::test_case(true; "per-environment context")]
#[tokio::test]
async fn multiple_environments_keep_command_and_file_tools(per_environment: bool) {
    core_test_support::skip_if_claude_compat_off!();
    let configure = |turn: &mut TurnContext| {
        set_feature(turn, Feature::PerEnvironmentContext, per_environment);
        set_feature(turn, Feature::ShellTool, /*enabled*/ true);
        set_feature(turn, Feature::RequestPermissionsTool, /*enabled*/ true);
        update_turn_settings_for_test(turn, |settings| {
            let model = Arc::make_mut(&mut settings.model_info);
            model.supports_search_tool = false;
            model.apply_patch_tool_type = Some(ApplyPatchToolType::Freeform);
        });
    };
    let multiple_environments = probe(|turn| {
        duplicate_default_environment(turn);
        configure(turn);
    })
    .await;
    multiple_environments.assert_visible_contains(&[
        "Bash",
        "Edit",
        "Write",
        "Read",
        "permissions",
    ]);
    multiple_environments.assert_registered_lacks(&["exec_command", "apply_patch", "view_image"]);
    multiple_environments.assert_visible_contains(&["Bash", "write_stdin"]);

    // `request_permissions` stays Codex's and describes its selector as Codex's tools do.
    let plan = &multiple_environments;
    let ToolSpec::Namespace(namespace) = plan.visible_spec("permissions") else {
        panic!("expected the permissions namespace");
    };
    let [ResponsesApiNamespaceTool::Function(tool)] = namespace.tools.as_slice() else {
        panic!("expected one function in permissions");
    };
    assert_eq!(tool.name, "request_permissions");
    let field = tool
        .parameters
        .properties
        .as_ref()
        .unwrap()
        .get("environment_id");
    let expected_description = if per_environment {
        ENVIRONMENT_ID_DESCRIPTION
    } else {
        LEGACY_ENVIRONMENT_ID_DESCRIPTION
    };
    assert_eq!(
        field.and_then(|schema| schema.description.as_deref()),
        Some(expected_description)
    );
    assert!(
        !tool
            .parameters
            .required
            .as_ref()
            .unwrap()
            .contains(&"environment_id".to_string())
    );

    // The Claude tools that work in an environment let the model name it in a turn that has
    // several. With per-environment context `Bash` takes it in every turn, as `exec_command`
    // does; the file tools follow `apply_patch`, which takes it only in a turn with several.
    let single_environment = probe(configure).await;
    for name in [
        "Bash",
        "Read",
        "Write",
        "Edit",
        "NotebookEdit",
        "Glob",
        "Grep",
        "WebFetch",
    ] {
        assert!(
            has_parameter(multiple_environments.visible_spec(name), "environment_id"),
            "{name} should take `environment_id` in a turn with several environments"
        );
        assert_eq!(
            has_parameter(single_environment.visible_spec(name), "environment_id"),
            per_environment && name == "Bash",
            "{name} in a turn with one environment"
        );
    }
}

#[tokio::test]
async fn multi_agent_feature_selects_one_agent_tool_family() {
    core_test_support::skip_if_claude_compat_off!();
    let v1 = probe(|turn| {
        set_feature(turn, Feature::Collab, /*enabled*/ true);
        set_feature(turn, Feature::MultiAgentV2, /*enabled*/ false);
    })
    .await;
    v1.assert_visible_contains(&[MULTI_AGENT_V1_NAMESPACE]);
    assert!(v1.can_manage_children);
    v1.assert_visible_lacks(&[
        "spawn_agent",
        "send_input",
        "resume_agent",
        "wait_agent",
        "close_agent",
        "interrupt_agent",
        "send_message",
        "followup_task",
        "assign_task",
        "list_agents",
    ]);
    assert_eq!(
        v1.namespace_function_names(MULTI_AGENT_V1_NAMESPACE),
        &[
            "close_agent".to_string(),
            "resume_agent".to_string(),
            "send_input".to_string(),
            "wait_agent".to_string(),
        ]
    );
    assert_agent_tool_replaces_spawn_agent(&v1, MULTI_AGENT_V1_NAMESPACE);
    assert!(!has_parameter(v1.visible_spec("Agent"), "service_tier"));

    let v2 = probe(|turn| {
        set_feature(turn, Feature::MultiAgentV2, /*enabled*/ true);
    })
    .await;
    v2.assert_visible_contains(&[MULTI_AGENT_V2_NAMESPACE]);
    assert!(v2.can_manage_children);
    v2.assert_visible_lacks(&[
        "spawn_agent",
        "send_message",
        "followup_task",
        "wait_agent",
        "interrupt_agent",
        "list_agents",
        "send_input",
        "resume_agent",
        "assign_task",
        "close_agent",
    ]);
    assert_eq!(
        v2.namespace_function_names(MULTI_AGENT_V2_NAMESPACE),
        &[
            "followup_task".to_string(),
            "interrupt_agent".to_string(),
            "list_agents".to_string(),
            "send_message".to_string(),
            "wait_agent".to_string(),
        ]
    );
    assert_agent_tool_replaces_spawn_agent(&v2, MULTI_AGENT_V2_NAMESPACE);
    assert!(!has_parameter(v2.visible_spec("Agent"), "service_tier"));

    let direct_model_only = probe(|turn| {
        set_features(
            turn,
            &[
                Feature::CodeMode,
                Feature::CodeModeOnly,
                Feature::MultiAgentV2,
            ],
        );
        update_config(turn, |config| {
            config.multi_agent_v2.non_code_mode_only = true;
        });
    })
    .await;
    direct_model_only.assert_visible_contains(&[MULTI_AGENT_V2_NAMESPACE]);
    direct_model_only.assert_visible_lacks(&["spawn_agent", "send_message", "wait_agent"]);
    assert_eq!(
        direct_model_only
            .exposure(&ToolName::namespaced(MULTI_AGENT_V2_NAMESPACE, "send_message").to_string()),
        ToolExposure::DirectModelOnly
    );
}

/// `TodoWrite`, which stands for `update_plan`, stays direct when code mode excludes the
/// `functions` namespace, as `request_permissions` does when it excludes `permissions`.
#[tokio::test]
async fn code_mode_excludes_configured_namespaces() {
    core_test_support::skip_if_claude_compat_off!();
    let plan = probe(|turn| {
        set_features(turn, &[Feature::CodeMode, Feature::RequestPermissionsTool]);
        update_turn_settings_for_test(turn, |settings| {
            Arc::make_mut(&mut settings.model_info).supports_search_tool = false;
        });
        update_config(turn, |config| {
            config.update_plan_enabled = true;
            config.code_mode.excluded_tool_namespaces =
                vec!["functions".to_string(), "permissions".to_string()];
        });
    })
    .await;

    plan.assert_visible_contains(&["TodoWrite", "permissions"]);
    plan.assert_registered_contains(&[
        "TodoWrite",
        &ToolName::namespaced("permissions", "request_permissions").to_string(),
    ]);
    assert_eq!(plan.exposure("TodoWrite"), ToolExposure::Direct);

    let ToolSpec::Freeform(exec) = plan.visible_spec(codex_code_mode::PUBLIC_TOOL_NAME) else {
        panic!("expected code mode exec tool");
    };
    assert!(!exec.description.contains("TodoWrite(args:"));
    assert!(!exec.description.contains("update_plan(args:"));
}

/// With an explicit Apps policy the Search MCP route replaces the native standalone search,
/// and with it `WebSearch`, which stands for that search under Claude Code's tool set.
#[tokio::test]
async fn search_mcp_respects_explicit_apps_policy() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    core_test_support::skip_if_no_network!(Ok(()));
    let server = core_test_support::responses::start_mock_server().await;
    let apps =
        core_test_support::apps_test_server::AppsTestServer::mount_search_mcp(&server, "web_run")
            .await?;
    let web_search = ToolName::plain(codex_claude_compat::tools::WEB_SEARCH);
    for (policy, expected_exposure) in [
        (None, None),
        (Some("enabled = false"), None),
        (Some("tools.web_run.enabled = false"), None),
        (Some("open_world_enabled = false"), None),
        (
            Some("open_world_enabled = false\ntools.web_run.enabled = true"),
            Some(ToolExposure::Direct),
        ),
        (
            Some(r#"omit_tools_from = ["direct", "code_mode"]"#),
            Some(ToolExposure::DeferredModelOnly),
        ),
    ] {
        let step = search_mcp_plan(&apps.chatgpt_base_url, ToolMode::Direct, |config| {
            config.mod_config.claude.tools = true;
            if let Some(policy) = policy {
                let connector = codex_api::SEARCH_MCP_CONNECTOR_ID;
                let layer = toml::from_str(&format!("[apps.{connector}]\n{policy}"))
                    .expect("valid Search app policy");
                config.config_layer_stack = config
                    .config_layer_stack
                    .clone()
                    .with_session_config(layer)
                    .expect("apply Search app policy");
            } else {
                config
                    .features
                    .disable(Feature::Apps)
                    .expect("disable Apps");
            }
        })
        .await?;
        let tool = registered_search_web_run(&step);
        assert!(
            policy.is_none() || tool.is_some(),
            "discovery for {policy:?}"
        );
        assert_eq!(
            tool.filter(|name| step.tool_router.exposes_tool(name))
                .and_then(|name| step.tool_router.tool_exposure_for_test(&name)),
            expected_exposure,
            "Search MCP exposure for {policy:?}"
        );
        if policy.is_none() {
            // The native standalone search is offered as `WebSearch`, which stands for it.
            assert!(step.tool_router.exposes_tool(&web_search));
        } else {
            assert_search_mcp_plan_has_no_native_search(&step);
            assert!(
                step.tool_router.registered_tool(&web_search).is_none(),
                "the tool that stands for the native standalone search must not register either"
            );
        }
    }
    Ok(())
}

/// Turns on Claude Code's tool set in the turn's configuration.
fn claude_tools_on(turn: &mut TurnContext) {
    update_config(turn, |config| config.mod_config.claude.tools = true);
}

/// A session and turn context with Claude Code's tool set on.
async fn make_session_and_context() -> (crate::session::session::Session, TurnContext) {
    let (session, mut turn) = super::make_session_and_context().await;
    claude_tools_on(&mut turn);
    (session, turn)
}

/// `super::probe` with Claude Code's tool set on.
async fn probe(configure_turn: impl FnOnce(&mut TurnContext)) -> ToolPlanProbe {
    super::probe(|turn| {
        claude_tools_on(turn);
        configure_turn(turn);
    })
    .await
}
