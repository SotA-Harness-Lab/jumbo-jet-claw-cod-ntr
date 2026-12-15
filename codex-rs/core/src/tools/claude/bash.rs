// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Bash`: Claude Code's shell tool.
//!
//! Delegated to Codex's `exec_command` runtime: the shell, execution policy and command
//! rules, approval, sandbox (`dangerouslyDisableSandbox` asks for an unsandboxed run as
//! `sandbox_permissions: "require_escalated"` does), the timeout (a one-shot run),
//! background processes (an interactive run, read and stopped with `write_stdin`), output
//! truncation, events and the TUI. Added: Claude Code's parameters, its timeout default and
//! cap, the time limit of background commands in a session nobody attends, its result text (`Exit code N` for a failed command), and a working directory that
//! carries over from one command to the next (see `shell_cwd`). From `exec_command` it keeps
//! the `environment_id` of a turn with several environments, the guidance for a Windows
//! shell, a terminal for a program that reads input (`interactive`), the rule the model
//! proposes with a command (`prefix_rule`) and a request for access inside the sandbox
//! (`additional_permissions`).

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_claude_compat::tools::BASH;
use codex_claude_compat::tools::bash;
use codex_claude_compat::tools::bash::BashInput as BashArgs;
use codex_code_mode::CodeModeToolResult;
use codex_protocol::models::ResponseInputItem;
use codex_protocol::protocol::SessionSource;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use codex_utils_output_truncation::TruncationPolicy;
use codex_utils_output_truncation::with_serialization_allowance;
use codex_utils_path_uri::PathUri;
use futures::future::BoxFuture;
use serde_json::Value;
use serde_json::json;

use super::OFFERED_TOOLS;
use super::PermissionInput;
use super::check_permission;
use super::delegated;
use super::environment::EnvironmentSelector;
use super::output::ClaudeToolOutput;
use super::rejected;
use super::shell_cwd::Tracking;
use super::with_validated_hook_input;
use crate::function_tool::FunctionCallError;
use crate::session::session::Session;
use crate::session::turn_context::TurnEnvironment;
use crate::tools::context::ExecCommandToolOutput;
use crate::tools::context::ToolCallSource;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::handlers::ExecCommandHandler;
use crate::tools::handlers::ExecCommandHandlerOptions;
use crate::tools::handlers::WriteStdinHandler;
use crate::tools::handlers::selected_executor;
use crate::tools::handlers::shell_spec::additional_permissions_schema;
use crate::tools::handlers::shell_spec::prefix_rule_schema;
use crate::tools::handlers::shell_spec::windows_shell_guidance;
use crate::tools::handlers::unified_exec::ExecCommandRun;
use crate::tools::handlers::unified_exec::InterceptedApplyPatchOutput;
use crate::tools::handlers::unified_exec::post_unified_exec_tool_use_payload;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::PostToolUsePayload;
use crate::tools::registry::ToolExecutor;
use crate::tools::registry::ToolRegistry;
use crate::tools::registry::function_post_tool_use_payload;

/// Whether a person works in the sessions of this process, which decides the time limit of
/// background commands: settled by the client that started the process (its
/// `SessionSource`), so that a subagent or a resumed thread follows it too. Kept in a
/// thread's extension data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClientAttendance(pub(crate) bash::Attendance);

impl ClientAttendance {
    /// The attendance of a process whose sessions `source` starts, unless the process settled
    /// it (`jjcn app-server`, from `--attended`): `jjcn exec` runs unattended with its prompt
    /// given as text (`claude -p "<PROMPT>"`); an app-server started for a program
    /// (`--session-source app-server`) runs unattended. The TUI and `jjcn acp` (`cli`) are
    /// attended, and so is a source that says nothing about a person (a custom one): a
    /// command of theirs keeps running until it ends or is stopped.
    pub(crate) fn of(source: &SessionSource) -> Self {
        if let Some(attendance) = bash::process_attendance() {
            return Self(attendance);
        }
        Self(match source {
            SessionSource::Exec => bash::Attendance::UnattendedTextPrompt,
            SessionSource::Mcp => bash::Attendance::Unattended,
            SessionSource::Cli
            | SessionSource::VSCode
            | SessionSource::Custom(_)
            | SessionSource::Internal(_)
            | SessionSource::SubAgent(_)
            | SessionSource::Unknown => bash::Attendance::Attended,
        })
    }

    /// The attendance of the session `invocation` runs in: the process's, or where the
    /// session was started without it, its own source's.
    pub(super) fn of_invocation(invocation: &ToolInvocation) -> bash::Attendance {
        invocation
            .session
            .services
            .thread_extension_data
            .get::<Self>()
            .map_or_else(
                || Self::of(&invocation.turn.session_source).0,
                |attendance| attendance.0,
            )
    }
}

/// How long a command started with `run_in_background` or `interactive` is watched before
/// the call returns.
const BACKGROUND_YIELD_MS: u64 = 1_000;

/// Length of the heading `Bash` puts before the output of a command that is still running.
const OUTPUT_HEADING_BYTES: usize = "\nOutput so far:\n".len();

/// Registers `Bash` in place of `exec_command`, with `write_stdin` beside it when Codex
/// keeps processes running (unified exec), so that background commands can be read.
pub(crate) fn register(
    registry: &mut ToolRegistry,
    options: ExecCommandHandlerOptions,
    unified_exec: bool,
    limits: bash::BashLimits,
    git: bash::GitInstructions,
) {
    if !registry
        .tool_policy
        .allows(&ToolName::plain("exec_command"))
    {
        return;
    }
    registry.add(BashHandler::new(options, unified_exec, limits, git));
    if unified_exec {
        registry.add(WriteStdinHandler);
    }
}

struct BashHandler {
    /// Runs a command to completion or its timeout.
    foreground: ExecCommandHandler,
    /// Starts a command that keeps running; `None` when Codex's unified exec is off.
    background: Option<ExecCommandHandler>,
    /// The timeouts and output limit Claude Code's environment sets.
    limits: bash::BashLimits,
    /// What the description says about Git.
    git: bash::GitInstructions,
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
    /// Whether the description carries `exec_command`'s guidance for a Windows shell.
    windows_shell_guidance: bool,
    /// Whether a call may start its command in a terminal (`interactive`): where commands
    /// keep running and the session allows terminals, so that `write_stdin` can type.
    interactive: bool,
    /// Whether a call may ask for access inside the sandbox (`additional_permissions`).
    additional_permissions: bool,
}

impl BashHandler {
    fn new(
        options: ExecCommandHandlerOptions,
        unified_exec: bool,
        limits: bash::BashLimits,
        git: bash::GitInstructions,
    ) -> Self {
        Self {
            foreground: ExecCommandHandler::one_shot(options),
            background: unified_exec.then(|| ExecCommandHandler::new(options)),
            limits,
            git,
            environment: EnvironmentSelector::new(options.environment_id_description.is_some()),
            windows_shell_guidance: options.include_windows_shell_guidance,
            interactive: unified_exec && options.allow_tty,
            additional_permissions: options.exec_permission_approvals_enabled,
        }
    }

    /// Claude Code's description, followed by `exec_command`'s guidance for a Windows shell
    /// where the commands run in one.
    fn description(&self) -> String {
        let description = bash::description_for(
            OFFERED_TOOLS,
            bash::BackgroundRuns {
                offered: self.background.is_some(),
                interactive: self.interactive,
            },
            &self.limits,
            &self.git,
        );
        if self.windows_shell_guidance {
            format!("{description}\n\n{}", windows_shell_guidance())
        } else {
            description
        }
    }
}

impl ToolExecutor<ToolInvocation> for BashHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(BASH)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "command".to_string(),
                JsonSchema::string(Some(bash::COMMAND_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "timeout".to_string(),
                JsonSchema::number(Some(self.limits.timeout_param_description())),
            ),
            (
                "description".to_string(),
                JsonSchema::string(Some(bash::DESCRIPTION_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "dangerouslyDisableSandbox".to_string(),
                JsonSchema::boolean(Some(bash::DISABLE_SANDBOX_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "prefix_rule".to_string(),
                prefix_rule_schema(bash::PREFIX_RULE_PARAM_DESCRIPTION),
            ),
        ]);
        if self.background.is_some() {
            properties.insert(
                "run_in_background".to_string(),
                JsonSchema::boolean(Some(bash::RUN_IN_BACKGROUND_PARAM_DESCRIPTION.to_string())),
            );
        }
        if self.interactive {
            properties.insert(
                "interactive".to_string(),
                JsonSchema::boolean(Some(bash::INTERACTIVE_PARAM_DESCRIPTION.to_string())),
            );
        }
        if self.additional_permissions {
            properties.insert(
                "additional_permissions".to_string(),
                additional_permissions_schema(bash::ADDITIONAL_PERMISSIONS_PARAM_DESCRIPTION),
            );
        }
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: BASH.to_string(),
            description: self.description(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["command".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for BashHandler {
    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment.environments_for_input(BASH, invocation)
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }

    /// The directory the command runs in: where an earlier `cd` left the session, or the
    /// environment's own. A command on a remote executor has none on the host, where hooks
    /// run.
    fn pre_tool_use_cwd(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<Option<PathUri>, FunctionCallError> {
        let environment = selected_executor(
            &invocation.environments,
            &invocation.step_context.environments,
        )?;
        if environment.environment().is_remote() {
            return Ok(None);
        }
        Ok(Some(super::shell_cwd::working_directory(
            invocation,
            environment,
        )))
    }

    /// Takes a `PreToolUse` hook's input only when `Bash` can run it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started. The environment
    /// of the call is settled before its hooks run and a hook cannot move the call to
    /// another one.
    fn with_updated_hook_input(
        &self,
        invocation: &ToolInvocation,
        updated_input: Value,
    ) -> Result<ToolPayload, FunctionCallError> {
        with_validated_hook_input(
            Some(self.environment),
            invocation,
            updated_input,
            |arguments| BashArgs::parse(arguments).map_err(|message| rejected(&message)),
        )
    }

    /// An `apply_patch` the command was intercepted as gets the patch's `PostToolUse`, as
    /// under `exec_command`, in place of the command's own.
    fn post_tool_use_payload(
        &self,
        invocation: &ToolInvocation,
        result: &dyn ToolOutput,
    ) -> Option<PostToolUsePayload> {
        if result.committed_tool_name().is_some() {
            post_unified_exec_tool_use_payload(invocation, result)
        } else {
            function_post_tool_use_payload(invocation, result)
        }
    }

    /// The `exec_command` arguments the call would run with, from the directory the next
    /// command of the session starts in. Nothing is run, asked or recorded.
    fn delegated_payload<'a>(
        &'a self,
        invocation: &'a ToolInvocation,
    ) -> BoxFuture<'a, Result<Option<ToolPayload>, FunctionCallError>> {
        Box::pin(async move {
            let args = self.parse_call(invocation)?;
            Ok(Some(self.exec_call(invocation, &args)?.payload))
        })
    }
}

/// The `exec_command` arguments for a Claude Code `Bash` call. Output is cut by `Bash`
/// itself to the model's truncation policy (see [`model_output`]); only a limit set with
/// `BASH_MAX_OUTPUT_LENGTH` is passed on, in tokens at four characters a token, so that the
/// exec runtime keeps a longer output on disk by the same limit. The timeout is Claude
/// Code's (`limits`).
fn exec_command_arguments(
    args: &BashArgs,
    run: BashRun,
    workdir: Option<&str>,
    limits: &bash::BashLimits,
) -> Value {
    let mut arguments = json!({ "cmd": args.command });
    if let Some(length) = limits.max_output_length {
        arguments["max_output_tokens"] = json!(length.div_ceil(4));
    }
    if let Some(workdir) = workdir {
        arguments["workdir"] = json!(workdir);
    }
    match run {
        BashRun::Interactive => {
            arguments["yield_time_ms"] = json!(BACKGROUND_YIELD_MS);
            arguments["tty"] = json!(true);
        }
        BashRun::Background => arguments["yield_time_ms"] = json!(BACKGROUND_YIELD_MS),
        BashRun::ForegroundThenBackground => {
            arguments["foreground_wait_ms"] = json!(limits.timeout_ms(args.timeout));
        }
        BashRun::Foreground => arguments["timeout_ms"] = json!(limits.timeout_ms(args.timeout)),
    }
    // Leaving the sandbox, or staying in it with wider access: one of the two, which the
    // call's description justifies to whoever approves it.
    let sandbox_permissions = if args.dangerously_disable_sandbox == Some(true) {
        Some("require_escalated")
    } else if let Some(additional_permissions) = &args.additional_permissions {
        arguments["additional_permissions"] = additional_permissions.clone();
        Some("with_additional_permissions")
    } else {
        None
    };
    if let Some(sandbox_permissions) = sandbox_permissions {
        arguments["sandbox_permissions"] = json!(sandbox_permissions);
        if let Some(description) = args
            .description
            .as_deref()
            .filter(|description| !description.trim().is_empty())
        {
            arguments["justification"] = json!(description);
        }
    }
    if let Some(prefix_rule) = &args.prefix_rule {
        arguments["prefix_rule"] = json!(prefix_rule);
    }
    arguments
}

/// A command's output as the model reads it, cut as `exec_command` cuts its own: to the
/// model's truncation policy, in the policy's unit and with its notice of what was cut, or
/// to the shell tool's default budget where that is smaller. `BASH_MAX_OUTPUT_LENGTH`, when
/// set, is the limit in place of both. The second value is the token limit the history
/// then holds the result to, so that it does not cut to the model's policy after all.
///
/// `around` is the length of what `Bash` writes around the output (the exit code, the
/// background notice, the directory notes): the output leaves room for it in the history's
/// budget, so that the history does not cut an output that was cut to fit already.
fn model_output(
    output: &ExecCommandToolOutput,
    limits: &bash::BashLimits,
    around: usize,
) -> (String, Option<usize>) {
    let (mut policy, history_policy) = match limits.max_output_length {
        Some(length) => {
            let policy = TruncationPolicy::Tokens(length.div_ceil(4));
            (policy, policy)
        }
        None => {
            let default = TruncationPolicy::Tokens(crate::unified_exec::resolve_max_tokens(
                /*max_tokens*/ None,
            ));
            let policy = if default.byte_budget() < output.truncation_policy.byte_budget() {
                default
            } else {
                output.truncation_policy
            };
            (policy, output.truncation_policy)
        }
    };
    // The history holds the whole result to this budget, which has room for the notice of
    // what was cut.
    let history_policy = with_serialization_allowance(history_policy);
    let room = history_policy.byte_budget().saturating_sub(around);
    let mut text = output
        .raw_output
        .render(Some(policy), output.original_token_count);
    while text.len() > room && policy.byte_budget() > 0 {
        let excess_bytes = text.len() - room;
        policy = match policy {
            TruncationPolicy::Bytes(bytes) => {
                TruncationPolicy::Bytes(bytes.saturating_sub(excess_bytes))
            }
            TruncationPolicy::Tokens(tokens) => TruncationPolicy::Tokens(
                tokens.saturating_sub(TruncationPolicy::Bytes(excess_bytes).token_budget().max(1)),
            ),
        };
        text = output
            .raw_output
            .render(Some(policy), output.original_token_count);
    }
    let history_token_limit = limits
        .max_output_length
        .map(|_| history_policy.token_budget());
    (text, history_token_limit)
}

/// What a code mode script receives from a `Bash` call: the fields of `tool_response`
/// (Claude Code's `stdout`, `stderr`, `interrupted`, `isImage`, `backgroundTaskId`), with
/// `exit_code` for a command that ended, and in `stdout` all of the output that was
/// collected, since a script reads it to work on it and hands the model what it chooses.
/// `BASH_MAX_OUTPUT_LENGTH`, when set, limits it as it limits what the model reads
/// (`limited`).
fn script_result(
    tool_response: &Value,
    output: &ExecCommandToolOutput,
    limits: &bash::BashLimits,
    limited: &str,
) -> Value {
    let mut result = tool_response.clone();
    if limits.max_output_length.is_none() {
        result["stdout"] = json!(bash::strip_empty_lines(
            &output
                .raw_output
                .render(/*policy*/ None, output.original_token_count)
        ));
    } else {
        result["stdout"] = json!(bash::strip_empty_lines(limited));
    }
    if let Some(exit_code) = output.exit_code {
        result["exit_code"] = json!(exit_code);
    }
    result
}

/// How a `Bash` call runs its command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BashRun {
    /// Until it exits or its timeout stops it.
    Foreground,
    /// Until it exits; at its timeout it is left running and the call returns.
    ForegroundThenBackground,
    /// `run_in_background`: the call returns at once.
    Background,
    /// `interactive`: in a terminal, typed into with `write_stdin`; the call returns at once.
    Interactive,
}

impl BashRun {
    /// Whether the directory the command ends in carries over. Not that of a command the
    /// call does not wait for, as in Claude Code.
    fn carries_directory(self) -> bool {
        matches!(self, Self::Foreground | Self::ForegroundThenBackground)
    }
}

/// The `exec_command` call a `Bash` call stands for.
struct ExecCall<'a> {
    /// The exec runtime that runs it.
    handler: &'a ExecCommandHandler,
    run: BashRun,
    /// The environment the command runs in.
    environment: &'a TurnEnvironment,
    /// Where the session's commands start, when the call's directory is followed.
    tracking: Option<Tracking>,
    /// The arguments handed to the exec runtime.
    payload: ToolPayload,
}

/// The directory a call starts its command in, when that is not the project.
fn start_directory(tracking: Option<&Tracking>) -> Option<&str> {
    tracking
        .and_then(|tracking| tracking.start.as_ref())
        .and_then(|start| start.as_path().to_str())
}

impl BashHandler {
    /// Reads a call's input and refuses what this turn does not offer, changing nothing.
    fn parse_call(&self, invocation: &ToolInvocation) -> Result<BashArgs, FunctionCallError> {
        let arguments = self.environment.arguments(BASH, invocation)?;
        let args = BashArgs::parse(arguments).map_err(|message| rejected(&message))?;
        if args.interactive == Some(true) && !self.interactive {
            return Err(rejected(bash::INTERACTIVE_UNAVAILABLE_MESSAGE));
        }
        if args.dangerously_disable_sandbox == Some(true) && args.additional_permissions.is_some() {
            return Err(rejected(bash::SANDBOX_REQUESTS_CONFLICT_MESSAGE));
        }
        Ok(args)
    }

    /// Works out the `exec_command` call for `args`: how the command runs, where it starts
    /// and the arguments of the exec runtime. Nothing is run, asked or recorded.
    fn exec_call<'a>(
        &'a self,
        invocation: &'a ToolInvocation,
        args: &BashArgs,
    ) -> Result<ExecCall<'a>, FunctionCallError> {
        let background_on_timeout = invocation
            .turn
            .config
            .mod_config
            .harness
            .background_on_timeout
            .unwrap_or_else(crate::config::refinements_default)
            && bash::backgrounds_on_timeout(&args.command);
        let (handler, run) = match &self.background {
            Some(background) if args.interactive == Some(true) => {
                (background, BashRun::Interactive)
            }
            Some(background) if args.run_in_background == Some(true) => {
                (background, BashRun::Background)
            }
            Some(background) if background_on_timeout => {
                (background, BashRun::ForegroundThenBackground)
            }
            _ => (&self.foreground, BashRun::Foreground),
        };
        let environment = selected_executor(
            &invocation.environments,
            &invocation.step_context.environments,
        )?;
        let tracking = Tracking::for_call(invocation, environment);
        let mut arguments =
            exec_command_arguments(args, run, start_directory(tracking.as_ref()), &self.limits);
        self.environment.pass_on(invocation, &mut arguments);
        Ok(ExecCall {
            handler,
            run,
            environment,
            tracking,
            payload: ToolPayload::Function {
                arguments: arguments.to_string(),
            },
        })
    }

    /// The time limit of a command `run` leaves running in the background, in this
    /// session: none where a person works in it; otherwise the `timeout` of a command
    /// started in the background, within the maximum, or the default, counted for a
    /// command moved there at its timeout from the move.
    fn background_time_limit(
        &self,
        invocation: &ToolInvocation,
        run: BashRun,
        args: &BashArgs,
    ) -> Option<u64> {
        let attendance = ClientAttendance::of_invocation(invocation);
        match run {
            BashRun::Background | BashRun::Interactive => {
                self.limits.background_limit_ms(attendance, args.timeout)
            }
            BashRun::ForegroundThenBackground => {
                self.limits.background_default_limit_ms(attendance)
            }
            BashRun::Foreground => None,
        }
    }

    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let args = self.parse_call(&invocation)?;
        let _permission =
            check_permission(&invocation, BASH, PermissionInput::Command(&args.command)).await?;
        let ExecCall {
            handler,
            run,
            environment,
            tracking,
            payload,
        } = self.exec_call(&invocation, &args)?;
        let workdir = start_directory(tracking.as_ref());
        // One left in the background at its timeout reports nothing either: its result has
        // no exit code.
        let report = tracking
            .as_ref()
            .filter(|_| run.carries_directory())
            .and_then(|tracking| tracking.request_report(&invocation.session, &invocation.call_id));
        request_zsh_prelude(&invocation.session, &invocation.call_id);
        let output = handler.run(delegated(&invocation, payload)).await;
        // The exec runtime took the request unless the command never ran.
        let _ = super::take_cwd_report(&invocation.session, &invocation.call_id);
        let _ = take_zsh_prelude(&invocation.session, &invocation.call_id);
        let (output, patch) = match output? {
            ExecCommandRun::Collected(output) => (output, None),
            // A patch the command would have written is shown as the command's output; its
            // hooks after the call are the patch's.
            ExecCommandRun::Patch(patch) => (patch.output.clone(), Some(patch)),
            ExecCommandRun::Aborted(aborted) => return Ok(boxed_tool_output(aborted)),
        };

        let exit_code = output.exit_code;
        let timeout_ms = self.limits.timeout_ms(args.timeout);
        // A script that calls `Bash` gets the result as an object, with all of the output.
        let for_script = matches!(invocation.source, ToolCallSource::CodeMode { .. });

        if let Some(session_id) = output.process_id {
            let id = session_id.to_string();
            let notice = |written: &str| match run {
                BashRun::ForegroundThenBackground => {
                    bash::moved_to_background_message(&id, timeout_ms, written)
                }
                BashRun::Foreground | BashRun::Background | BashRun::Interactive => {
                    bash::background_message_with_output(&id, written)
                }
            };
            let cwd_note = bash::changes_directory(&args.command).then(|| {
                let cwd = workdir
                    .map(str::to_string)
                    .unwrap_or_else(|| environment.cwd().inferred_native_path_string());
                bash::background_cwd_note(&cwd)
            });
            let time_limit = self.background_time_limit(&invocation, run, &args);
            let limit_note = time_limit.map(bash::background_time_limit_note);
            let around = notice("").len()
                + OUTPUT_HEADING_BYTES
                + cwd_note.as_ref().map_or(0, |note| note.len() + 1)
                + limit_note.as_ref().map_or(0, |note| note.len() + 1);
            // What the command wrote while the call watched it: a later read with
            // `write_stdin` gives only what comes after.
            let (text, history_token_limit) = model_output(&output, &self.limits, around);
            let mut message = notice(&text);
            if let Some(limit_note) = &limit_note {
                message = bash::with_note_before_output(&message, limit_note);
            }
            if let Some(cwd_note) = &cwd_note {
                message.push('\n');
                message.push_str(cwd_note);
            }
            if let Some(limit) = time_limit {
                stop_at_time_limit(&invocation, session_id, limit, &args).await;
            }
            let tool_response = json!({
                "stdout": bash::strip_empty_lines(&text),
                "stderr": "",
                "interrupted": false,
                "isImage": false,
                "backgroundTaskId": id,
            });
            let script_result =
                for_script.then(|| script_result(&tool_response, &output, &self.limits, &text));
            return Ok(boxed_tool_output(
                ClaudeToolOutput::new(message, tool_response)
                    .with_hook_cwd(output.tool_cwd.clone())
                    .with_history_token_limit(history_token_limit)
                    .with_code_mode_result(script_result),
            ));
        }

        // A one-shot run stopped at its timeout reports the exit code `timeout` itself uses.
        let timed_out = run == BashRun::Foreground && exit_code == Some(124);
        let finished = match (&tracking, &report) {
            (Some(tracking), Some((_directory, file))) if exit_code == Some(0) && !timed_out => {
                std::fs::read_to_string(file).ok().and_then(|contents| {
                    bash::recorded_cwd(&contents)
                        .map(|cwd| tracking.finish(&invocation.session, cwd))
                })
            }
            _ => None,
        }
        .unwrap_or_default();
        if let Some((old_cwd, new_cwd)) = finished.moved {
            crate::hook_runtime::run_cwd_changed_hooks(
                &invocation.session,
                &invocation.step_context.turn,
                old_cwd,
                new_cwd,
            )
            .await;
        }
        let reset = finished.reset_message;
        // The line that says how the command ended, and the note on the directory.
        let ended = bash::format_result(&bash::CommandRun {
            command: &args.command,
            output: "",
            exit_code,
            timed_out,
            timeout_ms,
        })
        .0;
        let around = ended.len() + 1 + reset.as_ref().map_or(0, |reset| reset.len() + 1);
        let (text, history_token_limit) = model_output(&output, &self.limits, around);
        let (mut model_text, is_error) = bash::format_result(&bash::CommandRun {
            command: &args.command,
            output: &text,
            exit_code,
            timed_out,
            timeout_ms,
        });
        let stdout = bash::strip_empty_lines(&text);
        if let Some(reset) = &reset {
            if stdout.is_empty() && !is_error {
                model_text = reset.clone();
            } else {
                model_text.push('\n');
                model_text.push_str(reset);
            }
        }
        let tool_response = json!({
            "stdout": stdout,
            "stderr": reset.unwrap_or_default(),
            "interrupted": timed_out,
            "isImage": false,
        });
        let script_result =
            for_script.then(|| script_result(&tool_response, &output, &self.limits, &text));
        let result = if is_error {
            ClaudeToolOutput::error(model_text, tool_response)
        } else {
            ClaudeToolOutput::new(model_text, tool_response)
        };
        // Hooks after the command get the directory it ran in, as those before it do.
        let result = result
            .with_hook_cwd(output.tool_cwd.clone())
            .with_history_token_limit(history_token_limit)
            .with_code_mode_result(script_result);
        Ok(match patch {
            Some(patch) => boxed_tool_output(InterceptedPatchResult { result, patch }),
            None => boxed_tool_output(result),
        })
    }
}

/// Stops the background command `process_id` when `limit_ms` has passed, killing its process
/// group, and tells the model in Claude Code's words, naming the command by its
/// `description`.
async fn stop_at_time_limit(
    invocation: &ToolInvocation,
    process_id: i32,
    limit_ms: u64,
    args: &BashArgs,
) {
    let description = args
        .description
        .as_deref()
        .map(str::trim)
        .filter(|description| !description.is_empty())
        .unwrap_or(&args.command);
    let notice = crate::context::BackgroundCommandNotification {
        session_id: process_id.to_string(),
        command: args.command.clone(),
        exit_code: None,
        failure: None,
        time_limit_notice: Some(bash::background_time_limit_notice(description)),
    };
    crate::unified_exec::stop_at_time_limit(
        &invocation.session,
        process_id,
        std::time::Duration::from_millis(limit_ms),
        crate::context::ContextualUserFragment::into(notice),
    )
    .await;
}

/// A `Bash` call whose command was intercepted as an `apply_patch`: the model sees the
/// call's own result, and the hooks after it see the patch, as under `exec_command`.
struct InterceptedPatchResult {
    result: ClaudeToolOutput,
    patch: InterceptedApplyPatchOutput,
}

impl ToolOutput for InterceptedPatchResult {
    fn log_output(&self) -> String {
        self.result.log_output()
    }

    fn success_for_logging(&self) -> bool {
        self.result.success_for_logging()
    }

    fn fallback_token_limit_override(&self) -> Option<usize> {
        self.result.fallback_token_limit_override()
    }

    fn to_response_item(&self, call_id: &str, payload: &ToolPayload) -> ResponseInputItem {
        self.result.to_response_item(call_id, payload)
    }

    fn code_mode_result(&self, payload: &ToolPayload) -> CodeModeToolResult {
        self.result.code_mode_result(payload)
    }

    fn committed_tool_name(&self) -> Option<&str> {
        self.patch.committed_tool_name()
    }

    fn post_tool_use_id(&self, call_id: &str) -> String {
        self.patch.post_tool_use_id(call_id)
    }

    fn post_tool_use_cwd(&self) -> Option<PathUri> {
        self.patch.post_tool_use_cwd()
    }

    fn post_tool_use_input(&self, payload: &ToolPayload) -> Option<Value> {
        self.patch.post_tool_use_input(payload)
    }

    fn post_tool_use_response(&self, call_id: &str, payload: &ToolPayload) -> Option<Value> {
        self.patch.post_tool_use_response(call_id, payload)
    }
}

/// `Bash` calls whose command the exec runtime starts with
/// [`bash::ZSH_PRELUDE`] when zsh runs it, by call id.
#[derive(Default)]
struct ZshPreludes(Mutex<HashSet<String>>);

fn request_zsh_prelude(session: &Session, call_id: &str) {
    session
        .services
        .session_extension_data
        .get_or_init::<ZshPreludes>(ZshPreludes::default)
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(call_id.to_string());
}

/// Whether the command of `call_id` is a `Bash` call's, to be started with
/// [`bash::ZSH_PRELUDE`] when zsh runs it; takes the request.
pub(crate) fn take_zsh_prelude(session: &Session, call_id: &str) -> bool {
    session
        .services
        .session_extension_data
        .get_or_init::<ZshPreludes>(ZshPreludes::default)
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(call_id)
}

#[cfg(test)]
pub(super) fn exec_command_arguments_for_test(arguments: &str, background: bool) -> Value {
    let args = serde_json::from_str(arguments)
        .map_err(|err| err.to_string())
        .and_then(BashArgs::parse)
        .unwrap_or_else(|err| panic!("invalid Bash arguments: {err}"));
    exec_command_arguments(
        &args,
        if background {
            BashRun::Background
        } else {
            BashRun::Foreground
        },
        /*workdir*/ None,
        &bash::BashLimits::default(),
    )
}

/// The spec of `Bash` registered with `options`, with Claude Code's default limits.
#[cfg(test)]
pub(super) fn spec_for_test(options: ExecCommandHandlerOptions) -> ToolSpec {
    BashHandler::new(
        options,
        /*unified_exec*/ true,
        bash::BashLimits::default(),
        bash::GitInstructions::default(),
    )
    .spec()
}

#[cfg(test)]
#[path = "bash_tests.rs"]
mod tests;
