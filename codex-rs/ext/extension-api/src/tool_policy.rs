// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: treat a Claude Code tool and the Codex tool that runs it as one tool

//! A ceiling on tool selection and construction, independent of session identity.
//! This policy only restricts tools; permission and approval checks still apply.

use std::sync::Arc;

use codex_protocol::protocol::SessionSource;

use crate::ExtensionData;
use crate::ToolName;

/// Host callback returning an optional restriction for the current model step.
/// The arguments are the current configuration, session source, and session store.
/// Hosts own policy selection and may retain stable decisions in the session store.
/// Read live conditions without consuming them: warmup and sampling can each call
/// this provider. Core intersects every returned policy with the startup ceiling.
pub type HostToolPolicy<C> =
    dyn Fn(&C, &SessionSource, &ExtensionData) -> Option<ToolRestriction> + Send + Sync;

/// How to enforce an additional host restriction for one model step.
#[derive(Clone, Debug)]
pub enum ToolRestriction {
    /// Hide and disable tools outside the policy.
    Remove(Arc<ToolPolicy>),
}

/// Supply through `ExtensionDataInit` before starting a thread. The host captures
/// the policy once; later extension-state changes cannot relax it. Callers must
/// supply it again when resuming a thread.
#[derive(Clone, Debug)]
pub struct ToolPolicy {
    /// `None` keeps ordinary tool selection; an empty list permits no tools.
    /// Names include their namespace; plain names use the default namespace.
    /// Generated tools such as Code Mode's `exec` and `wait` must also be listed.
    pub allowed_tools: Option<Vec<ToolName>>,
    /// Only dispatch standalone client functions supplied at startup on a fresh
    /// ephemeral thread. This pins handlers even if a built-in has the same name.
    /// A step restriction cannot turn this on later.
    pub dynamic_tools_only: bool,
    /// Omit core tools unless the thread and every ready environment use a managed sandbox.
    /// The metadata-only `environment_info` lookup is exempt and still subject to `allowed_tools`.
    pub require_managed_sandbox: bool,
    /// Omit shell tools when unified exec is disabled, instead of using one-shot exec.
    pub require_unified_exec: bool,
    /// Advertise additional-permission arguments when the feature is enabled.
    pub expose_additional_permissions: bool,
}

impl Default for ToolPolicy {
    fn default() -> Self {
        Self {
            allowed_tools: None,
            dynamic_tools_only: false,
            require_managed_sandbox: false,
            require_unified_exec: false,
            expose_additional_permissions: true,
        }
    }
}

impl ToolPolicy {
    /// Combine restrictions without granting access denied by either policy.
    pub fn intersect(&self, other: &Self) -> Self {
        let allowed_tools = match &self.allowed_tools {
            Some(tools) => Some(
                tools
                    .iter()
                    .filter(|tool| other.allows(tool))
                    .cloned()
                    .collect(),
            ),
            None => other.allowed_tools.clone(),
        };
        Self {
            allowed_tools,
            dynamic_tools_only: self.dynamic_tools_only || other.dynamic_tools_only,
            require_managed_sandbox: self.require_managed_sandbox || other.require_managed_sandbox,
            require_unified_exec: self.require_unified_exec || other.require_unified_exec,
            expose_additional_permissions: self.expose_additional_permissions
                && other.expose_additional_permissions,
        }
    }

    /// Whether the policy lets `tool` be offered. A Claude Code tool and the Codex tool whose
    /// runtime does its work are one tool here: a list that names either covers both, since
    /// the model is offered the one and the other runs it.
    pub fn allows(&self, tool: &ToolName) -> bool {
        self.allowed_tools.as_ref().is_none_or(|tools| {
            tools
                .iter()
                .any(|allowed| codex_protocol::claude_tools::same_tool(allowed, tool))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ToolPolicy;
    use crate::ToolName;

    fn allowing(names: &[&str]) -> ToolPolicy {
        ToolPolicy {
            allowed_tools: Some(names.iter().copied().map(ToolName::plain).collect()),
            ..Default::default()
        }
    }

    #[test]
    fn a_list_naming_a_tool_under_either_name_allows_both() {
        for policy in [allowing(&["update_plan"]), allowing(&["TodoWrite"])] {
            assert!(policy.allows(&ToolName::plain("TodoWrite")));
            assert!(policy.allows(&ToolName::namespaced("functions", "update_plan")));
            assert!(!policy.allows(&ToolName::plain("Bash")));
            assert!(!policy.allows(&ToolName::plain("exec_command")));
        }
        let shell = allowing(&["exec_command"]);
        assert!(shell.allows(&ToolName::plain("Bash")));
        assert!(!shell.allows(&ToolName::plain("write_stdin")));
        assert!(!allowing(&["view_image"]).allows(&ToolName::plain("Read")));
        let send_message = ToolName::plain("SendMessage");
        assert!(allowing(&["followup_task"]).allows(&send_message));
        let messages = allowing(&["SendMessage"]);
        assert!(messages.allows(&ToolName::namespaced("collaboration", "followup_task")));
        assert!(!messages.allows(&ToolName::namespaced("collaboration", "send_message")));
        assert!(ToolPolicy::default().allows(&ToolName::plain("Bash")));
    }
}
