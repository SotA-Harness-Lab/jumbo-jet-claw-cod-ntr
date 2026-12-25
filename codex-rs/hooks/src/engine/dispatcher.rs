// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: run more of Claude Code's hooks;
// follow more of Claude Code's behaviour

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;

use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde_json::Map;
use serde_json::Value;

use codex_protocol::hooks::HOOK_TIMING_TARGET;
use codex_protocol::protocol::HookCompletedEvent;
use codex_protocol::protocol::HookEventName;
use codex_protocol::protocol::HookExecutionMode;
use codex_protocol::protocol::HookHandlerType;
use codex_protocol::protocol::HookOutputEntryKind;
use codex_protocol::protocol::HookRunStatus;
use codex_protocol::protocol::HookRunSummary;
use codex_protocol::protocol::HookScope;
use codex_protocol::protocol::HookSource;
use codex_utils_absolute_path::AbsolutePathBuf;

use super::ClaudeHooksEngine;
use super::CommandShell;
use super::ConfiguredHandler;
use super::ConfiguredHandlerKind;
use super::HandlerRunResult;
use super::HandlerSourcePath;
use super::HookMatcher;
use super::OnFailure;
use super::command_runner::run_command;
use super::mcp_runner::run_mcp_tool;
use crate::events::common::matches_matcher;

const SLOW_HOOK_MS: i64 = 2_000;

#[derive(Debug)]
pub(crate) struct ParsedHandler<T> {
    pub completed: HookCompletedEvent,
    pub data: T,
    pub completion_order: usize,
}

pub(crate) fn select_handlers(
    handlers: &[ConfiguredHandler],
    event_name: HookEventName,
    matcher_input: Option<&str>,
) -> Vec<ConfiguredHandler> {
    let matcher_inputs = matcher_input.into_iter().collect::<Vec<_>>();
    select_handlers_for_matcher_inputs(handlers, event_name, &matcher_inputs)
}

/// The handlers of a tool event for a call of the tool known by `matcher_inputs` with
/// `tool_input`, made in `cwd`: those whose matcher meets one of the names and whose `if`
/// condition, when they have one, covers the call.
pub(crate) fn select_handlers_for_tool(
    handlers: &[ConfiguredHandler],
    event_name: HookEventName,
    matcher_inputs: &[&str],
    tool_input: &Value,
    cwd: &Path,
) -> Vec<ConfiguredHandler> {
    select_matching_handlers(
        handlers,
        event_name,
        matcher_inputs,
        Some((tool_input, cwd)),
    )
}

/// The handlers of an event that is not a tool call. A handler with an `if` condition never
/// runs for one, as in Claude Code: there is no tool input to hold the condition against.
pub(crate) fn select_handlers_for_matcher_inputs(
    handlers: &[ConfiguredHandler],
    event_name: HookEventName,
    matcher_inputs: &[&str],
) -> Vec<ConfiguredHandler> {
    select_matching_handlers(
        handlers,
        event_name,
        matcher_inputs,
        /*tool_call*/ None,
    )
}

/// Whether the handler's `if` condition, when it has one, covers the tool call: its input
/// and the working directory it was made in.
pub(crate) fn condition_covers(
    handler: &ConfiguredHandler,
    matcher_inputs: &[&str],
    tool_call: Option<(&Value, &Path)>,
) -> bool {
    let Some(condition) = handler
        .matcher
        .as_ref()
        .and_then(|matcher| matcher.condition())
    else {
        return true;
    };
    tool_call.is_some_and(|(tool_input, cwd)| {
        codex_claude_compat::hook_condition_matches(condition, matcher_inputs, tool_input, cwd)
    })
}

fn select_matching_handlers(
    handlers: &[ConfiguredHandler],
    event_name: HookEventName,
    matcher_inputs: &[&str],
    tool_call: Option<(&Value, &Path)>,
) -> Vec<ConfiguredHandler> {
    let selected = matching_handlers(handlers, event_name, matcher_inputs)
        .filter(|handler| condition_covers(handler, matcher_inputs, tool_call))
        .cloned()
        .collect::<Vec<_>>();
    dedup_claude_handlers(selected)
}

/// The handlers whose event and matcher meet the call, before their `if` conditions are
/// held against it.
pub(crate) fn matching_handlers<'a>(
    handlers: &'a [ConfiguredHandler],
    event_name: HookEventName,
    matcher_inputs: &[&str],
) -> impl Iterator<Item = &'a ConfiguredHandler> {
    // Check each configured handler once, even when several compatibility names
    // match the same regex. A hook like `apply_patch|Write|Edit` should run a
    // single time for one tool call, not once per matching alias.
    handlers
        .iter()
        .filter(move |handler| handler.event_name == event_name)
        .filter(move |handler| match event_name {
            HookEventName::PreToolUse
            | HookEventName::PermissionRequest
            | HookEventName::PostToolUse
            | HookEventName::SessionStart
            | HookEventName::SessionEnd
            | HookEventName::SubagentStart
            | HookEventName::SubagentStop
            | HookEventName::PreCompact
            | HookEventName::PostCompact => {
                if matcher_inputs.is_empty() {
                    matches_matcher(handler.matcher.as_ref(), /*input*/ None)
                } else {
                    matcher_inputs
                        .iter()
                        .any(|input| matches_matcher(handler.matcher.as_ref(), Some(input)))
                }
            }
            HookEventName::PreModelRequest
            | HookEventName::PostModelRequest
            | HookEventName::UserPromptSubmit
            | HookEventName::Stop
            | HookEventName::Interrupt => true,
        })
}

/// Claude Code runs a hook once when several of its sources name the same one: the same
/// command (and `if`), the same prompt or the same URL, within the settings files and the
/// subagents' frontmatter, within one plugin or within one skill. The last of them is kept.
/// Codex's own hooks are left as they are.
fn dedup_claude_handlers(handlers: Vec<ConfiguredHandler>) -> Vec<ConfiguredHandler> {
    let key = |handler: &ConfiguredHandler| {
        let what = match &handler.kind {
            ConfiguredHandlerKind::Command {
                command,
                posix_sh: true,
                ..
            } => format!("command\0{command}"),
            ConfiguredHandlerKind::Judge {
                prompt, agentic, ..
            } => format!("judge\0{agentic}\0{prompt}"),
            ConfiguredHandlerKind::Http(hook) => format!("http\0{}", hook.url),
            ConfiguredHandlerKind::Command { .. } | ConfiguredHandlerKind::McpTool { .. } => {
                return None;
            }
        };
        let context = if handler.is_skill_scoped() {
            format!("skill\0{}", handler.source_path)
        } else {
            match handler.source {
                HookSource::Plugin => format!("{:?}", handler.source_path),
                _ => String::new(),
            }
        };
        let condition = handler
            .matcher
            .as_ref()
            .and_then(HookMatcher::condition)
            .unwrap_or_default();
        Some(format!("{context}\0{condition}\0{what}"))
    };
    let keys = handlers.iter().map(key).collect::<Vec<_>>();
    handlers
        .into_iter()
        .enumerate()
        .filter(|(index, _)| match &keys[*index] {
            Some(own) => !keys[index + 1..]
                .iter()
                .any(|later| later.as_ref() == Some(own)),
            None => true,
        })
        .map(|(_, handler)| handler)
        .collect()
}

pub(crate) fn running_summary(handler: &ConfiguredHandler) -> HookRunSummary {
    let source_path = match &handler.source_path {
        HandlerSourcePath::Local(path) => path.clone().into(),
        HandlerSourcePath::Environment {
            source_path: path, ..
        } => path.clone().into(),
        HandlerSourcePath::ExecutorScoped { .. } => {
            unreachable!("executor-scoped hooks do not produce public hook summaries")
        }
    };
    HookRunSummary {
        builtin: handler.builtin,
        id: handler.run_id(),
        event_name: handler.event_name,
        handler_type: handler.handler_type(),
        execution_mode: handler.execution_mode(),
        scope: scope_for_event(handler.event_name),
        source_path,
        source: handler.source,
        display_order: handler.display_order,
        status: HookRunStatus::Running,
        status_message: handler.status_message.clone(),
        started_at: chrono::Utc::now().timestamp(),
        completed_at: None,
        duration_ms: None,
        entries: Vec::new(),
    }
}

pub(crate) async fn execute_handlers<T: 'static>(
    engine: &ClaudeHooksEngine,
    handlers: Vec<ConfiguredHandler>,
    input: &Value,
    cwd: &Path,
    turn_id: Option<String>,
    parse: fn(&ConfiguredHandler, HandlerRunResult, Option<String>) -> ParsedHandler<T>,
) -> Vec<ParsedHandler<T>> {
    execute_handlers_with_metadata(
        engine, handlers, input, cwd, turn_id, /*metadata*/ None, parse,
    )
    .await
}

pub(crate) async fn execute_handlers_with_metadata<T: 'static>(
    engine: &ClaudeHooksEngine,
    handlers: Vec<ConfiguredHandler>,
    input: &Value,
    cwd: &Path,
    turn_id: Option<String>,
    metadata: Option<&Map<String, Value>>,
    parse: fn(&ConfiguredHandler, HandlerRunResult, Option<String>) -> ParsedHandler<T>,
) -> Vec<ParsedHandler<T>> {
    execute_handlers_with_progress(
        engine,
        handlers,
        input,
        cwd,
        turn_id,
        metadata,
        parse,
        |_| {},
    )
    .await
}

/// The most `prompt` and `agent` handlers of one event that run at once, as in Claude Code.
const MAX_CONCURRENT_JUDGES: usize = 12;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute_handlers_with_progress<T: 'static>(
    engine: &ClaudeHooksEngine,
    handlers: Vec<ConfiguredHandler>,
    input: &Value,
    cwd: &Path,
    turn_id: Option<String>,
    metadata: Option<&Map<String, Value>>,
    parse: impl Fn(&ConfiguredHandler, HandlerRunResult, Option<String>) -> ParsedHandler<T>
    + Copy
    + Send
    + Sync
    + 'static,
    mut on_completed: impl FnMut(&HookCompletedEvent) + Send,
) -> Vec<ParsedHandler<T>> {
    let mut executor_handlers = Vec::new();
    let mut pending = FuturesUnordered::new();
    // Claude Code runs at most this many `prompt` and `agent` handlers of an event at once;
    // the others start as running ones finish, and their time limits start then.
    let judges = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_JUDGES));
    for (configured_order, handler) in handlers.into_iter().enumerate() {
        if matches!(
            handler.source_path,
            HandlerSourcePath::ExecutorScoped { .. }
        ) {
            executor_handlers.push(handler);
            continue;
        }
        let event_input = handler.event_input(
            input,
            engine.command_runtime.environment_executor.as_deref(),
        );
        if handler.execution_mode() == HookExecutionMode::Async {
            engine.command_runtime.schedule_async_hook(
                engine.clone(),
                handler,
                event_input.into_owned(),
                cwd.to_path_buf(),
                turn_id.clone(),
                parse,
            );
            continue;
        }
        let turn_id = turn_id.clone();
        let judges = Arc::clone(&judges);
        pending.push(async move {
            let _judge_slot = match handler.kind {
                ConfiguredHandlerKind::Judge { .. } => judges.acquire_owned().await.ok(),
                _ => None,
            };
            let result =
                execute_handler(engine, &handler, &event_input, cwd, /*metadata*/ None).await;
            let exit_code = result.exit_code;
            let parsed = parse(&handler, result, turn_id);
            record_timing(
                engine,
                &parsed.completed.run,
                handler.timeout_sec,
                exit_code,
            );
            (configured_order, parsed)
        });
    }

    let mut completed = Vec::new();
    let mut completion_order = 0;
    let mut should_stop = false;
    let mut should_block = false;
    while let Some((configured_order, mut parsed)) = pending.next().await {
        should_stop |= parsed.completed.run.status == HookRunStatus::Stopped;
        should_block |= parsed.completed.run.status == HookRunStatus::Blocked;
        parsed.completion_order = completion_order;
        completion_order += 1;
        on_completed(&parsed.completed);
        completed.push((configured_order, parsed));
    }
    completed.sort_by_key(|(configured_order, _)| *configured_order);

    if should_stop || !should_block {
        for handler in executor_handlers {
            let task_engine = engine.clone();
            let event_input = handler
                .event_input(
                    input,
                    engine.command_runtime.environment_executor.as_deref(),
                )
                .into_owned();
            let cwd = cwd.to_path_buf();
            let metadata = metadata.cloned();
            engine.command_runtime.schedule_async_task(async move {
                let result = execute_handler(
                    &task_engine,
                    &handler,
                    &event_input,
                    &cwd,
                    metadata.as_ref(),
                )
                .await;
                if let Some(error) = result.error {
                    tracing::warn!(
                        source_path = %handler.source_path,
                        %error,
                        "executor-scoped hook failed"
                    );
                }
            });
        }
    }

    completed.into_iter().map(|(_, parsed)| parsed).collect()
}

fn record_timing(
    engine: &ClaudeHooksEngine,
    run: &HookRunSummary,
    timeout_sec: u64,
    exit_code: Option<i32>,
) {
    let Some(ms) = run.duration_ms else { return };
    // A hook's on_failure policy can turn a failure into a blocking decision.
    let failed = run.status == HookRunStatus::Failed
        || (run.status == HookRunStatus::Blocked
            && run
                .entries
                .iter()
                .any(|e| e.kind == HookOutputEntryKind::Error));
    if run.builtin || (ms < SLOW_HOOK_MS && !failed) {
        return;
    }
    // Discovery indexes entries by display order within this engine snapshot.
    let entry = engine.hook_entries.get(run.display_order as usize);
    tracing::info!(
        target: HOOK_TIMING_TARGET, parent: None,
        thread_id = %engine.command_runtime.thread_id,
        event = hook_event_name_label(run.event_name),
        source = hook_source_label(run.source),
        plugin = entry.and_then(timing_plugin).as_deref(),
        ms, timeout_sec, status = ?run.status, failed, exit_code,
        "hook_timing"
    );
}

pub(super) fn timing_plugin(entry: &super::HookListEntry) -> Option<String> {
    let id = codex_plugin::PluginId::parse(entry.plugin_id.as_deref()?).ok()?;
    (id.plugin_name.len() <= 64).then_some(id.plugin_name)
}

pub(crate) async fn execute_handler(
    engine: &ClaudeHooksEngine,
    handler: &ConfiguredHandler,
    event_input: &Value,
    cwd: &Path,
    metadata: Option<&Map<String, Value>>,
) -> HandlerRunResult {
    let result = execute_handler_once(engine, handler, event_input, cwd, metadata).await;
    send_async_rewake(engine, handler, event_input, &result);
    let result = apply_on_failure(handler, event_input, result);
    engine.scoped.after_run(handler, &result);
    result
}

/// An `asyncRewake` handler that exited with code 2 tells the model what it wrote, its
/// stderr or else its stdout, which wakes an idle session, as in Claude Code.
fn send_async_rewake(
    engine: &ClaudeHooksEngine,
    handler: &ConfiguredHandler,
    event_input: &Value,
    result: &HandlerRunResult,
) {
    let ConfiguredHandlerKind::Command { command, .. } = &handler.kind else {
        return;
    };
    if !handler.options.async_rewake
        || handler.execution_mode() != HookExecutionMode::Async
        || result.error.is_some()
        || result.exit_code != Some(2)
    {
        return;
    }
    let event = event_input
        .get("hook_event_name")
        .and_then(Value::as_str)
        .unwrap_or_else(|| hook_event_name_label(handler.event_name));
    let hook_name = match event_input.get("tool_name").and_then(Value::as_str) {
        Some(tool) => format!("{event}:{tool}"),
        None => event.to_string(),
    };
    let output = if result.stderr.trim().is_empty() {
        &result.stdout
    } else {
        &result.stderr
    };
    engine
        .command_runtime
        .send_async_rewake(super::AsyncRewake {
            hook_name,
            command: command.clone(),
            output: output.trim_end().to_string(),
            wake: true,
        });
}

/// A failure of a handler whose `onFailure` is `"block"` taken for its exit code 2, which
/// blocks the action (and denies a `PermissionRequest`), as in Claude Code. A failure is a
/// handler that could not start or run (a timeout, an HTTP error, an MCP failure), exited
/// with a code other than 0 or 2, or printed JSON that does not parse. `Stop` and
/// `SubagentStop` hooks, whose exit code 2 sends the model back to work, and handlers that
/// run in the background are left as they are.
fn apply_on_failure(
    handler: &ConfiguredHandler,
    event_input: &Value,
    mut result: HandlerRunResult,
) -> HandlerRunResult {
    let event = event_input.get("hook_event_name").and_then(Value::as_str);
    if handler.options.on_failure != Some(OnFailure::Block)
        || matches!(event, Some("Stop" | "SubagentStop"))
        || handler.execution_mode() == HookExecutionMode::Async
    {
        return result;
    }
    let Some(reason) = failure_reason(&result) else {
        return result;
    };
    result.exit_code = Some(2);
    result.error = None;
    if result.stderr.trim().is_empty() {
        result.stderr = reason;
    }
    result
}

/// Why a handler's run counts as a failure for `onFailure`; `None` when it does not.
fn failure_reason(result: &HandlerRunResult) -> Option<String> {
    if let Some(error) = &result.error {
        return Some(error.clone());
    }
    match result.exit_code {
        Some(0) => {
            let stdout = result.stdout.trim();
            (stdout.starts_with('{') && serde_json::from_str::<Value>(stdout).is_err())
                .then(|| "the hook printed JSON that does not parse".to_string())
        }
        Some(2) => None,
        Some(code) => Some(format!("the hook exited with code {code}")),
        None => Some("the hook did not exit".to_string()),
    }
}

async fn execute_handler_once(
    engine: &ClaudeHooksEngine,
    handler: &ConfiguredHandler,
    event_input: &Value,
    cwd: &Path,
    metadata: Option<&Map<String, Value>>,
) -> HandlerRunResult {
    let input = post_compact_input_for_handler(handler, &engine.claude_settings_paths, event_input);
    let event_input = input.as_ref();
    match &handler.kind {
        ConfiguredHandlerKind::Command {
            command,
            env,
            posix_sh,
            ..
        } => {
            // Claude Code ends the input with a line break, which `read -r line` needs.
            let mut input = event_input.to_string();
            input.push('\n');
            let posix_runtime;
            let runtime = if *posix_sh && cfg!(unix) {
                posix_runtime = engine.command_runtime.with_posix_sh();
                &posix_runtime
            } else {
                &engine.command_runtime
            };
            // Claude Code gives its `SessionStart` and `CwdChanged` hooks a file to write
            // variables into for the session's later commands.
            let env_with_file;
            let cwd_changed =
                event_input.get("hook_event_name").and_then(Value::as_str) == Some("CwdChanged");
            let env = match event_input.get("session_id").and_then(Value::as_str) {
                Some(session_id)
                    if *posix_sh
                        && (cwd_changed || handler.event_name == HookEventName::SessionStart) =>
                {
                    let path = if cwd_changed {
                        codex_claude_compat::cwd_changed_env_file(session_id, handler.display_order)
                    } else {
                        codex_claude_compat::hook_env_file(session_id, handler.display_order)
                    };
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let mut with_file = env.clone();
                    with_file.insert(
                        "CLAUDE_ENV_FILE".to_string(),
                        path.to_string_lossy().into_owned(),
                    );
                    env_with_file = with_file;
                    &env_with_file
                }
                _ => env,
            };
            // `args`: the command is the program, started without a shell with these
            // arguments, each one as written.
            let exec_runtime;
            let exec_line;
            let (runtime, command_line) = match handler.options.args.as_deref() {
                Some([leading @ .., last]) if cfg!(unix) => {
                    exec_runtime = engine.command_runtime.reconfigured(CommandShell {
                        program: command.clone(),
                        args: leading.to_vec(),
                    });
                    (&exec_runtime, last.as_str())
                }
                Some([]) if cfg!(unix) => {
                    exec_runtime = engine.command_runtime.with_posix_sh();
                    exec_line = format!("exec '{}'", command.replace('\'', r"'\''"));
                    (&exec_runtime, exec_line.as_str())
                }
                _ => (runtime, command.as_str()),
            };
            run_command(runtime, handler, command_line, env, &input, cwd).await
        }
        ConfiguredHandlerKind::McpTool {
            server,
            tool,
            input,
            ..
        } => {
            run_mcp_tool(
                engine.mcp_executor.as_ref(),
                handler,
                server,
                tool,
                input,
                event_input,
                metadata,
            )
            .await
        }
        ConfiguredHandlerKind::Http(hook) => {
            super::http_runner::run_http(handler, hook, &event_input.to_string()).await
        }
        ConfiguredHandlerKind::Judge {
            prompt,
            agentic,
            model,
        } => {
            super::judge_runner::run_judge(
                engine.command_runtime.environment_executor.as_deref(),
                handler,
                prompt,
                *agentic,
                model.as_deref(),
                matches!(
                    event_input.get("hook_event_name").and_then(Value::as_str),
                    Some("Stop" | "SubagentStop")
                ),
                &event_input.to_string(),
            )
            .await
        }
    }
}

fn post_compact_input_for_handler<'a>(
    handler: &ConfiguredHandler,
    claude_settings_paths: &[AbsolutePathBuf],
    input: &'a Value,
) -> Cow<'a, Value> {
    if handler.event_name != HookEventName::PostCompact || input.get("compact_summary").is_none() {
        return Cow::Borrowed(input);
    }
    // Share the conversation summary only with local Claude hooks. Environment requirements
    // and executor-scoped plugins keep their existing payload.
    if let HandlerSourcePath::Local(path) = &handler.source_path
        && (claude_settings_paths.contains(path)
            || matches!(
                &handler.kind,
                ConfiguredHandlerKind::Command { posix_sh: true, .. }
                    | ConfiguredHandlerKind::Http(_)
            ))
    {
        return Cow::Borrowed(input);
    }
    let mut input = input.clone();
    if let Some(fields) = input.as_object_mut() {
        fields.remove("compact_summary");
    }
    Cow::Owned(input)
}

pub(crate) fn completed_summary(
    handler: &ConfiguredHandler,
    run_result: &HandlerRunResult,
    status: HookRunStatus,
    entries: Vec<codex_protocol::protocol::HookOutputEntry>,
) -> HookRunSummary {
    let source_path = match &handler.source_path {
        HandlerSourcePath::Local(path) => path.clone().into(),
        HandlerSourcePath::Environment {
            source_path: path, ..
        } => path.clone().into(),
        HandlerSourcePath::ExecutorScoped { .. } => {
            unreachable!("executor-scoped hooks do not produce public hook summaries")
        }
    };
    HookRunSummary {
        builtin: handler.builtin,
        id: handler.run_id(),
        event_name: handler.event_name,
        handler_type: handler.handler_type(),
        execution_mode: handler.execution_mode(),
        scope: scope_for_event(handler.event_name),
        source_path,
        source: handler.source,
        display_order: handler.display_order,
        status,
        status_message: handler.status_message.clone(),
        started_at: run_result.started_at,
        completed_at: Some(run_result.completed_at),
        duration_ms: Some(run_result.duration_ms),
        entries,
    }
}

pub(crate) fn scope_for_event(event_name: HookEventName) -> HookScope {
    match event_name {
        HookEventName::SessionStart | HookEventName::SessionEnd | HookEventName::SubagentStart => {
            HookScope::Thread
        }
        HookEventName::PreToolUse
        | HookEventName::PermissionRequest
        | HookEventName::PostToolUse
        | HookEventName::PreCompact
        | HookEventName::PostCompact
        | HookEventName::UserPromptSubmit
        | HookEventName::SubagentStop
        | HookEventName::Stop
        | HookEventName::PreModelRequest
        | HookEventName::PostModelRequest
        | HookEventName::Interrupt => HookScope::Turn,
    }
}

pub(crate) fn hook_event_name_label(event_name: HookEventName) -> &'static str {
    match event_name {
        HookEventName::PreToolUse => "PreToolUse",
        HookEventName::PermissionRequest => "PermissionRequest",
        HookEventName::PostToolUse => "PostToolUse",
        HookEventName::PreCompact => "PreCompact",
        HookEventName::PostCompact => "PostCompact",
        HookEventName::PreModelRequest => "PreModelRequest",
        HookEventName::PostModelRequest => "PostModelRequest",
        HookEventName::SessionStart => "SessionStart",
        HookEventName::SessionEnd => "SessionEnd",
        HookEventName::UserPromptSubmit => "UserPromptSubmit",
        HookEventName::SubagentStart => "SubagentStart",
        HookEventName::SubagentStop => "SubagentStop",
        HookEventName::Stop => "Stop",
        HookEventName::Interrupt => "Interrupt",
    }
}

/// Returns the canonical label for a hook execution mode.
pub fn hook_execution_mode_label(mode: HookExecutionMode) -> &'static str {
    match mode {
        HookExecutionMode::Sync => "sync",
        HookExecutionMode::Async => "async",
    }
}

/// Returns the canonical label for a hook handler type.
pub fn hook_handler_type_label(handler_type: HookHandlerType) -> &'static str {
    match handler_type {
        HookHandlerType::Command => "command",
        HookHandlerType::McpTool => "mcp_tool",
        HookHandlerType::Prompt => "prompt",
        HookHandlerType::Agent => "agent",
    }
}

pub(crate) fn hook_scope_label(scope: HookScope) -> &'static str {
    match scope {
        HookScope::Thread => "thread",
        HookScope::Turn => "turn",
    }
}

pub(crate) fn hook_source_label(source: codex_protocol::protocol::HookSource) -> &'static str {
    match source {
        codex_protocol::protocol::HookSource::System => "system",
        codex_protocol::protocol::HookSource::User => "user",
        codex_protocol::protocol::HookSource::Project => "project",
        codex_protocol::protocol::HookSource::Mdm => "mdm",
        codex_protocol::protocol::HookSource::SessionFlags => "session_flags",
        codex_protocol::protocol::HookSource::Plugin => "plugin",
        codex_protocol::protocol::HookSource::CloudRequirements => "cloud_requirements",
        codex_protocol::protocol::HookSource::CloudManagedConfig => "cloud_managed_config",
        codex_protocol::protocol::HookSource::LegacyManagedConfigFile => {
            "legacy_managed_config_file"
        }
        codex_protocol::protocol::HookSource::LegacyManagedConfigMdm => "legacy_managed_config_mdm",
        codex_protocol::protocol::HookSource::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use codex_protocol::protocol::HookEventName;
    use codex_protocol::protocol::HookSource;
    use codex_utils_absolute_path::test_support::PathBufExt;
    use codex_utils_absolute_path::test_support::test_path_buf;
    use codex_utils_path_uri::PathUri;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::ConfiguredHandler;
    use super::ConfiguredHandlerKind;
    use super::HandlerSourcePath;
    use super::post_compact_input_for_handler;
    use super::select_handlers;
    use super::select_handlers_for_matcher_inputs;

    fn make_handler(
        event_name: HookEventName,
        matcher: Option<&str>,
        command: &str,
        display_order: i64,
    ) -> ConfiguredHandler {
        ConfiguredHandler {
            builtin: false,
            plugin_trust: None,
            event_name,
            matcher: matcher
                .map(|pattern| crate::engine::HookMatcher::new(pattern).expect("valid matcher")),
            timeout_sec: 5,
            status_message: None,
            on_failure: Default::default(),
            include_workspace_roots: false,
            additional_context_limit: Default::default(),
            source_path: test_path_buf("/tmp/hooks.json").abs().into(),
            source: HookSource::User,
            display_order,
            kind: ConfiguredHandlerKind::Command {
                command: command.to_string(),
                r#async: false,
                posix_sh: false,
                env: std::collections::HashMap::new(),
            },
            options: Default::default(),
        }
    }

    fn with_condition(mut handler: ConfiguredHandler, condition: &str) -> ConfiguredHandler {
        handler.matcher = Some(crate::engine::HookMatcher::conditional(
            handler.matcher.take(),
            condition.to_string(),
        ));
        handler
    }

    #[test]
    fn post_compact_summaries_go_only_to_local_claude_hooks() {
        let mut handler = make_handler(HookEventName::PostCompact, None, "true", 0);
        let input = json!({"trigger":"manual", "compact_summary":"conversation summary"});
        let ordinary_input = json!({"trigger":"manual"});
        let settings_path = test_path_buf("/tmp/hooks.json").abs();
        assert_eq!(
            post_compact_input_for_handler(&handler, &[], &input).as_ref(),
            &ordinary_input
        );
        assert_eq!(
            post_compact_input_for_handler(&handler, std::slice::from_ref(&settings_path), &input)
                .as_ref(),
            &input
        );
        handler.source_path = HandlerSourcePath::Environment {
            environment_id: "remote".to_string(),
            cwd: PathUri::from_abs_path(&test_path_buf("/tmp").abs()),
            tool_cwd: None,
            source_path: PathUri::from_abs_path(&settings_path),
        };
        assert_eq!(
            post_compact_input_for_handler(&handler, &[settings_path], &input).as_ref(),
            &ordinary_input
        );
    }

    #[test]
    fn tool_handlers_with_a_condition_run_only_for_calls_it_covers() {
        let handlers = vec![
            with_condition(
                make_handler(
                    HookEventName::PreToolUse,
                    Some("Bash"),
                    "echo git",
                    /*display_order*/ 0,
                ),
                "Bash(git *)",
            ),
            with_condition(
                make_handler(
                    HookEventName::PreToolUse,
                    /*matcher*/ None,
                    "echo edit",
                    /*display_order*/ 1,
                ),
                "Edit(*.rs)",
            ),
            make_handler(
                HookEventName::PreToolUse,
                Some("Bash"),
                "echo every",
                /*display_order*/ 2,
            ),
        ];
        let selected = |names: &[&str], input: serde_json::Value| {
            super::select_handlers_for_tool(
                &handlers,
                HookEventName::PreToolUse,
                names,
                &input,
                std::path::Path::new("/repo"),
            )
            .into_iter()
            .map(|handler| handler.display_order)
            .collect::<Vec<_>>()
        };

        assert_eq!(
            selected(&["Bash"], serde_json::json!({"command": "git push"})),
            vec![0, 2]
        );
        assert_eq!(
            selected(&["Bash"], serde_json::json!({"command": "ls"})),
            vec![2]
        );
        assert_eq!(
            selected(&["Edit"], serde_json::json!({"file_path": "/repo/a.rs"})),
            vec![1]
        );
        assert_eq!(
            selected(&["Edit"], serde_json::json!({"file_path": "/repo/a.md"})),
            Vec::<i64>::new()
        );
    }

    #[test]
    fn handlers_with_a_condition_stay_out_of_events_without_a_tool_call() {
        let handlers = vec![
            with_condition(
                make_handler(
                    HookEventName::Stop,
                    /*matcher*/ None,
                    "echo conditional",
                    /*display_order*/ 0,
                ),
                "Bash(git *)",
            ),
            make_handler(
                HookEventName::Stop,
                /*matcher*/ None,
                "echo plain",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::Stop, /*matcher_input*/ None);

        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].display_order, 1);
    }

    #[test]
    fn select_handlers_keeps_duplicate_stop_handlers() {
        let handlers = vec![
            make_handler(
                HookEventName::Stop,
                /*matcher*/ None,
                "echo same",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::Stop,
                /*matcher*/ None,
                "echo same",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::Stop, /*matcher_input*/ None);

        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].display_order, 0);
        assert_eq!(selected[1].display_order, 1);
    }

    #[test]
    fn select_handlers_ignores_interrupt_matchers() {
        let handlers = vec![
            make_handler(
                HookEventName::Interrupt,
                Some("^interrupted$"),
                "echo first",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::Interrupt,
                /*matcher*/ None,
                "echo second",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(
            &handlers,
            HookEventName::Interrupt,
            /*matcher_input*/ None,
        );

        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].display_order, 0);
        assert_eq!(selected[1].display_order, 1);
    }

    #[test]
    fn select_handlers_keeps_overlapping_session_start_matchers() {
        let handlers = vec![
            make_handler(
                HookEventName::SessionStart,
                Some("start.*"),
                "echo same",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::SessionStart,
                Some("^startup$"),
                "echo same",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::SessionStart, Some("startup"));

        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].display_order, 0);
        assert_eq!(selected[1].display_order, 1);
    }

    #[test]
    fn compact_hooks_match_trigger() {
        let handlers = vec![
            make_handler(
                HookEventName::PreCompact,
                Some("manual"),
                "echo manual",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::PreCompact,
                Some("auto"),
                "echo auto",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::PreCompact, Some("manual"));

        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].display_order, 0);
    }

    #[test]
    fn pre_tool_use_matches_tool_name() {
        let handlers = vec![
            make_handler(
                HookEventName::PreToolUse,
                Some("^Bash$"),
                "echo same",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::PreToolUse,
                Some("^Edit$"),
                "echo same",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::PreToolUse, Some("Bash"));

        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].display_order, 0);
    }

    #[test]
    fn post_tool_use_matches_tool_name() {
        let handlers = vec![
            make_handler(
                HookEventName::PostToolUse,
                Some("^Bash$"),
                "echo same",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::PostToolUse,
                Some("^Edit$"),
                "echo same",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::PostToolUse, Some("Bash"));

        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].display_order, 0);
    }

    #[test]
    fn pre_tool_use_star_matcher_matches_all_tools() {
        let handlers = vec![
            make_handler(
                HookEventName::PreToolUse,
                Some("*"),
                "echo same",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::PreToolUse,
                Some("^Edit$"),
                "echo same",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::PreToolUse, Some("Bash"));

        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].display_order, 0);
    }

    #[test]
    fn pre_tool_use_regex_alternation_matches_each_tool_name() {
        let handlers = vec![make_handler(
            HookEventName::PreToolUse,
            Some("Edit|Write"),
            "echo same",
            /*display_order*/ 0,
        )];

        let selected_edit = select_handlers(&handlers, HookEventName::PreToolUse, Some("Edit"));
        let selected_write = select_handlers(&handlers, HookEventName::PreToolUse, Some("Write"));
        let selected_bash = select_handlers(&handlers, HookEventName::PreToolUse, Some("Bash"));

        assert_eq!(selected_edit.len(), 1);
        assert_eq!(selected_write.len(), 1);
        assert_eq!(selected_bash.len(), 0);
    }

    #[test]
    fn pre_tool_use_aliases_match_once_per_handler() {
        let handlers = vec![
            make_handler(
                HookEventName::PreToolUse,
                Some("^apply_patch$"),
                "echo apply_patch",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::PreToolUse,
                Some("^Write$"),
                "echo write",
                /*display_order*/ 1,
            ),
            make_handler(
                HookEventName::PreToolUse,
                Some("^Edit$"),
                "echo edit",
                /*display_order*/ 2,
            ),
            make_handler(
                HookEventName::PreToolUse,
                Some("apply_patch|Write|Edit"),
                "echo combined",
                /*display_order*/ 3,
            ),
        ];

        let selected = select_handlers_for_matcher_inputs(
            &handlers,
            HookEventName::PreToolUse,
            &["apply_patch", "Write", "Edit"],
        );

        assert_eq!(selected.len(), 4);
        assert_eq!(
            selected
                .iter()
                .map(|handler| handler.display_order)
                .collect::<Vec<_>>(),
            vec![0, 1, 2, 3],
        );
    }

    #[test]
    fn user_prompt_submit_ignores_matcher() {
        let handlers = vec![
            make_handler(
                HookEventName::UserPromptSubmit,
                Some("^hello"),
                "echo first",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::UserPromptSubmit,
                Some("^unmatched$"),
                "echo second",
                /*display_order*/ 1,
            ),
        ];

        let selected = select_handlers(
            &handlers,
            HookEventName::UserPromptSubmit,
            /*matcher_input*/ None,
        );

        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].display_order, 0);
        assert_eq!(selected[1].display_order, 1);
    }

    #[test]
    fn select_handlers_preserves_declaration_order() {
        let handlers = vec![
            make_handler(
                HookEventName::Stop,
                /*matcher*/ None,
                "first",
                /*display_order*/ 0,
            ),
            make_handler(
                HookEventName::Stop,
                /*matcher*/ None,
                "second",
                /*display_order*/ 1,
            ),
            make_handler(
                HookEventName::Stop,
                /*matcher*/ None,
                "third",
                /*display_order*/ 2,
            ),
        ];

        let selected = select_handlers(&handlers, HookEventName::Stop, /*matcher_input*/ None);

        assert_eq!(selected, handlers);
    }
}
