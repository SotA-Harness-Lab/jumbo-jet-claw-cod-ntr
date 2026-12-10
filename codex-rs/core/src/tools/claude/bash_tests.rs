// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use codex_claude_compat::tools::bash;
use codex_tools::ToolName;
use codex_utils_output_truncation::TruncationPolicy;
use codex_utils_output_truncation::with_serialization_allowance;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::BashArgs;
use super::BashHandler;
use super::BashRun;
use super::ClientAttendance;
use super::exec_command_arguments;
use super::model_output;
use super::script_result;
use crate::function_tool::FunctionCallError;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context;
use crate::tools::claude::rejected;
use crate::tools::context::ExecCommandToolOutput;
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

/// What the exec runtime collected from a command that ended, for a model with `policy`.
fn collected(text: &str, policy: TruncationPolicy) -> ExecCommandToolOutput {
    ExecCommandToolOutput {
        event_call_id: "call-bash".to_string(),
        chunk_id: String::new(),
        wall_time: std::time::Duration::ZERO,
        raw_output: text.into(),
        truncation_policy: policy,
        max_output_tokens: None,
        process_id: None,
        exit_code: Some(0),
        original_token_count: None,
        hook_command: Some("seq 1 100000".to_string()),
        tool_cwd: None,
    }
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
        json!({ "cmd": "python3", "yield_time_ms": 1_000, "tty": true })
    );
    // No other run asks for a terminal.
    for run in [
        BashRun::Foreground,
        BashRun::ForegroundThenBackground,
        BashRun::Background,
    ] {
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
fn only_a_limit_from_the_environment_is_passed_to_the_exec_runtime() {
    let limits = bash::BashLimits {
        max_output_length: Some(30_001),
        ..Default::default()
    };
    assert_eq!(
        exec_command_arguments(
            &args(json!({ "command": "ls" })),
            BashRun::Foreground,
            Some("/w/project/sub"),
            &limits,
        ),
        json!({
            "cmd": "ls",
            "max_output_tokens": 7_501,
            "workdir": "/w/project/sub",
            "timeout_ms": 120_000,
        })
    );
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
    assert!(plain.iter().all(|name| name != "interactive"), "{plain:?}");
    assert!(
        plain.iter().all(|name| name != "additional_permissions"),
        "{plain:?}"
    );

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
}

#[test]
fn output_within_the_model_s_policy_is_left_as_it_is() {
    let output = collected("one\ntwo\n", TruncationPolicy::Bytes(1_000));
    assert_eq!(
        model_output(&output, &bash::BashLimits::default(), /*around*/ 0),
        ("one\ntwo\n".to_string(), None)
    );
}

#[test]
fn output_is_cut_to_the_model_s_policy_in_its_own_unit() {
    let long = "0123456789\n".repeat(1_000);
    let around = 100;

    // A policy in bytes cuts by characters and says so.
    let policy = TruncationPolicy::Bytes(1_000);
    let (text, history_limit) = model_output(
        &collected(&long, policy),
        &bash::BashLimits::default(),
        around,
    );
    assert!(
        text.starts_with("Warning: truncated output"),
        "{}",
        &text[..80]
    );
    assert!(text.contains("chars truncated"), "{text}");
    assert!(
        text.len() + around <= with_serialization_allowance(policy).byte_budget(),
        "{}",
        text.len()
    );
    assert_eq!(history_limit, None);

    // A policy in tokens stays within the history's budget too, with room for what `Bash`
    // writes around the output.
    let policy = TruncationPolicy::Tokens(500);
    let (text, history_limit) = model_output(
        &collected(&long, policy),
        &bash::BashLimits::default(),
        around,
    );
    assert!(
        text.starts_with("Warning: truncated output"),
        "{}",
        &text[..80]
    );
    assert!(
        text.len() + around <= with_serialization_allowance(policy).byte_budget(),
        "{}",
        text.len()
    );
    assert_eq!(history_limit, None);
}

#[test]
fn the_shell_tool_s_default_budget_holds_under_a_wider_policy() {
    let default_bytes =
        TruncationPolicy::Tokens(crate::unified_exec::resolve_max_tokens(None)).byte_budget();
    let long = "0123456789\n".repeat(default_bytes / 5);
    let policy = TruncationPolicy::Bytes(default_bytes * 4);
    let (text, history_limit) = model_output(
        &collected(&long, policy),
        &bash::BashLimits::default(),
        /*around*/ 0,
    );
    assert!(text.len() < long.len(), "{}", text.len());
    assert!(text.len() <= default_bytes + 1_024, "{}", text.len());
    assert_eq!(history_limit, None);
}

#[test]
fn a_limit_from_the_environment_stands_in_place_of_the_model_s_policy() {
    let long = "0123456789\n".repeat(1_000);
    let limits = bash::BashLimits {
        max_output_length: Some(4_000),
        ..Default::default()
    };
    let own = TruncationPolicy::Tokens(1_000);
    let expected_history = Some(with_serialization_allowance(own).token_budget());

    // A tighter policy of the model does not cut further, and the history is told the limit.
    let (text, history_limit) = model_output(
        &collected(&long, TruncationPolicy::Bytes(500)),
        &limits,
        /*around*/ 0,
    );
    assert!(text.len() > 3_000, "{}", text.len());
    assert!(
        text.len() <= with_serialization_allowance(own).byte_budget(),
        "{}",
        text.len()
    );
    assert_eq!(history_limit, expected_history);

    // A wider one does not show more.
    let (text, history_limit) = model_output(
        &collected(&long, TruncationPolicy::Bytes(1_000_000)),
        &limits,
        /*around*/ 0,
    );
    assert!(text.len() < long.len(), "{}", text.len());
    assert!(
        text.len() <= with_serialization_allowance(own).byte_budget(),
        "{}",
        text.len()
    );
    assert_eq!(history_limit, expected_history);
}

#[test]
fn a_script_gets_the_result_as_an_object_with_all_of_the_output() {
    let long = "0123456789\n".repeat(1_000);
    let mut output = collected(&format!("\n{long}\n"), TruncationPolicy::Bytes(500));
    output.exit_code = Some(3);
    let (limited, _) = model_output(&output, &bash::BashLimits::default(), /*around*/ 0);
    let tool_response = json!({
        "stdout": bash::strip_empty_lines(&limited),
        "stderr": "",
        "interrupted": false,
        "isImage": false,
    });
    assert_eq!(
        script_result(
            &tool_response,
            &output,
            &bash::BashLimits::default(),
            &limited
        ),
        json!({
            "stdout": long.trim_end(),
            "stderr": "",
            "interrupted": false,
            "isImage": false,
            "exit_code": 3,
        })
    );

    // `BASH_MAX_OUTPUT_LENGTH` limits what a script gets as it limits what the model reads.
    let limits = bash::BashLimits {
        max_output_length: Some(400),
        ..Default::default()
    };
    let (limited, _) = model_output(&output, &limits, /*around*/ 0);
    assert_eq!(
        script_result(&tool_response, &output, &limits, &limited)["stdout"],
        json!(bash::strip_empty_lines(&limited))
    );

    // A command that is still running has an id and no exit code.
    let mut running = collected("ready\n", TruncationPolicy::Bytes(500));
    running.exit_code = None;
    running.process_id = Some(1_000);
    let tool_response = json!({
        "stdout": "ready",
        "stderr": "",
        "interrupted": false,
        "isImage": false,
        "backgroundTaskId": "1000",
    });
    assert_eq!(
        script_result(
            &tool_response,
            &running,
            &bash::BashLimits::default(),
            "ready\n"
        ),
        tool_response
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
fn only_exec_and_programs_driving_the_app_server_are_unattended() {
    use codex_protocol::protocol::SessionSource;
    use codex_protocol::protocol::SubAgentSource;

    let attendance = |source: SessionSource| ClientAttendance::of(&source).0;
    assert_eq!(
        attendance(SessionSource::Exec),
        bash::Attendance::UnattendedTextPrompt
    );
    assert_eq!(attendance(SessionSource::Mcp), bash::Attendance::Unattended);
    for attended in [
        SessionSource::Cli,
        SessionSource::VSCode,
        SessionSource::Custom("thread_sample".to_string()),
        SessionSource::SubAgent(SubAgentSource::Review),
        SessionSource::Unknown,
    ] {
        assert_eq!(
            attendance(attended.clone()),
            bash::Attendance::Attended,
            "{attended:?}"
        );
    }
}
