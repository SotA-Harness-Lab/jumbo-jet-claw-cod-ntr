// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: a finished agent's report comes under the subagent output header

use codex_claude_compat::tools::agent;
use codex_protocol::models::ContentItem;
use codex_protocol::models::ContentItemKind;
use codex_protocol::models::input_text;
use codex_protocol::protocol::AgentStatus;

use super::ContextualUserFragment;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SubagentNotification {
    pub(crate) agent_reference: String,
    pub(crate) status: AgentStatus,
    /// The id `SendMessage` continues the agent by; `None` for an agent that is not continued.
    pub(crate) continue_id: Option<String>,
}

impl SubagentNotification {
    pub(crate) fn new(agent_reference: impl Into<String>, status: AgentStatus) -> Self {
        Self {
            agent_reference: agent_reference.into(),
            status,
            continue_id: None,
        }
    }

    /// Names the id the agent is continued by in the notice of its result.
    pub(crate) fn continued_by(mut self, continue_id: Option<String>) -> Self {
        self.continue_id = continue_id;
        self
    }
}

impl ContextualUserFragment for SubagentNotification {
    fn content_kind(&self) -> ContentItemKind {
        ContentItemKind("multi_agent.subagent_notification".to_string())
    }

    fn role(&self) -> &'static str {
        "user"
    }

    fn markers(&self) -> (&'static str, &'static str) {
        Self::type_markers()
    }

    fn type_markers() -> (&'static str, &'static str) {
        ("<subagent_notification>", "</subagent_notification>")
    }

    fn body(&self) -> ContentItem {
        // Every notice says it is an automated event. A finished agent's report follows as
        // text under the header that marks a subagent's output, never as a field of the
        // status, so that nothing in it passes for the user's words.
        let text = match &self.status {
            AgentStatus::Completed(message) => format!(
                "\n{}\n{}\n",
                serde_json::json!({
                    "agent_path": &self.agent_reference,
                    "status": "completed",
                }),
                agent::background_result_text(message.as_deref(), self.continue_id.as_deref()),
            ),
            status => format!(
                "\n{}\n{}\n",
                serde_json::json!({
                    "agent_path": &self.agent_reference,
                    "status": status,
                }),
                agent::BACKGROUND_RESULT_NOTE,
            ),
        };
        input_text(text)
    }
}

#[cfg(test)]
#[path = "subagent_notification_tests.rs"]
mod tests;
