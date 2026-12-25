// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Which value is used where Claude Code's settings files and Codex's configuration set a
//! setting of the same purpose: Claude Code's. What is given for one run (a command-line
//! flag, `-c`) and what an administrator's managed configuration sets still come first. Also
//! which definition is used where both define a thing of the same name: Claude Code's.

use codex_agent_roles::AgentRoleConfig;
use codex_config::ConfigLayerSource;
use codex_config::ConfigLayerStack;
use codex_config::types::McpServerConfig;
use codex_config::types::McpServerDisabledReason;
use codex_protocol::openai_models::ReasoningEffort;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use toml::Value as TomlValue;

/// Whether `key` of the configuration is set above Codex's files: for this run (a flag,
/// `-c`, a client's session settings) or by managed configuration.
pub(super) fn set_above_config_files(stack: &ConfigLayerStack, key: &str) -> bool {
    path_set_above_config_files(stack, &[key])
}

/// The same for a key inside tables, `path` naming the tables and then the key.
pub(super) fn path_set_above_config_files(stack: &ConfigLayerStack, path: &[&str]) -> bool {
    stack
        .layers_high_to_low()
        .take_while(|layer| layer.name.precedence() >= ConfigLayerSource::SessionFlags.precedence())
        .any(|layer| {
            path.iter()
                .try_fold(&layer.config, |value, key| value.get(*key))
                .is_some()
        })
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

/// The cap on subagents running at once that Claude Code's
/// `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` gives the session: it wins over the cap of Codex's
/// files and profile, and a cap set above them wins over it.
pub(super) fn concurrent_subagents_cap(
    codex_set_above_config_files: bool,
    claude_code: impl FnOnce() -> Option<usize>,
) -> Option<usize> {
    if codex_set_above_config_files {
        return None;
    }
    claude_code()
}

/// The developer instructions of a session: Codex's own, and after them the instruction that
/// Claude Code's `language` gives, which a client that sends the loaded instructions back
/// as its own does not get twice.
pub(super) fn developer_instructions(
    codex: Option<String>,
    reply_language: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let Some(reply_language) = reply_language() else {
        return codex;
    };
    match codex {
        Some(codex) if codex.contains(&reply_language) => Some(codex),
        Some(codex) => Some(format!("{codex}\n\n{reply_language}")),
        None => Some(reply_language),
    }
}

/// Adds the `env` of Claude Code's settings files to the variables
/// `shell_environment_policy.set` gives the commands that are run. Claude Code's value wins
/// for a variable both set.
pub(super) fn add_env(
    set: &mut HashMap<String, String>,
    claude_code: impl IntoIterator<Item = (String, String)>,
) {
    set.extend(claude_code);
}

/// The variables `shell_environment_policy.set` of Codex's own configuration gives, read
/// from the merged configuration: what a variable falls back to once Claude Code's settings
/// no longer set it.
pub(super) fn codex_env_set(effective_config: &TomlValue) -> HashMap<String, String> {
    effective_config
        .get("shell_environment_policy")
        .and_then(|policy| policy.get("set"))
        .and_then(TomlValue::as_table)
        .map(|set| {
            set.iter()
                .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether an MCP server of Claude Code's files takes the place of `codex`, the server
/// Codex's own configuration has under the same name. It does, unless an administrator's
/// requirements disabled Codex's server: a name they keep out stays out.
pub(super) fn claude_server_replaces(codex: Option<&McpServerConfig>) -> bool {
    !codex.is_some_and(|server| {
        matches!(
            server.disabled_reason,
            Some(
                McpServerDisabledReason::Requirements { .. }
                    | McpServerDisabledReason::ExplicitAndRequirements { .. }
            )
        )
    })
}

/// Adds `role`, a subagent read from Claude Code's files, under `name`. It takes the place of
/// Codex's own role of that name. Among Claude Code's subagents of one name the first one
/// added stays, so they are added from the source of highest precedence down; `claude_names`
/// holds the names added so far.
pub(super) fn add_claude_role(
    agent_roles: &mut BTreeMap<String, AgentRoleConfig>,
    claude_names: &mut BTreeSet<String>,
    name: String,
    role: AgentRoleConfig,
) {
    if claude_names.insert(name.clone()) {
        agent_roles.insert(name, role);
    }
}

#[cfg(test)]
#[path = "claude_precedence_tests.rs"]
mod tests;
