// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code hook events that Codex's own hook configuration does not have:
//! `Notification`, `PostToolUseFailure`, `StopFailure`, `CwdChanged`, `ConfigChange`,
//! `Elicitation`, `ElicitationResult` and `InstructionsLoaded`.
//!
//! They are read from Claude Code's settings files and receive Claude Code's input shapes.
//! They run outside the transcript. `PostToolUseFailure` can send the model additional
//! context, command feedback or a judge's reason; `ConfigChange` can keep an edit of the
//! settings from taking effect; `Elicitation` can answer an MCP server's request for the user,
//! and `ElicitationResult` can change or block the user's answer.

use std::path::Path;
use std::path::PathBuf;

use codex_protocol::ThreadId;
use codex_protocol::protocol::CodexErrorInfo;
use codex_protocol::protocol::HookEventName;
use codex_protocol::protocol::HookExecutionMode;
use codex_utils_absolute_path::AbsolutePathBuf;
use serde_json::Value;
use serde_json::json;

use super::common;
use crate::engine::ClaudeHooksEngine;
use crate::engine::ConfiguredHandler;
use crate::engine::HandlerRunResult;
use crate::engine::dispatcher;
use crate::output_spill::AdditionalContext;

/// A Claude Code hook event that Codex's own configuration does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClaudeOnlyEvent {
    /// Codex waits for the user: an approval prompt, an MCP elicitation, a subagent's
    /// prompt, or the next prompt after a turn.
    Notification,
    /// A tool call failed, including a shell command that exited with a non-zero code.
    PostToolUseFailure,
    /// A turn ended on an error from the model provider instead of an answer.
    StopFailure,
    /// A `Bash` command of the main session changed the directory the next one starts in.
    CwdChanged,
    /// One of Claude Code's settings files changed during the session.
    ConfigChange,
    /// An MCP server asks the user for input.
    Elicitation,
    /// The user answered an MCP server's request, before the answer is sent.
    ElicitationResult,
    /// An instruction file (`CLAUDE.md`, `CLAUDE.local.md`, a rule) went into the context.
    InstructionsLoaded,
}

impl ClaudeOnlyEvent {
    pub(crate) const ALL: [Self; 8] = [
        Self::Notification,
        Self::PostToolUseFailure,
        Self::StopFailure,
        Self::CwdChanged,
        Self::ConfigChange,
        Self::Elicitation,
        Self::ElicitationResult,
        Self::InstructionsLoaded,
    ];

    /// The event's name in Claude Code's settings and in `hook_event_name`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Notification => "Notification",
            Self::PostToolUseFailure => "PostToolUseFailure",
            Self::StopFailure => "StopFailure",
            Self::CwdChanged => "CwdChanged",
            Self::ConfigChange => "ConfigChange",
            Self::Elicitation => "Elicitation",
            Self::ElicitationResult => "ElicitationResult",
            Self::InstructionsLoaded => "InstructionsLoaded",
        }
    }

    /// Whether Claude Code matches the event's handlers against anything; a `matcher` on an
    /// event without one is ignored.
    pub(crate) fn has_matcher(self) -> bool {
        self != Self::CwdChanged
    }

    /// The Codex event whose name a handler of this event carries internally. It never
    /// reaches a hook's stdin or the UI.
    pub(crate) fn stand_in(self) -> HookEventName {
        match self {
            Self::Notification => HookEventName::PermissionRequest,
            Self::PostToolUseFailure => HookEventName::PostToolUse,
            Self::StopFailure | Self::ConfigChange | Self::InstructionsLoaded => {
                HookEventName::Stop
            }
            Self::CwdChanged => HookEventName::PostToolUse,
            Self::Elicitation | Self::ElicitationResult => HookEventName::PermissionRequest,
        }
    }
}

/// A handler of a Claude-only event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClaudeOnlyHandler {
    pub event: ClaudeOnlyEvent,
    pub handler: ConfiguredHandler,
}

/// Codex is waiting for the user.
#[derive(Debug, Clone)]
pub struct NotificationRequest {
    pub session_id: ThreadId,
    pub cwd: AbsolutePathBuf,
    pub transcript_path: Option<PathBuf>,
    pub permission_mode: String,
    /// Claude Code's notification type, matched by the handlers' matchers:
    /// `permission_prompt`, `elicitation_dialog`, `elicitation_url_dialog`, `idle_prompt` or
    /// `agent_needs_input`.
    pub notification_type: String,
    pub message: String,
    pub title: Option<String>,
}

/// A tool call failed.
#[derive(Debug, Clone)]
pub struct PostToolUseFailureRequest {
    pub session_id: ThreadId,
    pub cwd: AbsolutePathBuf,
    pub transcript_path: Option<PathBuf>,
    pub permission_mode: String,
    pub tool_name: String,
    pub matcher_aliases: Vec<String>,
    pub tool_use_id: String,
    pub tool_input: Value,
    /// What went wrong, as the model sees it; for a shell command, `Exit code N` and its output.
    pub error: String,
    pub is_interrupt: bool,
}

#[derive(Debug, Default)]
pub struct PostToolUseFailureOutcome {
    pub additional_contexts: Vec<crate::HookContext>,
}

/// A turn ended on an error instead of an answer.
#[derive(Debug, Clone)]
pub struct StopFailureRequest {
    pub session_id: ThreadId,
    pub cwd: AbsolutePathBuf,
    pub transcript_path: Option<PathBuf>,
    pub permission_mode: String,
    /// Claude Code's error kind, matched by the handlers' matchers; see [`stop_failure_error`].
    pub error: String,
    pub error_details: Option<String>,
    pub last_assistant_message: Option<String>,
}

/// The fields every Claude-only event's input starts with.
#[derive(Debug, Clone)]
pub struct ClaudeOnlyCommon {
    pub session_id: ThreadId,
    pub cwd: AbsolutePathBuf,
    pub transcript_path: Option<PathBuf>,
    pub permission_mode: String,
}

/// A `Bash` command changed the directory the session's next one starts in.
#[derive(Debug, Clone)]
pub struct CwdChangedRequest {
    pub common: ClaudeOnlyCommon,
    pub old_cwd: AbsolutePathBuf,
    pub new_cwd: AbsolutePathBuf,
}

/// A settings file changed. `source` is Claude Code's name for its kind, matched by the
/// handlers' matchers: `user_settings`, `project_settings` or `local_settings`.
#[derive(Debug, Clone)]
pub struct ConfigChangeRequest {
    pub common: ClaudeOnlyCommon,
    pub source: String,
    pub file_path: PathBuf,
}

/// An MCP server's request for the user's input.
#[derive(Debug, Clone)]
pub struct ElicitationHookRequest {
    pub common: ClaudeOnlyCommon,
    pub mcp_server_name: String,
    pub message: String,
    /// `form` or `url`.
    pub mode: Option<String>,
    pub url: Option<String>,
    pub elicitation_id: Option<String>,
    pub requested_schema: Option<Value>,
}

/// The user's answer to an MCP server's request, before it is sent.
#[derive(Debug, Clone)]
pub struct ElicitationResultRequest {
    pub common: ClaudeOnlyCommon,
    pub mcp_server_name: String,
    /// `accept`, `decline` or `cancel`.
    pub action: String,
    pub content: Option<Value>,
    pub mode: Option<String>,
    pub elicitation_id: Option<String>,
}

/// An instruction file went into the context. `memory_type` is Claude Code's name for its
/// kind (`User`, `Project`, `Local` or `Managed`); `load_reason`, matched by the handlers'
/// matchers, says why: `session_start`, `nested_traversal`, `path_glob_match`, `include` or
/// `compact`.
#[derive(Debug, Clone)]
pub struct InstructionsLoadedRequest {
    pub common: ClaudeOnlyCommon,
    pub file_path: PathBuf,
    pub memory_type: String,
    pub load_reason: String,
    /// The `paths:` of a rule loaded for a file they match.
    pub globs: Option<Vec<String>>,
    /// The file whose reading brought the instruction file in.
    pub trigger_file_path: Option<PathBuf>,
    /// The file whose `@` import brought the instruction file in.
    pub parent_file_path: Option<PathBuf>,
}

/// What `Elicitation` or `ElicitationResult` hooks answer in place of the user.
#[derive(Debug, Clone, PartialEq)]
pub enum ElicitationAnswer {
    Accept(Option<Value>),
    Decline,
    Cancel,
}

/// Claude Code's name for the kind of error that ended a turn (`rate_limit`, `server_error`,
/// ...), which `StopFailure` hooks receive as `error` and match against.
pub fn stop_failure_error(info: &CodexErrorInfo) -> &'static str {
    match info {
        CodexErrorInfo::Unauthorized => "authentication_failed",
        CodexErrorInfo::UsageLimitExceeded | CodexErrorInfo::SessionBudgetExceeded => {
            "billing_error"
        }
        CodexErrorInfo::RateLimitExceeded => "rate_limit",
        CodexErrorInfo::BadRequest
        | CodexErrorInfo::InvalidPrompt
        | CodexErrorInfo::ContextWindowExceeded
        | CodexErrorInfo::ModelNotFound => "invalid_request",
        CodexErrorInfo::ServerOverloaded
        | CodexErrorInfo::InternalServerError
        | CodexErrorInfo::FlexUnavailable
        | CodexErrorInfo::PolicyCapacityUnavailable
        | CodexErrorInfo::HttpConnectionFailed { .. }
        | CodexErrorInfo::ResponseStreamConnectionFailed { .. }
        | CodexErrorInfo::ResponseStreamDisconnected { .. }
        | CodexErrorInfo::ResponseTooManyFailedAttempts { .. } => "server_error",
        _ => "unknown",
    }
}

impl ClaudeHooksEngine {
    pub(crate) fn has_claude_only_handlers(&self, event: ClaudeOnlyEvent) -> bool {
        self.claude_only_handlers
            .iter()
            .any(|handler| handler.event == event)
    }

    /// The handlers of `event` matching one of `matcher_inputs`. `tool_call` is the input of
    /// the tool call the event is about and the directory it was made in; without one,
    /// handlers with an `if` condition stay out.
    fn select_claude_only(
        &self,
        event: ClaudeOnlyEvent,
        matcher_inputs: &[&str],
        tool_call: Option<(&Value, &Path)>,
    ) -> Vec<ConfiguredHandler> {
        self.claude_only_handlers
            .iter()
            .filter(|handler| handler.event == event)
            .filter(|handler| {
                matcher_inputs.iter().any(|input| {
                    common::matches_matcher(handler.handler.matcher.as_ref(), Some(*input))
                })
            })
            .filter(|handler| {
                dispatcher::condition_covers(&handler.handler, matcher_inputs, tool_call)
            })
            .map(|handler| handler.handler.clone())
            .collect()
    }

    /// Starts the `Notification` hooks in the background, so that the prompt the user is
    /// waiting for is not held up by them.
    pub(crate) fn spawn_notification(&self, request: NotificationRequest) {
        let handlers = self.select_claude_only(
            ClaudeOnlyEvent::Notification,
            &[request.notification_type.as_str()],
            /*tool_call*/ None,
        );
        if handlers.is_empty() {
            return;
        }
        let input = notification_input(&request);
        self.spawn_all(handlers, input, request.cwd);
    }

    /// Starts the `StopFailure` hooks in the background; Claude Code does not wait for them
    /// either, and their output is ignored.
    pub(crate) fn spawn_stop_failure(&self, request: StopFailureRequest) {
        let handlers = self.select_claude_only(
            ClaudeOnlyEvent::StopFailure,
            &[request.error.as_str()],
            /*tool_call*/ None,
        );
        if handlers.is_empty() {
            return;
        }
        let input = stop_failure_input(&request);
        self.spawn_all(handlers, input, request.cwd);
    }

    /// Runs the `PostToolUseFailure` hooks and collects what they have to tell the model.
    pub(crate) async fn run_post_tool_use_failure(
        &self,
        request: PostToolUseFailureRequest,
    ) -> PostToolUseFailureOutcome {
        let matcher_inputs = common::matcher_inputs(&request.tool_name, &request.matcher_aliases);
        let handlers = self.select_claude_only(
            ClaudeOnlyEvent::PostToolUseFailure,
            &matcher_inputs,
            Some((&request.tool_input, request.cwd.as_path())),
        );
        if handlers.is_empty() {
            return PostToolUseFailureOutcome::default();
        }
        let input = post_tool_use_failure_input(&request);
        let (background, foreground): (Vec<_>, Vec<_>) = handlers
            .into_iter()
            .partition(|handler| handler.execution_mode() == HookExecutionMode::Async);
        if !background.is_empty() {
            self.spawn_all(background, input.clone(), request.cwd.clone());
        }
        let results = futures::future::join_all(foreground.iter().map(|handler| {
            dispatcher::execute_handler(
                self,
                handler,
                &input,
                request.cwd.as_path(),
                /*metadata*/ None,
            )
        }))
        .await;
        let additional_contexts = foreground
            .iter()
            .zip(results)
            .filter_map(|(handler, result)| {
                post_tool_use_failure_context(&result).map(|text| AdditionalContext {
                    context: crate::HookContext {
                        payload: crate::HookContextPayload::Text(text),
                        metadata: result.context_metadata.clone(),
                    },
                    limit: handler.additional_context_limit,
                })
            })
            .collect();
        PostToolUseFailureOutcome {
            additional_contexts: self
                .command_runtime
                .output_spiller()
                .maybe_spill_additional_contexts(additional_contexts)
                .await,
        }
    }

    /// Runs the `CwdChanged` hooks, waiting for them: what they write to `CLAUDE_ENV_FILE`
    /// is for the next command. Their output is ignored; they cannot keep the change.
    pub(crate) async fn run_cwd_changed(&self, request: CwdChangedRequest) {
        let handlers =
            self.select_claude_only(ClaudeOnlyEvent::CwdChanged, &[""], /*tool_call*/ None);
        let input = with_common(
            ClaudeOnlyEvent::CwdChanged,
            &request.common,
            json!({
                "old_cwd": request.old_cwd.display().to_string(),
                "new_cwd": request.new_cwd.display().to_string(),
            }),
        );
        self.run_claude_only(handlers, &input, &request.common.cwd)
            .await;
    }

    /// Runs the `ConfigChange` hooks; `true` when one of them blocks the change, by exit code
    /// 2 or `"decision": "block"`. What blocks a change is shown to nobody.
    pub(crate) async fn run_config_change(&self, request: ConfigChangeRequest) -> bool {
        let handlers = self.select_claude_only(
            ClaudeOnlyEvent::ConfigChange,
            &[request.source.as_str()],
            /*tool_call*/ None,
        );
        let input = with_common(
            ClaudeOnlyEvent::ConfigChange,
            &request.common,
            json!({
                "source": request.source,
                "file_path": request.file_path.display().to_string(),
            }),
        );
        self.run_claude_only(handlers, &input, &request.common.cwd)
            .await
            .iter()
            .any(blocks)
    }

    /// Runs the `Elicitation` hooks: their answer, when one answers for the user.
    pub(crate) async fn run_elicitation(
        &self,
        request: ElicitationHookRequest,
    ) -> Option<ElicitationAnswer> {
        let handlers = self.select_claude_only(
            ClaudeOnlyEvent::Elicitation,
            &[request.mcp_server_name.as_str()],
            /*tool_call*/ None,
        );
        let mut fields = json!({
            "mcp_server_name": request.mcp_server_name,
            "message": request.message,
        });
        insert_some(&mut fields, "mode", request.mode.map(Value::String));
        insert_some(&mut fields, "url", request.url.map(Value::String));
        insert_some(
            &mut fields,
            "elicitation_id",
            request.elicitation_id.map(Value::String),
        );
        insert_some(&mut fields, "requested_schema", request.requested_schema);
        let input = with_common(ClaudeOnlyEvent::Elicitation, &request.common, fields);
        let results = self
            .run_claude_only(handlers, &input, &request.common.cwd)
            .await;
        elicitation_answer(&results)
    }

    /// Runs the `ElicitationResult` hooks: the answer that replaces the user's, when one
    /// changes or blocks it.
    pub(crate) async fn run_elicitation_result(
        &self,
        request: ElicitationResultRequest,
    ) -> Option<ElicitationAnswer> {
        let handlers = self.select_claude_only(
            ClaudeOnlyEvent::ElicitationResult,
            &[request.mcp_server_name.as_str()],
            /*tool_call*/ None,
        );
        let mut fields = json!({
            "mcp_server_name": request.mcp_server_name,
            "action": request.action,
        });
        insert_some(&mut fields, "content", request.content);
        insert_some(&mut fields, "mode", request.mode.map(Value::String));
        insert_some(
            &mut fields,
            "elicitation_id",
            request.elicitation_id.map(Value::String),
        );
        let input = with_common(ClaudeOnlyEvent::ElicitationResult, &request.common, fields);
        let results = self
            .run_claude_only(handlers, &input, &request.common.cwd)
            .await;
        elicitation_answer(&results)
    }

    /// Starts the `InstructionsLoaded` hooks in the background. They are for observing what
    /// was loaded: Claude Code waits for none of them and ignores their output.
    pub(crate) fn spawn_instructions_loaded(&self, request: InstructionsLoadedRequest) {
        let handlers = self.select_claude_only(
            ClaudeOnlyEvent::InstructionsLoaded,
            &[request.load_reason.as_str()],
            /*tool_call*/ None,
        );
        if handlers.is_empty() {
            return;
        }
        let mut fields = json!({
            "file_path": request.file_path.display().to_string(),
            "memory_type": request.memory_type,
            "load_reason": request.load_reason,
        });
        insert_some(
            &mut fields,
            "globs",
            request
                .globs
                .map(|globs| Value::Array(globs.into_iter().map(Value::String).collect())),
        );
        insert_some(
            &mut fields,
            "trigger_file_path",
            request
                .trigger_file_path
                .map(|path| Value::String(path.display().to_string())),
        );
        insert_some(
            &mut fields,
            "parent_file_path",
            request
                .parent_file_path
                .map(|path| Value::String(path.display().to_string())),
        );
        let input = with_common(ClaudeOnlyEvent::InstructionsLoaded, &request.common, fields);
        self.spawn_all(handlers, input, request.common.cwd);
    }

    /// Runs `handlers`, the ones marked `async` in the background; the results of the others.
    async fn run_claude_only(
        &self,
        handlers: Vec<ConfiguredHandler>,
        input: &Value,
        cwd: &AbsolutePathBuf,
    ) -> Vec<HandlerRunResult> {
        if handlers.is_empty() {
            return Vec::new();
        }
        let (background, foreground): (Vec<_>, Vec<_>) = handlers
            .into_iter()
            .partition(|handler| handler.execution_mode() == HookExecutionMode::Async);
        if !background.is_empty() {
            self.spawn_all(background, input.clone(), cwd.clone());
        }
        let results = futures::future::join_all(foreground.iter().map(|handler| {
            dispatcher::execute_handler(self, handler, input, cwd.as_path(), /*metadata*/ None)
        }))
        .await;
        for (handler, result) in foreground.iter().zip(&results) {
            if let Some(error) = &result.error {
                tracing::warn!(source_path = %handler.source_path, %error, "Claude Code hook failed");
            }
        }
        results
    }

    fn spawn_all(&self, handlers: Vec<ConfiguredHandler>, input: Value, cwd: AbsolutePathBuf) {
        let engine = self.clone();
        self.command_runtime.schedule_async_task(async move {
            futures::future::join_all(
                handlers
                    .iter()
                    .map(|handler| run_ignoring_output(&engine, handler, &input, cwd.as_path())),
            )
            .await;
        });
    }
}

async fn run_ignoring_output(
    engine: &ClaudeHooksEngine,
    handler: &ConfiguredHandler,
    input: &Value,
    cwd: &Path,
) {
    let result = dispatcher::execute_handler(engine, handler, input, cwd, /*metadata*/ None).await;
    if let Some(error) = result.error {
        tracing::warn!(source_path = %handler.source_path, %error, "Claude Code hook failed");
    }
}

/// The context a `PostToolUseFailure` handler gives the model: `additionalContext` of its
/// JSON output on exit code 0, its stderr on exit code 2, as in Claude Code.
fn post_tool_use_failure_context(result: &HandlerRunResult) -> Option<String> {
    if result.error.is_some() {
        return None;
    }
    match result.exit_code {
        Some(0) => serde_json::from_str::<Value>(result.stdout.trim())
            .ok()?
            .pointer("/hookSpecificOutput/additionalContext")?
            .as_str()
            .and_then(common::trimmed_non_empty),
        Some(2) => common::trimmed_non_empty(&result.stderr),
        _ => None,
    }
}

/// The JSON a handler printed on exit code 0, if any.
fn json_output(result: &HandlerRunResult) -> Option<Value> {
    if result.error.is_some() || result.exit_code != Some(0) {
        return None;
    }
    serde_json::from_str(result.stdout.trim()).ok()
}

/// Whether a handler blocks with exit code 2 or a top-level `"decision": "block"`.
fn blocks(result: &HandlerRunResult) -> bool {
    if result.error.is_some() {
        return false;
    }
    result.exit_code == Some(2)
        || json_output(result)
            .is_some_and(|output| output.get("decision").and_then(Value::as_str) == Some("block"))
}

/// The answer of `Elicitation` or `ElicitationResult` handlers: a decline from one (exit code
/// 2, `"decision": "block"` or `"action": "decline"`) wins over another's accept or cancel;
/// otherwise the first handler's `hookSpecificOutput.action`, printed with exit code 0.
pub(crate) fn elicitation_answer(results: &[HandlerRunResult]) -> Option<ElicitationAnswer> {
    let answers = results
        .iter()
        .filter_map(|result| {
            if blocks(result) {
                return Some(ElicitationAnswer::Decline);
            }
            let output = json_output(result)?;
            let specific = output.get("hookSpecificOutput")?;
            match specific.get("action").and_then(Value::as_str)? {
                "accept" => Some(ElicitationAnswer::Accept(specific.get("content").cloned())),
                "decline" => Some(ElicitationAnswer::Decline),
                "cancel" => Some(ElicitationAnswer::Cancel),
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    if answers.contains(&ElicitationAnswer::Decline) {
        return Some(ElicitationAnswer::Decline);
    }
    answers.into_iter().next()
}

fn insert_some(fields: &mut Value, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        fields[key] = value;
    }
}

/// `fields` after the input fields every event has.
fn with_common(event: ClaudeOnlyEvent, common: &ClaudeOnlyCommon, fields: Value) -> Value {
    let mut input = json!({
        "session_id": common.session_id.to_string(),
        "transcript_path": path_value(common.transcript_path.as_ref()),
        "cwd": common.cwd.display().to_string(),
        "permission_mode": common.permission_mode,
        "hook_event_name": event.label(),
    });
    if let (Some(input), Some(fields)) = (input.as_object_mut(), fields.as_object()) {
        for (key, value) in fields {
            input.insert(key.clone(), value.clone());
        }
    }
    input
}

fn path_value(path: Option<&PathBuf>) -> Value {
    path.map_or(Value::Null, |path| {
        Value::String(path.display().to_string())
    })
}

fn notification_input(request: &NotificationRequest) -> Value {
    let mut input = json!({
        "session_id": request.session_id.to_string(),
        "transcript_path": path_value(request.transcript_path.as_ref()),
        "cwd": request.cwd.display().to_string(),
        "permission_mode": request.permission_mode,
        "hook_event_name": ClaudeOnlyEvent::Notification.label(),
        "message": request.message,
        "notification_type": request.notification_type,
    });
    if let Some(title) = &request.title {
        input["title"] = Value::String(title.clone());
    }
    input
}

fn post_tool_use_failure_input(request: &PostToolUseFailureRequest) -> Value {
    json!({
        "session_id": request.session_id.to_string(),
        "transcript_path": path_value(request.transcript_path.as_ref()),
        "cwd": request.cwd.display().to_string(),
        "permission_mode": request.permission_mode,
        "hook_event_name": ClaudeOnlyEvent::PostToolUseFailure.label(),
        "tool_name": request.tool_name,
        "tool_input": request.tool_input,
        "tool_use_id": request.tool_use_id,
        "error": request.error,
        "is_interrupt": request.is_interrupt,
    })
}

fn stop_failure_input(request: &StopFailureRequest) -> Value {
    let mut input = json!({
        "session_id": request.session_id.to_string(),
        "transcript_path": path_value(request.transcript_path.as_ref()),
        "cwd": request.cwd.display().to_string(),
        "permission_mode": request.permission_mode,
        "hook_event_name": ClaudeOnlyEvent::StopFailure.label(),
        "error": request.error,
    });
    if let Some(details) = &request.error_details {
        input["error_details"] = Value::String(details.clone());
    }
    if let Some(message) = &request.last_assistant_message {
        input["last_assistant_message"] = Value::String(message.clone());
    }
    input
}

#[cfg(test)]
#[path = "claude_only_tests.rs"]
mod tests;
