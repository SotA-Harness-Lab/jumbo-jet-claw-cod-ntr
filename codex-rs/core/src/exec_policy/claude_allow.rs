// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The command rules that are left for a command a Claude Code `allow` permission rule covers.
//!
//! Where Claude Code's configuration and Codex's disagree, Claude Code's wins: an `allow` rule
//! runs a command that a `forbidden` or `prompt` rule of a `.rules` file would stop or ask
//! about. Rules an administrator requires (the requirements' and an environment's) are not the
//! user's configuration and stay, and so does everything that is no rule: the sandbox, and what
//! Codex asks about on its own account.

use std::sync::Arc;

use codex_execpolicy::Decision;
use codex_execpolicy::Policy;
use codex_execpolicy::PrefixRule;

use super::ExecPolicyManager;

impl ExecPolicyManager {
    /// The rules a command is checked with once a Claude Code `allow` rule covers it: the
    /// current ones without the `forbidden` and `prompt` rules of the user's and the
    /// project's `.rules` files. `allow` rules, network rules and required rules are kept.
    pub(crate) fn for_claude_allowed_command(&self) -> Self {
        let policy = self.current();
        let required: Option<&Policy> = self
            .source_requirements
            .as_deref()
            .map(AsRef::<Policy>::as_ref);
        let rules = policy
            .rules()
            .iter_all()
            .flat_map(|(program, rules)| {
                rules.iter().filter_map(move |rule| {
                    let overridden =
                        rule.as_any()
                            .downcast_ref::<PrefixRule>()
                            .is_some_and(|prefix| {
                                prefix.decision != Decision::Allow
                                    && !is_required(required, program, prefix)
                            });
                    (!overridden).then(|| (program.clone(), Arc::clone(rule)))
                })
            })
            .collect();
        Self::from_snapshot(
            Arc::new(Policy::from_parts(
                rules,
                policy.network_rules().to_vec(),
                policy.host_executables().clone(),
            )),
            self.source_requirements.clone(),
        )
    }
}

/// Whether `prefix`, a rule for `program`, is one of the required rules.
fn is_required(required: Option<&Policy>, program: &str, prefix: &PrefixRule) -> bool {
    required
        .and_then(|required| required.rules().get_vec(program))
        .is_some_and(|rules| {
            rules
                .iter()
                .any(|rule| rule.as_any().downcast_ref::<PrefixRule>() == Some(prefix))
        })
}

#[cfg(test)]
#[path = "claude_allow_tests.rs"]
mod tests;
