// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `asyncRewake` handlers, and handlers that move themselves to the background by printing
//! `{"async": true}` as their first line, as Claude Code runs them.

use super::*;
use crate::AsyncRewake;
use crate::ClaudeHookSettings;
use crate::engine::command_runner::run_command;
use codex_protocol::protocol::HookCompletedEvent;
use pretty_assertions::assert_eq;
use serde_json::json;
use tempfile::TempDir;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(30);

fn absolute(path: &Path) -> AbsolutePathBuf {
    AbsolutePathBuf::from_absolute_path_checked(path).expect("absolute path")
}

/// An engine reading the user's Claude Code settings written to `tmp`, and the receiver of
/// its background hooks' results.
fn claude_engine(
    tmp: &TempDir,
    hooks: serde_json::Value,
) -> (
    ClaudeHooksEngine,
    async_channel::Receiver<HookCompletedEvent>,
) {
    fs::create_dir_all(tmp.path().join("home/.claude")).expect("create");
    fs::create_dir_all(tmp.path().join("project")).expect("create");
    fs::write(
        tmp.path().join("home/.claude/settings.json"),
        json!({ "hooks": hooks }).to_string(),
    )
    .expect("write settings");
    let (result_sender, results) = async_channel::unbounded();
    let runtime = CommandHookRuntime::new(
        CommandShell {
            program: String::new(),
            args: Vec::new(),
        },
        Arc::new(std::env::vars_os().collect()),
        ThreadId::new(),
        result_sender,
    );
    let engine = ClaudeHooksEngine::from_config(
        &crate::HooksConfig {
            feature_enabled: true,
            claude_settings: Some(ClaudeHookSettings {
                user_dir: Some(absolute(&tmp.path().join("home/.claude"))),
                home_dir: Some(absolute(&tmp.path().join("home"))),
                project_dir: Some(absolute(&tmp.path().join("project"))),
                entrypoint: Some("cli".to_string()),
                plugins: Vec::new(),
            }),
            ..Default::default()
        },
        runtime,
        mcp_executor(),
    );
    (engine, results)
}

fn pre_tool_use(tmp: &TempDir) -> PreToolUseRequest {
    PreToolUseRequest {
        session_id: ThreadId::new(),
        turn_id: "turn".to_string(),
        subagent: None,
        cwd: absolute(tmp.path()),
        tool_cwd: None,
        transcript_path: None,
        model: "test".to_string(),
        permission_mode: "default".to_string(),
        tool_name: "Bash".to_string(),
        matcher_aliases: Vec::new(),
        tool_use_id: "call".to_string(),
        parent_tool_use_id: None,
        tool_target_is_remote: None,
        tool_input: json!({ "command": "cargo test" }),
        review_only: false,
    }
}

#[test]
fn async_rewake_runs_in_the_background_except_on_interrupt_and_session_end() {
    let tmp = TempDir::new().expect("temp dir");
    let rewake =
        || json!([{ "hooks": [{ "type": "command", "command": "true", "asyncRewake": true }] }]);
    let (engine, _results) = claude_engine(
        &tmp,
        json!({
            "PreToolUse": rewake(),
            "Interrupt": rewake(),
            "SessionEnd": rewake(),
            "Notification": rewake(),
        }),
    );

    let modes = engine
        .handlers
        .iter()
        .map(|handler| {
            (
                handler.event_name,
                handler.execution_mode(),
                handler.options.async_rewake,
            )
        })
        .collect::<Vec<_>>();
    assert!(modes.contains(&(HookEventName::PreToolUse, HookExecutionMode::Async, true)));
    assert!(modes.contains(&(HookEventName::Interrupt, HookExecutionMode::Sync, false)));
    assert!(modes.contains(&(HookEventName::SessionEnd, HookExecutionMode::Sync, false)));
    let notification = &engine.claude_only_handlers[0].handler;
    assert_eq!(notification.execution_mode(), HookExecutionMode::Async);
    assert!(notification.options.async_rewake);
}

#[tokio::test]
async fn async_rewake_exit_code_two_tells_the_model_and_blocks_nothing() {
    let tmp = TempDir::new().expect("temp dir");
    let (engine, _results) = claude_engine(
        &tmp,
        json!({
            "PreToolUse": [{ "matcher": "Bash", "hooks": [
                { "type": "command", "command": "exit 0", "asyncRewake": true },
                {
                    "type": "command",
                    "command": "sleep 0.3; echo 'tests failed' >&2; exit 2",
                    "asyncRewake": true
                },
                {
                    "type": "command",
                    "command": "sleep 0.3; echo 'lint failed'; exit 2",
                    "asyncRewake": true
                },
                // Without `asyncRewake`, a background hook's exit code 2 wakes nothing.
                {
                    "type": "command",
                    "command": "echo 'not told' >&2; exit 2",
                    "async": true
                },
            ]}],
        }),
    );
    let rewakes = engine.command_runtime.async_rewakes();

    let outcome = engine.run_pre_tool_use(pre_tool_use(&tmp)).await;
    assert!(!outcome.should_block, "a background hook cannot block");

    let mut told = Vec::new();
    for _ in 0..2 {
        told.push(
            timeout(WAIT, rewakes.recv())
                .await
                .expect("the hook should end")
                .expect("the runtime is alive"),
        );
    }
    told.sort_by(|a, b| a.output.cmp(&b.output));
    assert_eq!(
        told,
        vec![
            AsyncRewake {
                hook_name: "PreToolUse:Bash".to_string(),
                command: "sleep 0.3; echo 'lint failed'; exit 2".to_string(),
                output: "lint failed".to_string(),
                wake: true,
            },
            AsyncRewake {
                hook_name: "PreToolUse:Bash".to_string(),
                command: "sleep 0.3; echo 'tests failed' >&2; exit 2".to_string(),
                output: "tests failed".to_string(),
                wake: true,
            },
        ]
    );
    assert!(
        rewakes.try_recv().is_err(),
        "only exit code 2 wakes the model"
    );
}

/// A command handler of Claude Code's format for `PostToolUse`.
fn claude_handler(command: &str, timeout_sec: u64) -> ConfiguredHandler {
    ConfiguredHandler {
        include_workspace_roots: false,
        builtin: false,
        plugin_trust: None,
        event_name: HookEventName::PostToolUse,
        matcher: None,
        timeout_sec,
        status_message: None,
        on_failure: Default::default(),
        additional_context_limit: Default::default(),
        source_path: cwd().join("settings.json").into(),
        source: HookSource::User,
        display_order: 0,
        kind: ConfiguredHandlerKind::Command {
            command: command.to_string(),
            r#async: false,
            posix_sh: true,
            env: HashMap::new(),
        },
        options: Default::default(),
    }
}

fn posix_runtime() -> (
    CommandHookRuntime,
    async_channel::Receiver<HookCompletedEvent>,
) {
    let (result_sender, results) = async_channel::unbounded();
    let runtime = CommandHookRuntime::new(
        CommandShell {
            program: "/bin/sh".to_string(),
            args: vec!["-c".to_string()],
        },
        Arc::new(std::env::vars_os().collect()),
        ThreadId::new(),
        result_sender,
    );
    (runtime, results)
}

const LATER_OUTPUT: &str = r#"{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":"later context"},"systemMessage":"tests done"}"#;

#[tokio::test]
async fn async_first_line_moves_the_hook_to_the_background_without_a_time_limit() {
    let tmp = TempDir::new().expect("temp dir");
    let (runtime, results) = posix_runtime();
    // The hook runs past its 1-second limit once it is in the background.
    let command = format!(
        "printf '%s\\n' '{{\"async\": true}}'; sleep 2; echo 'progress'; echo '{LATER_OUTPUT}'"
    );
    let handler = claude_handler(&command, /*timeout_sec*/ 1);
    let input =
        json!({ "hook_event_name": "PostToolUse", "turn_id": "turn-1", "tool_use_id": "call-1" })
            .to_string();

    let started = std::time::Instant::now();
    let result = run_command(
        &runtime,
        &handler,
        &command,
        &HashMap::new(),
        &input,
        tmp.path(),
    )
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the event does not wait for the hook"
    );
    assert_eq!(
        (result.exit_code, result.stdout.as_str(), result.error),
        (Some(0), "", None),
        "the event sees a hook that ended without output"
    );

    let completed = timeout(WAIT, results.recv())
        .await
        .expect("the hook should end")
        .expect("the runtime is alive");
    assert_eq!(completed.turn_id.as_deref(), Some("turn-1"));
    assert_eq!(completed.run.status, HookRunStatus::Completed);
    assert!(
        completed.run.id.ends_with(":call-1"),
        "{}",
        completed.run.id
    );
    assert_eq!(
        completed.run.entries,
        vec![
            HookOutputEntry {
                kind: HookOutputEntryKind::Context,
                text: "tests done".to_string(),
            },
            HookOutputEntry {
                kind: HookOutputEntryKind::Context,
                text: "later context".to_string(),
            },
        ]
    );
    runtime.shutdown().await;
}

#[tokio::test]
async fn a_hook_that_ends_at_once_after_its_async_line_still_runs_in_the_background() {
    let tmp = TempDir::new().expect("temp dir");
    let (runtime, results) = posix_runtime();
    let command = format!("echo '{{\"async\":true}}'; echo '{LATER_OUTPUT}'");
    let handler = claude_handler(&command, /*timeout_sec*/ 10);

    let result = run_command(
        &runtime,
        &handler,
        &command,
        &HashMap::new(),
        "{}",
        tmp.path(),
    )
    .await;
    assert_eq!((result.exit_code, result.stdout.as_str()), (Some(0), ""));
    let completed = timeout(WAIT, results.recv())
        .await
        .expect("the hook should end")
        .expect("the runtime is alive");
    assert_eq!(completed.run.entries[1].text, "later context");
    runtime.shutdown().await;
}

#[tokio::test]
async fn other_first_lines_and_codex_handlers_keep_the_hook_in_the_foreground() {
    let tmp = TempDir::new().expect("temp dir");
    let (runtime, results) = posix_runtime();

    let command = r#"echo '{"async": false}'; echo second"#;
    let result = run_command(
        &runtime,
        &claude_handler(command, /*timeout_sec*/ 10),
        command,
        &HashMap::new(),
        "{}",
        tmp.path(),
    )
    .await;
    assert_eq!(result.stdout, "{\"async\": false}\nsecond\n");

    // Codex's own hooks have no such protocol: the line is their output.
    let command = r#"echo '{"async": true}'"#;
    let mut codex_handler = claude_handler(command, /*timeout_sec*/ 10);
    codex_handler.kind = ConfiguredHandlerKind::Command {
        command: command.to_string(),
        r#async: false,
        posix_sh: false,
        env: HashMap::new(),
    };
    let result = run_command(
        &runtime,
        &codex_handler,
        command,
        &HashMap::new(),
        "{}",
        tmp.path(),
    )
    .await;
    assert_eq!(result.stdout, "{\"async\": true}\n");
    assert!(results.try_recv().is_err(), "nothing ran in the background");
    runtime.shutdown().await;
}

#[tokio::test]
async fn a_hook_moved_to_the_background_that_fails_reports_its_error() {
    let tmp = TempDir::new().expect("temp dir");
    let (runtime, results) = posix_runtime();
    let command = r#"echo '{"async": true}'; sleep 0.2; echo 'broken' >&2; exit 3"#;

    let result = run_command(
        &runtime,
        &claude_handler(command, /*timeout_sec*/ 10),
        command,
        &HashMap::new(),
        "{}",
        tmp.path(),
    )
    .await;
    assert_eq!(result.exit_code, Some(0));
    let completed = timeout(WAIT, results.recv())
        .await
        .expect("the hook should end")
        .expect("the runtime is alive");
    assert_eq!(completed.run.status, HookRunStatus::Failed);
    assert_eq!(
        completed.run.entries,
        vec![HookOutputEntry {
            kind: HookOutputEntryKind::Error,
            text: "hook exited with code 3: broken".to_string(),
        }]
    );
    runtime.shutdown().await;
}

#[test]
fn rewakes_stop_waking_the_session_at_the_block_cap_until_the_user_sends_a_prompt() {
    let (result_sender, _results) = async_channel::unbounded();
    let runtime = CommandHookRuntime::new(
        CommandShell {
            program: "/bin/sh".to_string(),
            args: vec!["-c".to_string()],
        },
        Arc::new(vec![(crate::STOP_HOOK_BLOCK_CAP_ENV.into(), "2".into())]),
        ThreadId::new(),
        result_sender,
    );
    // A reconfigured runtime counts with the one it came from.
    let posix = runtime.with_posix_sh();
    let rewakes = runtime.async_rewakes();
    let notice = || AsyncRewake {
        hook_name: "Stop".to_string(),
        command: "./check.sh".to_string(),
        output: "still failing".to_string(),
        wake: true,
    };
    let mut wakes = Vec::new();
    runtime.send_async_rewake(notice());
    posix.send_async_rewake(notice());
    runtime.send_async_rewake(notice());
    runtime.send_async_rewake(notice());
    posix.reset_async_rewakes();
    runtime.send_async_rewake(notice());
    while let Ok(rewake) = rewakes.try_recv() {
        wakes.push(rewake.wake);
    }
    assert_eq!(wakes, vec![true, true, false, false, true]);
}

#[test]
fn a_block_cap_of_zero_lets_every_rewake_wake_the_session() {
    let (result_sender, _results) = async_channel::unbounded();
    let runtime = CommandHookRuntime::new(
        CommandShell {
            program: "/bin/sh".to_string(),
            args: vec!["-c".to_string()],
        },
        Arc::new(vec![(crate::STOP_HOOK_BLOCK_CAP_ENV.into(), "0".into())]),
        ThreadId::new(),
        result_sender,
    );
    let rewakes = runtime.async_rewakes();
    for _ in 0..20 {
        runtime.send_async_rewake(AsyncRewake {
            hook_name: "Stop".to_string(),
            command: "./check.sh".to_string(),
            output: "still failing".to_string(),
            wake: true,
        });
    }
    let mut woke = 0;
    while let Ok(rewake) = rewakes.try_recv() {
        assert!(rewake.wake);
        woke += 1;
    }
    assert_eq!(woke, 20);
}
