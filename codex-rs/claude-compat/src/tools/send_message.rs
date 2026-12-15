// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `SendMessage` tool, as far as it continues a subagent: its description,
//! its parameters and its result texts.

use serde_json::json;

use super::AGENT;
use super::SEND_MESSAGE;

/// The tool's description.
pub fn description() -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/send_message/description.md"),
        AGENT = AGENT
    )
}

pub const TO_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/send_message/to_param_description.md");
pub const SUMMARY_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/send_message/summary_param_description.md");
pub const MESSAGE_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/send_message/message_param_description.md");

/// Claude Code's error for a call whose `to` is empty.
pub const EMPTY_TO_MESSAGE: &str =
    codex_prompt_texts::text!("claude-compat/tools/send_message/empty_to.md");

/// The answer to a message for `"*"`, Claude Code's broadcast to an agent team.
pub const BROADCAST_MESSAGE: &str =
    codex_prompt_texts::text!("claude-compat/tools/send_message/broadcast.md");

/// The answer to a structured message (Claude Code's protocol messages of agent teams).
pub const STRUCTURED_MESSAGE: &str =
    codex_prompt_texts::text!("claude-compat/tools/send_message/structured_message.md");

/// Whether `to` is Claude Code's broadcast to every teammate.
pub fn is_broadcast(to: &str) -> bool {
    to.trim() == "*"
}

/// The answer for a recipient that is no agent of this session.
pub fn unknown_agent_text(to: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/send_message/unknown_agent.md"),
        to = to,
        SEND_MESSAGE = SEND_MESSAGE,
        AGENT = AGENT
    )
}

/// The answer when the agent is still working and gets the message at its next tool round.
pub fn queued_text(to: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/send_message/queued.md"),
        to = to
    )
}

/// The answer when the agent had stopped and was resumed with the message; `status` is
/// Claude Code's word for how it stopped ([`stopped_status`]).
pub fn resumed_text(to: &str, status: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/send_message/resumed.md"),
        to = to,
        status = status
    )
}

/// The answer when the agent had stopped and could not be resumed.
pub fn resume_failed_text(to: &str, status: &str, error: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/send_message/resume_failed.md"),
        to = to,
        status = status,
        error = error
    )
}

/// How an agent stopped, in Claude Code's words for a task's status: `completed`, `failed`
/// (it ended with an error) or `killed` (it was interrupted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoppedStatus {
    Completed,
    Failed,
    Killed,
}

impl StoppedStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Killed => "killed",
        }
    }
}

/// The text the model receives, as Claude Code gives it: the JSON of the tool's result.
pub fn result_text(success: bool, message: &str) -> String {
    json!({ "success": success, "message": message }).to_string()
}

#[cfg(test)]
#[path = "send_message_tests.rs"]
mod tests;
