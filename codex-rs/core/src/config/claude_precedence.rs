// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Which value is used where Claude Code's settings files and Codex's configuration set a
//! setting of the same purpose: Claude Code's. What is given for one run (a command-line
//! flag, `-c`) and what an administrator's managed configuration sets still come first.

use codex_config::ConfigLayerSource;
use codex_config::ConfigLayerStack;
use codex_protocol::openai_models::ReasoningEffort;

/// Whether `key` of the configuration is set above Codex's files: for this run (a flag,
/// `-c`, a client's session settings) or by managed configuration.
pub(super) fn set_above_config_files(stack: &ConfigLayerStack, key: &str) -> bool {
    stack
        .layers_high_to_low()
        .take_while(|layer| layer.name.precedence() >= ConfigLayerSource::SessionFlags.precedence())
        .any(|layer| layer.config.get(key).is_some())
}

/// The reasoning effort of a session: Claude Code's `effortLevel` wins over the effort of
/// Codex's files and profile, and an effort set above them wins over `effortLevel`.
pub(super) fn reasoning_effort(
    codex: Option<ReasoningEffort>,
    codex_set_above_config_files: bool,
    claude_code: impl FnOnce() -> Option<ReasoningEffort>,
) -> Option<ReasoningEffort> {
    if codex.is_some() && codex_set_above_config_files {
        return codex;
    }
    claude_code().or(codex)
}

#[cfg(test)]
#[path = "claude_precedence_tests.rs"]
mod tests;
