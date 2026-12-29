// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code compatibility: the variables Claude Code's `SessionStart` hooks write into
//! `CLAUDE_ENV_FILE`, for the session's later commands, and the `env` of its settings files
//! as an edit during the session leaves it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_claude_compat::EnvAssignment;

use crate::session::session::Session;

/// The assignments of the session's hook files, as last read.
#[derive(Default)]
struct HookEnv(Mutex<Vec<EnvAssignment>>);

/// Reads what the session's `SessionStart` and `CwdChanged` hooks wrote into their files.
pub(crate) fn load_session_start_env(session: &Session) {
    if !codex_claude_compat::enabled() {
        return;
    }
    let dir = codex_claude_compat::hook_env_dir(&session.session_id().to_string());
    let variables = codex_claude_compat::read_hook_env_dir(&dir);
    let extension_data = &session.services.session_extension_data;
    // Nothing to forget either, when nothing was read before.
    if variables.is_empty() && extension_data.get::<HookEnv>().is_none() {
        return;
    }
    let env = extension_data.get_or_init::<HookEnv>(HookEnv::default);
    // The directory holds every file the session's hooks wrote, so what it holds now
    // replaces what was read before.
    *env.0.lock().unwrap_or_else(PoisonError::into_inner) = variables;
}

/// Adds those variables to the environment of a command, where they win, as the file's text
/// runs before the command in Claude Code; a value naming a variable (`$PATH`) takes it from
/// the command's environment.
pub(crate) fn apply_session_start_env(session: &Session, env: &mut HashMap<String, String>) {
    if let Some(variables) = session.services.session_extension_data.get::<HookEnv>() {
        codex_claude_compat::apply_env_assignments(
            &variables.0.lock().unwrap_or_else(PoisonError::into_inner),
            env,
        );
    }
}

/// Puts the `bin/` directories of the Claude Code plugins Codex uses in front of the command's
/// `PATH`, as Claude Code does for its `Bash` tool while a plugin is enabled, so that the model
/// runs their programs as bare commands.
pub(crate) fn add_plugin_bin_dirs(
    config: &crate::config::Config,
    env: &mut HashMap<String, String>,
) {
    let mut dirs = config
        .claude_plugins
        .iter()
        .map(|plugin| plugin.install_path.join("bin"))
        .filter(|dir| dir.is_dir())
        .collect::<Vec<_>>();
    if dirs.is_empty() {
        return;
    }
    if let Some(path) = env.get("PATH") {
        dirs.extend(std::env::split_paths(path));
    }
    match std::env::join_paths(dirs) {
        Ok(joined) => {
            env.insert("PATH".to_string(), joined.to_string_lossy().into_owned());
        }
        Err(err) => tracing::warn!("plugin bin directories left off `PATH`: {err}"),
    }
}

/// What the `Bash` description says about Git, from Claude Code's settings files (a
/// project's once it is trusted) and its environment.
pub(crate) fn claude_git_instructions(
    config: &crate::config::Config,
) -> codex_claude_compat::tools::bash::GitInstructions {
    // Unit tests never read the real home directory's Claude Code settings.
    if cfg!(test) || !codex_claude_compat::enabled() {
        return Default::default();
    }
    let settings =
        crate::config::claude_code_settings(&config.cwd, config.active_project.is_trusted())
            .map(|(_, settings)| settings)
            .collect::<Vec<_>>();
    codex_claude_compat::tools::bash::GitInstructions::from_settings(
        &settings.iter().collect::<Vec<_>>(),
        &claude_env_lookup(config),
    )
}

/// Looks up a variable as Claude Code sees it, for the limits its environment moves: the
/// `env` of its settings files (a project's once it is trusted), then this process's.
pub(crate) fn claude_env_lookup(
    config: &crate::config::Config,
) -> impl Fn(&str) -> Option<String> + use<> {
    // Unit tests never read the real home directory's Claude Code settings.
    let settings = if cfg!(test) || !codex_claude_compat::enabled() {
        HashMap::new()
    } else {
        crate::config::claude_code_settings_env(&config.cwd, config.active_project.is_trusted())
    };
    move |name| {
        settings
            .get(name)
            .cloned()
            .or_else(|| std::env::var(name).ok())
    }
}

/// The `env` of Claude Code's settings files when the session started, which went into the
/// command environment policy then, and as an edit during the session left it.
#[derive(Default)]
pub(crate) struct SettingsEnv(Mutex<SettingsEnvState>);

#[derive(Default)]
struct SettingsEnvState {
    at_start: HashMap<String, String>,
    now: HashMap<String, String>,
    /// What Codex's own `shell_environment_policy.set` gives, which the settings' `env`
    /// wins over.
    codex_set: HashMap<String, String>,
}

/// Records the settings files' `env` after they changed; `at_start` gives it as the session
/// started, and `codex_set` the variables of Codex's own `shell_environment_policy.set`, the
/// first time.
pub(crate) fn update_settings_env(
    session: &Session,
    at_start: impl FnOnce() -> HashMap<String, String>,
    codex_set: impl FnOnce() -> HashMap<String, String>,
    now: HashMap<String, String>,
) {
    let env = session
        .services
        .session_extension_data
        .get_or_init::<SettingsEnv>(|| {
            SettingsEnv(Mutex::new(SettingsEnvState {
                at_start: at_start(),
                now: HashMap::new(),
                codex_set: codex_set(),
            }))
        });
    env.0.lock().unwrap_or_else(PoisonError::into_inner).now = now;
}

/// Brings a command's environment as the policy gives it (or the policy's explicit variables)
/// from the settings files' `env` at the session's start to the one they have now. As at the
/// start, the settings win over Codex's own `shell_environment_policy.set`: a variable they
/// add or change takes their value, and one they no longer set goes back to Codex's.
pub(crate) fn apply_settings_env(session: &Session, env: &mut HashMap<String, String>) {
    let Some(settings) = session.services.session_extension_data.get::<SettingsEnv>() else {
        return;
    };
    let settings = settings.0.lock().unwrap_or_else(PoisonError::into_inner);
    apply_settings_env_change(&settings.at_start, &settings.now, &settings.codex_set, env);
}

fn apply_settings_env_change(
    at_start: &HashMap<String, String>,
    now: &HashMap<String, String>,
    codex_set: &HashMap<String, String>,
    env: &mut HashMap<String, String>,
) {
    for (name, value) in at_start {
        // A value that is not the one the settings gave at the start came from elsewhere.
        if now.contains_key(name) || env.get(name) != Some(value) {
            continue;
        }
        match codex_set.get(name) {
            Some(codex) => {
                env.insert(name.clone(), codex.clone());
            }
            None => {
                env.remove(name);
            }
        }
    }
    for (name, value) in now {
        if at_start.get(name) != Some(value) {
            env.insert(name.clone(), value.clone());
        }
    }
}

#[cfg(test)]
#[path = "claude_env_tests.rs"]
mod tests;
