// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: treat a Claude Code tool and the Codex tool that runs it as one tool

//! A startup ceiling on tool selection and construction, independent of session identity.
//! This policy only restricts tools; permission and approval checks still apply.

use crate::ToolName;

/// Supply through `ExtensionDataInit` before starting a thread. The host captures
/// the policy once; later extension-state changes cannot relax it. Callers must
/// supply it again when resuming a thread.
#[derive(Clone, Debug)]
pub struct ToolPolicy {
    /// `None` keeps ordinary tool selection; an empty list permits no tools.
    /// Names include their namespace; plain names use the default namespace.
    /// Generated tools such as Code Mode's `exec` and `wait` must also be listed.
    pub allowed_tools: Option<Vec<ToolName>>,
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
            require_managed_sandbox: false,
            require_unified_exec: false,
            expose_additional_permissions: true,
        }
    }
}

impl ToolPolicy {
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
        assert!(ToolPolicy::default().allows(&ToolName::plain("Bash")));
    }
}
