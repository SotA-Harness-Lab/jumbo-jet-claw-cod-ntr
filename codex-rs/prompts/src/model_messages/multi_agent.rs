// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: prompts live in prompts/

//! Resolves multi-agent role bases and mode text while preserving catalog provenance.
//! Consumers own role assembly, suppression, and effort-dependent mode selection.

use super::ResolvedMessage;
use codex_protocol::openai_models::ModelInfo;
use codex_protocol::openai_models::MultiAgentMessages;
use codex_protocol::protocol::MultiAgentVersion;

const DEFAULT_MULTI_AGENT_V2_ROOT_AGENT_USAGE_HINT_TEXT: &str = codex_prompt_texts::text!(
    "templates/model_messages/multi_agent/default_multi_agent_v2_root_agent_usage_hint_text.md"
);
const DEFAULT_MULTI_AGENT_V2_SUBAGENT_USAGE_HINT_TEXT: &str = codex_prompt_texts::text!(
    "templates/model_messages/multi_agent/default_multi_agent_v2_subagent_usage_hint_text.md"
);
const EXPLICIT_REQUEST_ONLY_MULTI_AGENT_MODE_TEXT: &str = codex_prompt_texts::text!(
    "templates/model_messages/multi_agent/explicit_request_only_multi_agent_mode_text.md"
);
const PROACTIVE_MULTI_AGENT_MODE_TEXT: &str = codex_prompt_texts::text!(
    "templates/model_messages/multi_agent/proactive_multi_agent_mode_text.md"
);

/// Model-only role bases and mode alternatives for runtime selection.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedMultiAgentMessages<'a> {
    pub role_version: MultiAgentVersion,
    pub tools_in_code_mode: Option<bool>,
    pub root: ResolvedMessage<'a>,
    pub subagent: ResolvedMessage<'a>,
    pub explicit: ResolvedMessage<'a>,
    pub proactive: ResolvedMessage<'a>,
    /// A supplied hint overrides both effort-specific modes, including when empty.
    pub hint: Option<&'a str>,
}

impl<'a> ResolvedMultiAgentMessages<'a> {
    /// A model inheriting V3 needs roles that describe the tree's tools.
    pub fn for_roles(version: MultiAgentVersion, model: Option<&'a ModelInfo>) -> Self {
        let messages = model
            .filter(|model| {
                version != MultiAgentVersion::V3 || model.multi_agent_version == Some(version)
            })
            .and_then(|model| model.model_messages.as_ref())
            .and_then(|messages| messages.multi_agent.as_ref());
        Self {
            tools_in_code_mode: model.and_then(|model| model.multi_agent_tools_in_code_mode),
            ..Self::new(messages, version)
        }
    }

    pub(crate) fn new(
        messages: Option<&'a MultiAgentMessages>,
        role_version: MultiAgentVersion,
    ) -> Self {
        let role = messages.and_then(|messages| messages.role.as_ref());
        let mode = messages.and_then(|messages| messages.mode.as_ref());
        let (root, subagent) = if role_version == MultiAgentVersion::V3 {
            (
                codex_prompt_texts::text!(
                    "templates/model_messages/multi_agent/v3_root_usage_hint.md"
                ),
                codex_prompt_texts::text!(
                    "templates/model_messages/multi_agent/v3_subagent_usage_hint.md"
                ),
            )
        } else {
            (
                DEFAULT_MULTI_AGENT_V2_ROOT_AGENT_USAGE_HINT_TEXT,
                DEFAULT_MULTI_AGENT_V2_SUBAGENT_USAGE_HINT_TEXT,
            )
        };
        Self {
            role_version,
            tools_in_code_mode: None,
            root: ResolvedMessage::new(role.and_then(|role| role.root.as_deref()), root),
            subagent: ResolvedMessage::new(
                role.and_then(|role| role.subagent.as_deref()),
                subagent,
            ),
            explicit: ResolvedMessage::new(
                mode.and_then(|mode| mode.explicit.as_deref()),
                EXPLICIT_REQUEST_ONLY_MULTI_AGENT_MODE_TEXT,
            ),
            proactive: ResolvedMessage::new(
                mode.and_then(|mode| mode.proactive.as_deref()),
                PROACTIVE_MULTI_AGENT_MODE_TEXT,
            ),
            hint: mode.and_then(|mode| mode.hint_text.as_deref()),
        }
    }
}
