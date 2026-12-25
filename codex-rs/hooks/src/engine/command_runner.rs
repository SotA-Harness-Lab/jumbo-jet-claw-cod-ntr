// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code;
// follow more of Claude Code's behaviour; a hook still running dies with this process;
// `asyncRewake` and a handler that moves itself to the background with `{"async": true}`;
// stop waking the session after CLAUDE_CODE_STOP_HOOK_BLOCK_CAP wakes in a row

use std::collections::HashMap;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::future::Future;
use std::io::ErrorKind;
use std::path::Path;
#[cfg(not(unix))]
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use async_channel::Receiver;
use async_channel::Sender;
use codex_protocol::shell_environment::is_non_inheritable_env_var;
#[cfg(unix)]
use codex_utils_pty::Command;
use futures::future::Either;
use futures::future::select;
use futures::future::try_join;
use serde_json::Value;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
#[cfg(not(unix))]
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;
use tracing::Span;

use super::ClaudeHooksEngine;
use super::CommandShell;
use super::ConfiguredHandler;
use super::HandlerRunResult;
use super::dispatcher::ParsedHandler;
use super::dispatcher::hook_event_name_label;
use super::dispatcher::hook_execution_mode_label;
use super::dispatcher::hook_handler_type_label;
use super::dispatcher::hook_scope_label;
use super::dispatcher::hook_source_label;
use super::dispatcher::scope_for_event;
use crate::output_spill::HookOutputSpiller;
use codex_protocol::ThreadId;
use codex_protocol::protocol::HookCompletedEvent;
use codex_protocol::protocol::HookHandlerType;
use codex_protocol::protocol::HookOutputEntry;
use codex_protocol::protocol::HookOutputEntryKind;
use codex_protocol::protocol::HookRunStatus;

const MAX_CONCURRENT_ASYNC_HOOKS: usize = 8;

/// How long output is still read once the hook's own process has exited. A process the hook
/// left in the background (`some-daemon &`) may keep the pipes open for as long as it runs, so
/// the hook ends shortly after its process does, as in Claude Code, not at end of file.
const OUTPUT_GRACE_AFTER_EXIT: Duration = Duration::from_millis(200);

/// Owns command execution and bounded asynchronous work for one session.
#[derive(Clone)]
pub(crate) struct CommandHookRuntime {
    pub(super) thread_id: ThreadId,
    pub(crate) environment_executor: Option<Arc<dyn crate::HookEnvironmentExecutor>>,
    shell: CommandShell,
    environment: Arc<Vec<(OsString, OsString)>>,
    result_sender: Sender<HookCompletedEvent>,
    /// What `asyncRewake` handlers that exited with code 2 have to tell the model.
    rewake_sender: Sender<super::AsyncRewake>,
    rewake_receiver: Receiver<super::AsyncRewake>,
    /// How many notices of `asyncRewake` handlers were sent since the user's last prompt,
    /// and how many of them in a row may wake the session (`None`: any number).
    rewakes_in_a_row: Arc<AtomicU32>,
    rewake_cap: Option<u32>,
    state: Arc<Mutex<CommandHookRuntimeState>>,
    output_spiller: HookOutputSpiller,
}

struct CommandHookRuntimeState {
    concurrency_limit: Arc<Semaphore>,
    tasks: JoinSet<()>,
}

impl Default for CommandHookRuntimeState {
    fn default() -> Self {
        Self {
            concurrency_limit: Arc::new(Semaphore::new(MAX_CONCURRENT_ASYNC_HOOKS)),
            tasks: JoinSet::new(),
        }
    }
}

impl CommandHookRuntime {
    pub(crate) fn new(
        shell: CommandShell,
        environment: Arc<Vec<(OsString, OsString)>>,
        thread_id: ThreadId,
        result_sender: Sender<HookCompletedEvent>,
    ) -> Self {
        let (rewake_sender, rewake_receiver) = async_channel::unbounded();
        let rewake_cap = crate::block_cap::stop_hook_block_cap_in(environment.as_slice());
        Self {
            environment_executor: None,
            thread_id,
            shell,
            environment,
            result_sender,
            rewake_sender,
            rewake_receiver,
            rewakes_in_a_row: Arc::new(AtomicU32::new(0)),
            rewake_cap,
            state: Arc::new(Mutex::new(CommandHookRuntimeState::default())),
            output_spiller: HookOutputSpiller::new(thread_id),
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, CommandHookRuntimeState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn reconfigured(&self, shell: CommandShell) -> Self {
        Self {
            environment_executor: self.environment_executor.clone(),
            thread_id: self.thread_id,
            shell,
            environment: Arc::clone(&self.environment),
            result_sender: self.result_sender.clone(),
            rewake_sender: self.rewake_sender.clone(),
            rewake_receiver: self.rewake_receiver.clone(),
            rewakes_in_a_row: Arc::clone(&self.rewakes_in_a_row),
            rewake_cap: self.rewake_cap,
            state: Arc::clone(&self.state),
            output_spiller: self.output_spiller.clone(),
        }
    }

    /// This runtime with `/bin/sh -c` as its shell, as Claude Code runs its hooks.
    pub(crate) fn with_posix_sh(&self) -> Self {
        self.reconfigured(CommandShell {
            program: "/bin/sh".to_string(),
            args: vec!["-c".to_string()],
        })
    }

    pub(crate) fn output_spiller(&self) -> &HookOutputSpiller {
        &self.output_spiller
    }

    /// The notices of `asyncRewake` handlers that exited with code 2, for the session to
    /// give the model; shared by every reconfiguration of this runtime.
    pub(crate) fn async_rewakes(&self) -> Receiver<super::AsyncRewake> {
        self.rewake_receiver.clone()
    }

    /// Sends a notice on, marked as one that wakes the session unless the cap of wakes in
    /// a row is reached, as Claude Code stops waking the model for a hook that keeps
    /// exiting with code 2.
    pub(crate) fn send_async_rewake(&self, mut rewake: super::AsyncRewake) {
        let sent_before = self
            .rewakes_in_a_row
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                Some(count.saturating_add(1))
            })
            .unwrap_or(u32::MAX);
        rewake.wake = self.rewake_cap.is_none_or(|cap| sent_before < cap);
        let _ = self.rewake_sender.try_send(rewake);
    }

    /// Starts the count of wakes in a row anew: the user has sent a prompt.
    pub(crate) fn reset_async_rewakes(&self) {
        self.rewakes_in_a_row.store(0, Ordering::Relaxed);
    }

    pub(crate) fn schedule_async_hook<T: 'static>(
        &self,
        engine: ClaudeHooksEngine,
        handler: ConfiguredHandler,
        event_input: Value,
        cwd: std::path::PathBuf,
        turn_id: Option<String>,
        parse: impl Fn(&ConfiguredHandler, HandlerRunResult, Option<String>) -> ParsedHandler<T>
        + Send
        + 'static,
    ) {
        if self.result_sender.is_closed() {
            return;
        }

        let result_sender = self.result_sender.clone();
        let runtime = self.clone();
        self.schedule_async_task(async move {
            let result = super::dispatcher::execute_handler(
                &engine,
                &handler,
                &event_input,
                &cwd,
                /*metadata*/ None,
            )
            .await;
            let mut hook_result = parse(&handler, result, turn_id).completed;
            let mut entries = Vec::new();
            let mut warnings = Vec::new();

            for entry in std::mem::take(&mut hook_result.run.entries) {
                match entry.kind {
                    HookOutputEntryKind::Context => {
                        let text = runtime
                            .output_spiller
                            .maybe_spill_text_with_limit(
                                entry.text,
                                handler.additional_context_limit,
                            )
                            .await;
                        entries.push(HookOutputEntry {
                            kind: HookOutputEntryKind::Context,
                            text,
                        });
                    }
                    HookOutputEntryKind::Warning => warnings.push(entry),
                    HookOutputEntryKind::Error => entries.push(entry),
                    HookOutputEntryKind::Stop | HookOutputEntryKind::Feedback => {}
                }
            }

            entries.extend(warnings);
            hook_result.run.entries = entries;
            let _ = result_sender.try_send(hook_result);
        });
    }

    /// Lets a hook that printed `{"async": true}` as its first line run on in the background,
    /// with no time limit, as in Claude Code. When it ends, what its JSON output (alone on
    /// the lines after the first, or on a line of its own) gives in `systemMessage` and
    /// `additionalContext` reaches the model as an `async` hook's context does.
    fn continue_in_background(
        &self,
        handler: &ConfiguredHandler,
        input_json: &str,
        started_at: i64,
        started: Instant,
        run: impl Future<Output = ChildOutcome> + Send + 'static,
    ) {
        if self.result_sender.is_closed() {
            return;
        }
        let handler = handler.clone();
        let input = serde_json::from_str::<Value>(input_json).unwrap_or_default();
        let runtime = self.clone();
        self.schedule_async_task(async move {
            let mut result = finish_command_run(started_at, started, child_completion(run.await));
            // The first line was `{"async": true}`; the rest is the hook's output.
            result.stdout = result
                .stdout
                .split_once('\n')
                .map(|(_, rest)| rest.to_string())
                .unwrap_or_default();
            let mut entries = Vec::new();
            let status = match (&result.error, result.exit_code) {
                (Some(error), _) => {
                    entries.push(HookOutputEntry {
                        kind: HookOutputEntryKind::Error,
                        text: error.clone(),
                    });
                    HookRunStatus::Failed
                }
                (None, Some(0)) => {
                    let output = background_json_output(&result.stdout);
                    // Claude Code gives the model both, `systemMessage` first.
                    if let Some(message) = output
                        .as_ref()
                        .and_then(|output| output.get("systemMessage"))
                        .and_then(Value::as_str)
                        .and_then(crate::events::common::trimmed_non_empty)
                    {
                        entries.push(HookOutputEntry {
                            kind: HookOutputEntryKind::Context,
                            text: message,
                        });
                    }
                    let context = output
                        .as_ref()
                        .and_then(|output| output.pointer("/hookSpecificOutput/additionalContext"))
                        .and_then(Value::as_str)
                        .and_then(crate::events::common::trimmed_non_empty);
                    if let Some(context) = context {
                        let text = runtime
                            .output_spiller
                            .maybe_spill_text_with_limit(context, handler.additional_context_limit)
                            .await;
                        entries.push(HookOutputEntry {
                            kind: HookOutputEntryKind::Context,
                            text,
                        });
                    }
                    HookRunStatus::Completed
                }
                (None, code) => {
                    entries.push(HookOutputEntry {
                        kind: HookOutputEntryKind::Error,
                        text: match code {
                            Some(code) => {
                                crate::events::common::exit_code_error(code, &result.stderr)
                            }
                            None => "hook exited without an exit code".to_string(),
                        },
                    });
                    HookRunStatus::Failed
                }
            };
            let mut run = super::dispatcher::completed_summary(&handler, &result, status, entries);
            if let Some(tool_use_id) = input.get("tool_use_id").and_then(Value::as_str) {
                run = crate::events::common::hook_run_for_tool_use(run, tool_use_id);
            }
            let _ = runtime.result_sender.try_send(HookCompletedEvent {
                turn_id: input
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                run,
            });
        });
    }

    pub(crate) fn schedule_async_task(&self, task: impl Future<Output = ()> + Send + 'static) {
        let mut state = self.lock_state();
        if state.concurrency_limit.is_closed() {
            return;
        }

        while state.tasks.try_join_next().is_some() {}
        let concurrency_limit = Arc::clone(&state.concurrency_limit);
        state.tasks.spawn(async move {
            let Ok(_permit) = concurrency_limit.acquire_owned().await else {
                return;
            };
            task.await;
        });
    }

    pub(crate) fn has_pending_tasks(&self) -> bool {
        let mut state = self.lock_state();
        while state.tasks.try_join_next().is_some() {}
        !state.tasks.is_empty()
    }

    pub(crate) async fn shutdown(&self) {
        let mut tasks = {
            let mut state = self.lock_state();
            state.concurrency_limit.close();
            std::mem::take(&mut state.tasks)
        };
        tasks.abort_all();
        while tasks.join_next().await.is_some() {}
    }
}

#[tracing::instrument(
    name = "codex.hooks.command",
    level = "trace",
    skip_all,
    fields(
        hook.event_name = hook_event_name_label(handler.event_name),
        hook.handler_type = hook_handler_type_label(HookHandlerType::Command),
        hook.execution_mode = hook_execution_mode_label(handler.execution_mode()),
        hook.scope = hook_scope_label(scope_for_event(handler.event_name)),
        hook.source = hook_source_label(handler.source),
        hook.display_order = handler.display_order,
        hook.timeout_sec = handler.timeout_sec,
        hook.command_outcome = tracing::field::Empty,
    )
)]
pub(crate) async fn run_command(
    runtime: &CommandHookRuntime,
    handler: &ConfiguredHandler,
    command_line: &str,
    env: &HashMap<String, String>,
    input_json: &str,
    cwd: &Path,
) -> HandlerRunResult {
    let started_at = chrono::Utc::now().timestamp();
    let started = Instant::now();
    let timeout_started = tokio::time::Instant::now();
    let duration = Duration::from_secs(handler.timeout_sec);
    if let Some(trust) = &handler.plugin_trust {
        let error = match timeout(duration, trust.verify()).await {
            Ok(Ok(())) => None,
            Ok(Err(err)) => Some(err.to_string()),
            Err(_) => Some(format!("hook timed out after {}s", handler.timeout_sec)),
        };
        if let Some(error) = error {
            return finish_command_run(
                started_at,
                started,
                CommandRunCompletion {
                    exit_code: None,
                    stdout: String::new(),
                    stderr: String::new(),
                    error: Some(error),
                    outcome: "trust_error",
                },
            );
        }
    }

    if let super::HandlerSourcePath::Environment { environment_id, .. } = &handler.source_path {
        let result = match &runtime.environment_executor {
            Some(executor) => {
                executor
                    .execute(
                        environment_id,
                        command_line,
                        env,
                        input_json,
                        Duration::from_secs(handler.timeout_sec),
                    )
                    .await
            }
            None => Err(anyhow::anyhow!("environment hook executor is unavailable")),
        };
        let (exit_code, stdout, stderr, error) = match result {
            Ok(output) => (Some(output.exit_code), output.stdout, output.stderr, None),
            Err(error) => (None, String::new(), String::new(), Some(error.to_string())),
        };
        return HandlerRunResult {
            encrypted_context: Vec::new(),
            structured_content: None,
            context_metadata: codex_protocol::models::ContentItemMetadata::command_hook(),
            started_at,
            completed_at: chrono::Utc::now().timestamp(),
            duration_ms: started.elapsed().as_millis().try_into().unwrap_or(i64::MAX),
            exit_code,
            stdout,
            stderr,
            error,
        };
    }

    let mut command = build_command(&runtime.shell, command_line, &runtime.environment, env);
    command.current_dir(hook_dir(cwd, env, &runtime.environment));

    let child = command.spawn();

    let child = match child {
        Ok(child) => child,
        Err(err) => {
            return finish_command_run(
                started_at,
                started,
                CommandRunCompletion {
                    exit_code: None,
                    stdout: String::new(),
                    stderr: String::new(),
                    error: Some(err.to_string()),
                    outcome: "spawn_error",
                },
            );
        }
    };

    // A handler of Claude Code's format that prints `{"async": true}` as its first line goes
    // on in the background from there, as in Claude Code.
    let (async_line_sender, async_line) = tokio::sync::oneshot::channel();
    let detects_async_line = detects_async_first_line(handler);
    let mut run = Box::pin(wait_for_child(
        child,
        input_json.to_string(),
        detects_async_line.then_some(async_line_sender),
    ));
    let deadline = std::pin::pin!(tokio::time::sleep(
        duration.saturating_sub(timeout_started.elapsed())
    ));
    let moved_to_background = std::pin::pin!(async move {
        if !detects_async_line || async_line.await.is_err() {
            std::future::pending::<()>().await;
        }
    });
    let raced = match select(run.as_mut(), select(moved_to_background, deadline)).await {
        Either::Left((outcome, _)) => Raced::Ended(outcome),
        Either::Right((Either::Left(_), _)) => Raced::MovedToBackground,
        Either::Right((Either::Right(_), _)) => Raced::TimedOut,
    };
    let outcome = match raced {
        // A hook quick enough to end before its first line was looked at still ran in the
        // background as far as its event is concerned.
        Raced::Ended(outcome) if detects_async_line && begins_with_async_line(&outcome) => {
            runtime.continue_in_background(
                handler,
                input_json,
                started_at,
                started,
                std::future::ready(outcome),
            );
            return moved_to_background_result(started_at, started);
        }
        Raced::Ended(outcome) => outcome,
        Raced::MovedToBackground => {
            runtime.continue_in_background(handler, input_json, started_at, started, run);
            return moved_to_background_result(started_at, started);
        }
        // Dropping the run kills what the hook started.
        Raced::TimedOut => Err(ChildFailure {
            outcome: "timeout",
            error: format!("hook timed out after {}s", handler.timeout_sec),
        }),
    };
    finish_command_run(started_at, started, child_completion(outcome))
}

/// What the event of a hook that moved itself to the background sees: a hook that ended
/// without output.
fn moved_to_background_result(started_at: i64, started: Instant) -> HandlerRunResult {
    finish_command_run(
        started_at,
        started,
        CommandRunCompletion {
            exit_code: Some(0),
            stdout: String::new(),
            stderr: String::new(),
            error: None,
            outcome: "backgrounded",
        },
    )
}

fn begins_with_async_line(outcome: &ChildOutcome) -> bool {
    outcome.as_ref().is_ok_and(|(_, stdout, _)| {
        let line_end = stdout.iter().position(|byte| *byte == b'\n');
        is_async_line(&stdout[..line_end.unwrap_or(stdout.len())])
    })
}

/// How a hook's process ended: its exit status and output, or why it could not be waited for.
type ChildOutcome = Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), ChildFailure>;

struct ChildFailure {
    outcome: &'static str,
    error: String,
}

/// What came first while a hook ran in the foreground.
enum Raced {
    Ended(ChildOutcome),
    MovedToBackground,
    TimedOut,
}

#[cfg(unix)]
type HookChild = codex_utils_pty::Child;
#[cfg(not(unix))]
type HookChild = tokio::process::Child;

/// Whether a handler moves itself to the background when its first line of output is
/// `{"async": true}`: a command handler of Claude Code's format that runs in the foreground,
/// on any event but `SessionEnd`, whose hooks run to their end before the session does.
fn detects_async_first_line(handler: &ConfiguredHandler) -> bool {
    matches!(
        handler.kind,
        super::ConfiguredHandlerKind::Command {
            r#async: false,
            posix_sh: true,
            ..
        }
    ) && handler.execution_mode() == codex_protocol::protocol::HookExecutionMode::Sync
        && handler.event_name != codex_protocol::protocol::HookEventName::SessionEnd
}

/// Runs a started hook to its end: sends it its input, reads its output and waits for its
/// process. Dropping the future kills the process group, unless the hook has already
/// exited. With `async_line`, the hook's first line of stdout is checked once it is complete
/// or holds a `}`, and the sender fires when that line is `{"async": true}`.
async fn wait_for_child(
    mut child: HookChild,
    input_json: String,
    mut async_line: Option<tokio::sync::oneshot::Sender<()>>,
) -> ChildOutcome {
    let mut process_tree_guard = ProcessTreeGuard {
        process_id: child.id(),
    };
    let stdin = child.stdin.take();
    let write_stdin = async {
        if let Some(mut stdin) = stdin
            && let Err(err) = stdin.write_all(input_json.as_bytes()).await
            && err.kind() != ErrorKind::BrokenPipe
        {
            return Err(("stdin_error", format!("failed to write hook stdin: {err}")));
        }
        Ok(())
    };
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    // Drain output while sending input so neither pipe can block the other, and
    // include stdin writes in the deadline even when the hook never reads them.
    // The hook is done when its own process exits: input not yet taken is dropped
    // and output is read for a short grace period only, since a background process
    // it started may hold the pipes open.
    let wait_with_output = async {
        let exited = async {
            let write_stdin = std::pin::pin!(write_stdin);
            let wait = std::pin::pin!(child.wait());
            let status = match select(write_stdin, wait).await {
                Either::Left((written, wait)) => {
                    written?;
                    wait.await
                }
                // The hook exited without taking all of its input.
                Either::Right((status, _)) => status,
            };
            status.map_err(|err| ("wait_error", err.to_string()))
        };
        let exited = std::pin::pin!(exited);
        let drain_output = std::pin::pin!(try_join(
            drain_stdout(stdout_pipe.as_mut(), &mut stdout, &mut async_line),
            drain_pipe(stderr_pipe.as_mut(), &mut stderr),
        ));
        match select(drain_output, exited).await {
            Either::Left((drained, exited)) => {
                drained.map_err(|err| ("wait_error", err.to_string()))?;
                exited.await
            }
            Either::Right((status, drain_output)) => {
                let status = status?;
                if let Ok(drained) = timeout(OUTPUT_GRACE_AFTER_EXIT, drain_output).await {
                    drained.map_err(|err| ("wait_error", err.to_string()))?;
                }
                Ok(status)
            }
        }
    };
    let status = wait_with_output
        .await
        .map_err(|(outcome, error)| ChildFailure { outcome, error })?;
    // Successfully completed hooks may intentionally leave detached helpers running.
    // They outlive this process too.
    #[cfg(unix)]
    if let Some(process_id) = process_tree_guard.process_id {
        codex_utils_pty::lifeline::release(process_id);
    }
    process_tree_guard.process_id = None;
    Ok((status, stdout, stderr))
}

fn child_completion(outcome: ChildOutcome) -> CommandRunCompletion {
    match outcome {
        Ok((status, stdout, stderr)) => CommandRunCompletion {
            exit_code: status.code(),
            stdout: String::from_utf8_lossy(&stdout).to_string(),
            stderr: String::from_utf8_lossy(&stderr).to_string(),
            error: None,
            outcome: "completed",
        },
        Err(ChildFailure { outcome, error }) => CommandRunCompletion {
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            error: Some(error),
            outcome,
        },
    }
}

/// The JSON object a hook run in the background printed, as Claude Code reads it: alone on
/// stdout, over one line or several, or else the first line of its own that is an object
/// without an `async` key.
fn background_json_output(stdout: &str) -> Option<Value> {
    let object = |text: &str| {
        serde_json::from_str::<Value>(text.trim())
            .ok()
            .filter(Value::is_object)
    };
    object(stdout).or_else(|| {
        stdout
            .lines()
            .filter(|line| line.trim_start().starts_with('{'))
            .filter_map(object)
            .find(|value| value.get("async").is_none())
    })
}

/// Whether a hook's first line of output asks to go on in the background, as Claude Code
/// reads it: a JSON object whose `async` is `true`.
fn is_async_line(line: &[u8]) -> bool {
    serde_json::from_slice::<Value>(line.trim_ascii())
        .is_ok_and(|value| value.get("async") == Some(&Value::Bool(true)))
}

/// [`drain_pipe`] for stdout, which also checks the first line for `{"async": true}`; see
/// [`wait_for_child`].
async fn drain_stdout<R: AsyncRead + Unpin>(
    pipe: Option<&mut R>,
    buf: &mut Vec<u8>,
    async_line: &mut Option<tokio::sync::oneshot::Sender<()>>,
) -> std::io::Result<()> {
    let Some(pipe) = pipe else {
        return Ok(());
    };
    let mut chunk = [0u8; 8192];
    loop {
        let read = pipe.read(&mut chunk).await?;
        if read == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..read]);
        if async_line.is_some() {
            let line_end = buf.iter().position(|byte| *byte == b'\n');
            let line = &buf[..line_end.unwrap_or(buf.len())];
            if line_end.is_some() || line.contains(&b'}') {
                let sender = async_line.take();
                if is_async_line(line)
                    && let Some(sender) = sender
                {
                    let _ = sender.send(());
                }
            }
        }
    }
}

/// The directory a hook runs in: `cwd`, or, once that has been removed (a deleted worktree or
/// temporary directory), the project directory and then the home directory, as in Claude Code,
/// so that the hooks, guards among them, still start.
fn hook_dir(
    cwd: &Path,
    env: &HashMap<String, String>,
    environment: &[(OsString, OsString)],
) -> std::path::PathBuf {
    if cwd.is_dir() {
        return cwd.to_path_buf();
    }
    let home = environment
        .iter()
        .find(|(name, _)| name == "HOME" || name == "USERPROFILE")
        .map(|(_, value)| std::path::PathBuf::from(value));
    env.get("CLAUDE_PROJECT_DIR")
        .map(std::path::PathBuf::from)
        .into_iter()
        .chain(home)
        .find(|dir| dir.is_dir())
        .unwrap_or_else(|| cwd.to_path_buf())
}

/// Appends what `pipe` yields to `buf` until end of file. What was read stays in `buf` when
/// the future is dropped before that.
async fn drain_pipe<R: AsyncRead + Unpin>(
    pipe: Option<&mut R>,
    buf: &mut Vec<u8>,
) -> std::io::Result<()> {
    let Some(pipe) = pipe else {
        return Ok(());
    };
    let mut chunk = [0u8; 8192];
    loop {
        let read = pipe.read(&mut chunk).await?;
        if read == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..read]);
    }
}

// Needed only until command hooks move to the exec server, which owns process-tree cleanup.
struct ProcessTreeGuard {
    process_id: Option<u32>,
}

impl Drop for ProcessTreeGuard {
    fn drop(&mut self) {
        let Some(process_id) = self.process_id else {
            return;
        };

        #[cfg(unix)]
        {
            let _ = codex_utils_pty::process_group::kill_process_group(process_id);
        }
    }
}

struct CommandRunCompletion {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
    error: Option<String>,
    outcome: &'static str,
}

fn finish_command_run(
    started_at: i64,
    started: Instant,
    completion: CommandRunCompletion,
) -> HandlerRunResult {
    Span::current().record("hook.command_outcome", completion.outcome);
    HandlerRunResult {
        encrypted_context: Vec::new(),
        structured_content: None,
        context_metadata: codex_protocol::models::ContentItemMetadata::command_hook(),
        started_at,
        completed_at: chrono::Utc::now().timestamp(),
        duration_ms: started.elapsed().as_millis().try_into().unwrap_or(i64::MAX),
        exit_code: completion.exit_code,
        stdout: completion.stdout,
        stderr: completion.stderr,
        error: completion.error,
    }
}

fn build_command(
    shell: &CommandShell,
    command_line: &str,
    environment: &[(OsString, OsString)],
    env: &HashMap<String, String>,
) -> Command {
    let mut command = if shell.program.is_empty() {
        Command::new(default_shell_program(environment))
    } else {
        Command::new(&shell.program)
    };
    if shell.program.is_empty() {
        command.arg("-lc");
    } else {
        command.args(&shell.args);
    }
    command.arg(command_line);

    #[cfg(unix)]
    command.process_mode(codex_utils_pty::ProcessMode::NewSession);
    #[cfg(not(unix))]
    command
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    // Both launchers start with an empty environment. Replay the session snapshot
    // before hook overrides, filtering restricted names from both sources.
    command.envs(
        environment
            .iter()
            .map(|(key, value)| (key.as_os_str(), value.as_os_str()))
            .chain(
                env.iter()
                    .map(|(key, value)| (OsStr::new(key), OsStr::new(value))),
            )
            .filter(|(key, _)| !key.to_str().is_some_and(is_non_inheritable_env_var)),
    );
    command
}

fn default_shell_program(environment: &[(OsString, OsString)]) -> OsString {
    let (environment_variable, fallback_program) = ("SHELL", "/bin/sh");

    environment
        .iter()
        .find(|(key, _)| key == OsStr::new(environment_variable))
        .map(|(_, value)| value.clone())
        .unwrap_or_else(|| OsString::from(fallback_program))
}

#[cfg(test)]
#[path = "command_runner_tests.rs"]
mod tests;
