// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use codex_claude_compat::tools::bash;
use codex_tools::ToolName;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::BashArgs;
use super::BashHandler;
use super::BashRun;
use super::exec_command_arguments;
use crate::function_tool::FunctionCallError;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context;
use crate::tools::claude::rejected;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::handlers::ExecCommandHandlerOptions;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;

fn args(arguments: Value) -> BashArgs {
    BashArgs::parse(arguments).unwrap_or_else(|err| panic!("invalid Bash arguments: {err}"))
}

fn handler(options: ExecCommandHandlerOptions) -> BashHandler {
    BashHandler::new(
        options,
        /*unified_exec*/ true,
        bash::BashLimits::default(),
        bash::GitInstructions::default(),
    )
}

fn parameters(handler: &BashHandler) -> Vec<String> {
    let spec = serde_json::to_value(handler.spec()).expect("tool spec should serialize");
    spec["parameters"]["properties"]
        .as_object()
        .expect("properties")
        .keys()
        .cloned()
        .collect()
}

/// The output budget `Bash` gives the exec runtime without `BASH_MAX_OUTPUT_LENGTH`.
fn default_max_output_tokens() -> usize {
    crate::unified_exec::resolve_max_tokens(/*max_tokens*/ None)
}

async fn invocation(arguments: Value) -> ToolInvocation {
    let (session, turn) = make_session_and_context().await;
    let turn = Arc::new(turn);
    ToolInvocation {
        session: Arc::new(session),
        step_context: StepContext::for_test(Arc::clone(&turn)),
        turn,
        cancellation_token: tokio_util::sync::CancellationToken::new(),
        tracker: Arc::new(tokio::sync::Mutex::new(
            crate::turn_diff_tracker::TurnDiffTracker::new(),
        )),
        call_id: "call-bash".into(),
        tool_name: ToolName::plain("Bash"),
        source: crate::tools::context::ToolCallSource::Direct,
        payload: ToolPayload::Function {
            arguments: arguments.to_string(),
        },
        native_call: None,
        environments: Default::default(),
    }
}

#[test]
fn an_interactive_call_runs_in_a_terminal_and_returns_at_once() {
    assert_eq!(
        exec_command_arguments(
            &args(json!({ "command": "python3", "interactive": true })),
            BashRun::Interactive,
            /*workdir*/ None,
            &bash::BashLimits::default(),
        ),
        json!({
            "cmd": "python3",
            "max_output_tokens": default_max_output_tokens(),
            "yield_time_ms": 1_000,
            "tty": true,
        })
    );
    // No other run asks for a terminal.
    for run in [BashRun::Foreground, BashRun::Background] {
        let arguments = exec_command_arguments(
            &args(json!({ "command": "ls" })),
            run,
            /*workdir*/ None,
            &bash::BashLimits::default(),
        );
        assert_eq!(arguments.get("tty"), None, "{run:?}");
    }
}

#[test]
fn a_proposed_rule_and_a_request_for_access_reach_the_exec_runtime() {
    assert_eq!(
        exec_command_arguments(
            &args(json!({
                "command": "git pull --rebase",
                "description": "Update the branch",
                "dangerouslyDisableSandbox": true,
                "prefix_rule": ["git", "pull"],
            })),
            BashRun::Foreground,
            /*workdir*/ None,
            &bash::BashLimits::default(),
        ),
        json!({
            "cmd": "git pull --rebase",
            "max_output_tokens": default_max_output_tokens(),
            "timeout_ms": 120_000,
            "sandbox_permissions": "require_escalated",
            "justification": "Update the branch",
            "prefix_rule": ["git", "pull"],
        })
    );
    assert_eq!(
        exec_command_arguments(
            &args(json!({
                "command": "curl https://example.com -o out/page.html",
                "description": "Fetch the page",
                "additional_permissions": {
                    "network": { "enabled": true },
                    "file_system": { "write": ["out"] },
                },
            })),
            BashRun::Foreground,
            /*workdir*/ None,
            &bash::BashLimits::default(),
        ),
        json!({
            "cmd": "curl https://example.com -o out/page.html",
            "max_output_tokens": default_max_output_tokens(),
            "timeout_ms": 120_000,
            "sandbox_permissions": "with_additional_permissions",
            "additional_permissions": {
                "network": { "enabled": true },
                "file_system": { "write": ["out"] },
            },
            "justification": "Fetch the page",
        })
    );
}

#[test]
fn optional_parameters_are_offered_only_where_the_turn_can_use_them() {
    let plain = parameters(&handler(ExecCommandHandlerOptions::default()));
    assert!(plain.iter().any(|name| name == "prefix_rule"), "{plain:?}");
    for absent in ["interactive", "additional_permissions", "environment_id"] {
        assert!(plain.iter().all(|name| name != absent), "{plain:?}");
    }

    let terminal = handler(ExecCommandHandlerOptions {
        allow_tty: true,
        ..Default::default()
    });
    assert!(
        parameters(&terminal)
            .iter()
            .any(|name| name == "interactive")
    );
    assert!(terminal.description().contains("`interactive` parameter"));
    assert!(
        !handler(ExecCommandHandlerOptions::default())
            .description()
            .contains("`interactive`")
    );

    // A terminal is of no use where no command keeps running for `write_stdin` to type into.
    let without_unified_exec = BashHandler::new(
        ExecCommandHandlerOptions {
            allow_tty: true,
            ..Default::default()
        },
        /*unified_exec*/ false,
        bash::BashLimits::default(),
        bash::GitInstructions::default(),
    );
    assert!(
        parameters(&without_unified_exec)
            .iter()
            .all(|name| name != "interactive")
    );

    let permissions = parameters(&handler(ExecCommandHandlerOptions {
        exec_permission_approvals_enabled: true,
        ..Default::default()
    }));
    assert!(
        permissions
            .iter()
            .any(|name| name == "additional_permissions"),
        "{permissions:?}"
    );

    // `environment_id` where `exec_command` takes it, described as `exec_command` describes it.
    let selector = handler(ExecCommandHandlerOptions {
        environment_id_description: Some("Where the command runs."),
        ..Default::default()
    });
    let spec = serde_json::to_value(selector.spec()).expect("tool spec should serialize");
    assert_eq!(
        spec["parameters"]["properties"]["environment_id"]["description"],
        json!("Where the command runs.")
    );
}

#[test]
fn the_description_carries_the_windows_guidance_of_exec_command() {
    let windows = handler(ExecCommandHandlerOptions {
        include_windows_shell_guidance: true,
        ..Default::default()
    });
    let codex_tools::ToolSpec::Function(exec_command) =
        crate::tools::handlers::shell_spec::create_exec_command_tool(ExecCommandHandlerOptions {
            include_windows_shell_guidance: true,
            ..Default::default()
        })
    else {
        panic!("exec_command is a function tool");
    };
    let (_, guidance) = exec_command
        .description
        .split_once("\n\n")
        .expect("exec_command's guidance");
    assert!(windows.description().ends_with(guidance));
    assert!(windows.description().contains("Windows safety rules:"));
    assert!(
        !handler(ExecCommandHandlerOptions::default())
            .description()
            .contains("Windows safety rules:")
    );
}

#[tokio::test]
async fn a_hook_s_rewrite_is_taken_only_when_bash_can_run_it() {
    let handler = handler(ExecCommandHandlerOptions::default());
    let call = invocation(json!({ "command": "ls" })).await;
    let primary = call
        .step_context
        .environments
        .resolve_env(/*target*/ None)
        .expect("the only environment")
        .selection
        .environment_id
        .clone();

    let Err(FunctionCallError::RespondToModel(message)) =
        handler.with_updated_hook_input(&call, json!({ "command": 123 }))
    else {
        panic!("a command that is not a string is refused");
    };
    assert!(
        message.contains("The parameter `command` type is expected as `string`"),
        "{message}"
    );

    let Err(error) = handler.with_updated_hook_input(
        &call,
        json!({ "command": "ls", "environment_id": "elsewhere" }),
    ) else {
        panic!("a hook cannot move the call to another environment");
    };
    assert_eq!(
        error,
        FunctionCallError::RespondToModel(
            "PreToolUse hook cannot change the tool environment (environment_id)".to_string()
        )
    );

    for rewritten in [
        json!({ "command": "pwd", "timeout": 5_000 }),
        json!({ "command": "pwd", "environment_id": primary }),
    ] {
        let Ok(updated) = handler.with_updated_hook_input(&call, rewritten.clone()) else {
            panic!("{rewritten} is taken");
        };
        assert_eq!(
            updated,
            ToolPayload::Function {
                arguments: rewritten.to_string(),
            }
        );
    }
}

#[tokio::test]
async fn a_rewrite_of_a_call_in_the_only_environment_does_not_name_it() {
    let handler = handler(ExecCommandHandlerOptions::default());
    let mut call = invocation(json!({ "command": "ls" })).await;
    // The registry selects the turn's only environment before the hooks run.
    call.environments = handler
        .environments_for_input(&call)
        .expect("the only environment");
    assert!(call.environments.single_id().is_some());
    let Ok(updated) = handler.with_updated_hook_input(&call, json!({ "command": "pwd" })) else {
        panic!("the rewrite is taken");
    };
    assert_eq!(
        updated,
        ToolPayload::Function {
            arguments: json!({ "command": "pwd" }).to_string(),
        }
    );
}

#[tokio::test]
async fn hooks_before_a_command_get_the_directory_it_runs_in() {
    let handler = handler(ExecCommandHandlerOptions::default());
    let call = invocation(json!({ "command": "ls" })).await;
    let project = call
        .step_context
        .environments
        .resolve_env(/*target*/ None)
        .expect("the only environment")
        .cwd()
        .clone();
    assert_eq!(handler.pre_tool_use_cwd(&call), Ok(Some(project)));
}

#[tokio::test]
async fn a_call_asks_only_for_what_the_turn_offers() {
    let without_terminal = handler(ExecCommandHandlerOptions::default());
    let call = invocation(json!({ "command": "python3", "interactive": true })).await;
    assert_eq!(
        without_terminal.handle_call(call).await.err(),
        Some(rejected(bash::INTERACTIVE_UNAVAILABLE_MESSAGE))
    );

    let call = invocation(json!({
        "command": "curl https://example.com",
        "dangerouslyDisableSandbox": true,
        "additional_permissions": { "network": { "enabled": true } },
    }))
    .await;
    assert_eq!(
        without_terminal.handle_call(call).await.err(),
        Some(rejected(bash::SANDBOX_REQUESTS_CONFLICT_MESSAGE))
    );
}

#[tokio::test]
async fn the_exec_call_is_worked_out_for_review_without_running_the_command() {
    let handler = handler(ExecCommandHandlerOptions::default());
    let call = invocation(json!({
        "command": "rm -rf build",
        "description": "Remove the build directory",
        "dangerouslyDisableSandbox": true,
        "prefix_rule": ["rm", "-rf"],
    }))
    .await;
    let Ok(Some(ToolPayload::Function { arguments })) = handler.delegated_payload(&call).await
    else {
        panic!("Bash hands exec_command function arguments");
    };
    let arguments: Value = serde_json::from_str(&arguments).expect("arguments are JSON");
    assert_eq!(arguments["cmd"], json!("rm -rf build"));
    assert_eq!(arguments["sandbox_permissions"], json!("require_escalated"));
    assert_eq!(
        arguments["justification"],
        json!("Remove the build directory")
    );
    assert_eq!(arguments["prefix_rule"], json!(["rm", "-rf"]));
    // The arguments are those the call itself runs with.
    let args = handler.parse_call(&call).expect("input");
    let exec_call = handler.exec_call(&call, &args).expect("exec call");
    assert_eq!(
        exec_call.payload,
        ToolPayload::Function {
            arguments: arguments.to_string(),
        }
    );
    // Nothing was asked of the exec runtime for the call.
    assert!(!super::take_zsh_prelude(&call.session, &call.call_id));
    assert!(crate::tools::claude::take_cwd_report(&call.session, &call.call_id).is_none());

    // What the call itself refuses has no payload.
    let call = invocation(json!({ "command": "python3", "interactive": true })).await;
    assert_eq!(
        handler.delegated_payload(&call).await.err(),
        Some(rejected(bash::INTERACTIVE_UNAVAILABLE_MESSAGE))
    );
}

#[test]
fn a_command_that_cannot_start_is_reported_under_bash() {
    assert_eq!(
        super::named_as_bash(FunctionCallError::RespondToModel(
            "exec_command failed: CreateProcess { message: \"Rejected\" }".to_string()
        )),
        FunctionCallError::RespondToModel(
            "Bash failed: CreateProcess { message: \"Rejected\" }".to_string()
        )
    );
    assert_eq!(
        super::named_as_bash(FunctionCallError::RespondToModel("Exit code 1".to_string())),
        FunctionCallError::RespondToModel("Exit code 1".to_string())
    );
}

#[test]
fn a_script_reads_all_of_the_output_unless_bash_max_output_length_is_set() {
    let tool_response = json!({ "stdout": "x…9 tokens truncated…x", "stderr": "" });
    let whole = "x".repeat(50);
    assert_eq!(
        super::script_result(
            &tool_response,
            Some(&whole),
            Some(0),
            &bash::BashLimits::default()
        ),
        json!({ "stdout": whole, "stderr": "", "exit_code": 0 })
    );
    let limited = bash::BashLimits {
        max_output_length: Some(10),
        ..Default::default()
    };
    assert_eq!(
        super::script_result(&tool_response, Some(&whole), None, &limited),
        tool_response
    );
}
