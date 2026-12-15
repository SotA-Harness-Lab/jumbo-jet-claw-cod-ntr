// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Runs the shell commands of a Claude Code skill (```` ```! ```` blocks and inline
//! ``!`command` ``) as the skill is invoked, as Claude Code runs them: each one is a call of
//! the `Bash` tool, through Claude Code's permission rules (with the skill's `allowed-tools`
//! allowed), Codex's approval policy and its sandbox, and nobody is asked. A command that
//! would be asked about is refused, and so is its retry outside the sandbox; in auto mode
//! (approvals reviewed automatically) the model is told to run it itself instead. `PreToolUse`
//! hooks do not run for these calls.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::Weak;

use codex_claude_compat::ShellOutcome;
use codex_claude_compat::SkillShellHost;
use codex_claude_compat::SkillShellRunner;
use codex_claude_compat::StepSkillShell;
use codex_claude_compat::tools::BASH;
use codex_protocol::config_types::ApprovalsReviewer;
use codex_tool_call_id::ToolCallId;
use codex_tools::ToolName;
use futures::FutureExt;
use futures::future::BoxFuture;
use serde_json::Value;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::PermissionInput;
use super::check_permission;
use crate::session::session::Session;
use crate::session::step_context::StepContext;
use crate::tools::context::ToolCallSource;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::sandboxing::ExecApprovalRequirement;

/// Claude Code's message for a command that needs an approval nobody is asked for.
const NOT_GRANTED_MESSAGE: &str =
    codex_prompt_texts::text!("core/tools/claude/skill_shell/not_granted.md");

/// The skills' commands in flight, by call id.
#[derive(Default)]
struct SkillShellCalls(Mutex<HashMap<String, SkillShellCall>>);

struct SkillShellCall {
    /// The permission rules the skill's `allowed-tools` grant.
    grants: Vec<String>,
    /// Why the command was refused instead of being asked about.
    refused: Option<String>,
}

impl SkillShellCalls {
    fn of(session: &Session) -> Arc<Self> {
        session
            .services
            .session_extension_data
            .get_or_init::<SkillShellCalls>(SkillShellCalls::default)
    }
}

/// Keeps a command's call registered until it is over.
struct RegisteredCall {
    session: Arc<Session>,
    call_id: String,
}

impl RegisteredCall {
    fn new(session: &Arc<Session>, call_id: &str, grants: Vec<String>) -> Self {
        SkillShellCalls::of(session)
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                call_id.to_string(),
                SkillShellCall {
                    grants,
                    refused: None,
                },
            );
        Self {
            session: Arc::clone(session),
            call_id: call_id.to_string(),
        }
    }

    fn refused(&self) -> Option<String> {
        SkillShellCalls::of(&self.session)
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&self.call_id)
            .and_then(|call| call.refused.clone())
    }
}

impl Drop for RegisteredCall {
    fn drop(&mut self) {
        SkillShellCalls::of(&self.session)
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.call_id);
    }
}

/// The permission rules the `allowed-tools` of the skill grant, when `call_id` runs one of
/// its commands.
pub(super) fn granted_tools(session: &Session, call_id: &str) -> Vec<String> {
    SkillShellCalls::of(session)
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(call_id)
        .map(|call| call.grants.clone())
        .unwrap_or_default()
}

/// `requirement` for the call `call_id`, refused where it would ask when the call runs a
/// skill's command.
pub(super) fn without_asking(
    session: &Session,
    call_id: &str,
    requirement: ExecApprovalRequirement,
) -> ExecApprovalRequirement {
    let reason = match &requirement {
        ExecApprovalRequirement::NeedsApproval { reason, .. }
        | ExecApprovalRequirement::NeedsHumanApproval { reason } => reason.clone(),
        ExecApprovalRequirement::Skip { .. } | ExecApprovalRequirement::Forbidden { .. } => {
            return requirement;
        }
    };
    let calls = SkillShellCalls::of(session);
    let mut calls = calls.0.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(call) = calls.get_mut(call_id) else {
        return requirement;
    };
    let reason = reason.unwrap_or_else(|| NOT_GRANTED_MESSAGE.to_string());
    call.refused = Some(reason.clone());
    ExecApprovalRequirement::Forbidden { reason }
}

/// Whether the call `call_id` runs a skill's command, whose retry outside the sandbox is
/// not asked about: it is refused, for `reason`.
pub(crate) fn refuse_retry(session: &Session, call_id: &str, reason: &str) -> bool {
    let calls = SkillShellCalls::of(session);
    let mut calls = calls.0.lock().unwrap_or_else(PoisonError::into_inner);
    match calls.get_mut(call_id) {
        Some(call) => {
            call.refused = Some(reason.to_string());
            true
        }
        None => false,
    }
}

/// Runs a skill's commands as calls of the `Bash` tool of a step.
pub(crate) struct SkillShell {
    session: Arc<Session>,
    step_context: Arc<StepContext>,
    cancellation_token: CancellationToken,
    bash: Option<Arc<dyn CoreToolRuntime>>,
    /// The permission rules the skill's `allowed-tools` grant.
    grants: Vec<String>,
    /// Whether a command that needs an approval is left to the model.
    deferrable: bool,
}

impl SkillShell {
    /// The runner of the commands of a skill whose `allowed-tools` grant `grants`. In auto
    /// mode a command that needs an approval is left to the model, unless `forked_agent`: the
    /// skill runs in a subagent of a type it names, which could not be told.
    pub(crate) fn new(
        session: &Arc<Session>,
        step_context: &Arc<StepContext>,
        cancellation_token: &CancellationToken,
        grants: Vec<String>,
        forked_agent: bool,
    ) -> Self {
        let bash = step_context
            .tool_router
            .registered_tool(&ToolName::plain(BASH))
            .map(|tool| Arc::clone(&tool.runtime));
        let deferrable = !forked_agent
            && bash.is_some()
            && step_context.settings.approvals_reviewer() == ApprovalsReviewer::AutoReview;
        Self {
            session: Arc::clone(session),
            step_context: Arc::clone(step_context),
            cancellation_token: cancellation_token.clone(),
            bash,
            grants,
            deferrable,
        }
    }

    /// `text` with its commands' output in their place, or the message that stops the
    /// invocation. With `disableSkillShellExecution` set nothing is run.
    pub(crate) async fn expand(&self, text: &str) -> Result<String, String> {
        if !text.contains("!`") && !text.contains("```!") {
            return Ok(text.to_string());
        }
        let disabled = shell_execution_disabled(self.step_context.turn.config.cwd.as_path());
        codex_claude_compat::expand_shell_commands(text, self, disabled).await
    }

    async fn run_command(&self, command: &str) -> ShellOutcome {
        let Some(bash) = &self.bash else {
            return ShellOutcome::NotPermitted {
                message: None,
                deferrable: false,
            };
        };
        let call_id = format!("skill-shell-{}", uuid::Uuid::new_v4());
        let payload = ToolPayload::Function {
            arguments: json!({ "command": command }).to_string(),
        };
        let mut invocation = ToolInvocation {
            session: Arc::clone(&self.session),
            turn: Arc::clone(&self.step_context.turn),
            step_context: Arc::clone(&self.step_context),
            cancellation_token: self.cancellation_token.clone(),
            tracker: Default::default(),
            call_id: ToolCallId::from(call_id.clone()),
            tool_name: ToolName::plain(BASH),
            source: ToolCallSource::Direct,
            payload: payload.clone(),
            native_call: None,
            environments: Default::default(),
        };
        invocation.environments = match bash.environments_for_input(&invocation) {
            Ok(environments) => environments,
            Err(err) => return ShellOutcome::Error(err.to_string()),
        };
        let registered = RegisteredCall::new(&self.session, &call_id, self.grants.clone());
        // A deny rule refuses the command before it runs, with its message.
        match check_permission(&invocation, BASH, PermissionInput::Command(command)).await {
            Ok(guard) => drop(guard),
            Err(err) => {
                return ShellOutcome::NotPermitted {
                    message: Some(err.to_string()),
                    deferrable: false,
                };
            }
        }
        let result = bash.handle(invocation).await;
        if let Some(reason) = registered.refused() {
            return ShellOutcome::NotPermitted {
                message: Some(reason),
                deferrable: self.deferrable,
            };
        }
        if self.cancellation_token.is_cancelled() {
            return ShellOutcome::Interrupted;
        }
        let output = match result {
            Ok(output) => output,
            Err(err) => return ShellOutcome::Error(err.to_string()),
        };
        let response = output
            .post_tool_use_response(&call_id, &payload)
            .unwrap_or(Value::Null);
        if response["interrupted"] == Value::Bool(true) {
            return ShellOutcome::Interrupted;
        }
        if !output.success_for_logging() {
            let stdout = response["stdout"].as_str().unwrap_or_default().trim();
            return ShellOutcome::Failed(stdout.to_string());
        }
        ShellOutcome::Output(output.log_output())
    }
}

impl SkillShellRunner for SkillShell {
    fn run<'a>(&'a self, command: &'a str) -> BoxFuture<'a, ShellOutcome> {
        self.run_command(command).boxed()
    }
}

/// Runs the commands of the skills the user invokes as `/<name>` at the start of a turn, as
/// calls of the `Bash` tool of the turn's first step. It holds the step and its session
/// weakly, since the step's own extension data keeps it.
pub(crate) struct StepShellHost {
    session: Weak<Session>,
    step_context: Weak<StepContext>,
    cancellation_token: CancellationToken,
}

impl StepShellHost {
    pub(crate) fn for_step(
        session: &Arc<Session>,
        step_context: &Arc<StepContext>,
        cancellation_token: &CancellationToken,
    ) -> StepSkillShell {
        StepSkillShell(Arc::new(Self {
            session: Arc::downgrade(session),
            step_context: Arc::downgrade(step_context),
            cancellation_token: cancellation_token.clone(),
        }))
    }
}

impl SkillShellHost for StepShellHost {
    fn expand<'a>(
        &'a self,
        text: &'a str,
        grants: Vec<String>,
    ) -> BoxFuture<'a, Result<String, String>> {
        async move {
            let (Some(session), Some(step_context)) =
                (self.session.upgrade(), self.step_context.upgrade())
            else {
                return Ok(text.to_string());
            };
            SkillShell::new(
                &session,
                &step_context,
                &self.cancellation_token,
                grants,
                /*forked_agent*/ false,
            )
            .expand(text)
            .await
        }
        .boxed()
    }
}

/// `disableSkillShellExecution` of Claude Code's settings files for a session in `cwd`.
fn shell_execution_disabled(cwd: &std::path::Path) -> bool {
    // Unit tests never read the real home directory's Claude Code settings.
    if cfg!(test) {
        return false;
    }
    let home = dirs::home_dir();
    let claude_home = codex_claude_compat::user_config_dir();
    let settings =
        codex_claude_compat::settings_paths(claude_home.as_deref(), home.as_deref(), Some(cwd))
            .iter()
            .filter_map(|path| codex_claude_compat::read_settings(path).ok().flatten())
            .collect::<Vec<_>>();
    codex_claude_compat::shell_execution_disabled(settings.iter())
}
