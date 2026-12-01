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

/// The `env` of Claude Code's settings files when the session started, which went into the
/// command environment policy then, and as an edit during the session left it.
#[derive(Default)]
pub(crate) struct SettingsEnv(Mutex<SettingsEnvState>);

#[derive(Default)]
struct SettingsEnvState {
    at_start: HashMap<String, String>,
    now: HashMap<String, String>,
}

/// Records the settings files' `env` after they changed; `at_start` gives it as the session
/// started, the first time.
pub(crate) fn update_settings_env(
    session: &Session,
    at_start: impl FnOnce() -> HashMap<String, String>,
    now: HashMap<String, String>,
) {
    let env = session
        .services
        .session_extension_data
        .get_or_init::<SettingsEnv>(|| {
            SettingsEnv(Mutex::new(SettingsEnvState {
                at_start: at_start(),
                now: HashMap::new(),
            }))
        });
    env.0.lock().unwrap_or_else(PoisonError::into_inner).now = now;
}

/// Brings a command's environment (or the policy's explicit variables) from the settings
/// files' `env` at the session's start to the one they have now. A variable whose value is
/// not the one the settings gave at the start came from elsewhere, and is left alone.
pub(crate) fn apply_settings_env(session: &Session, env: &mut HashMap<String, String>) {
    let Some(settings) = session.services.session_extension_data.get::<SettingsEnv>() else {
        return;
    };
    let settings = settings.0.lock().unwrap_or_else(PoisonError::into_inner);
    apply_settings_env_change(&settings.at_start, &settings.now, env);
}

fn apply_settings_env_change(
    at_start: &HashMap<String, String>,
    now: &HashMap<String, String>,
    env: &mut HashMap<String, String>,
) {
    for (name, value) in at_start {
        if !now.contains_key(name) && env.get(name) == Some(value) {
            env.remove(name);
        }
    }
    for (name, value) in now {
        let from_settings = match env.get(name) {
            None => true,
            Some(current) => at_start.get(name) == Some(current),
        };
        if from_settings {
            env.insert(name.clone(), value.clone());
        }
    }
}

#[cfg(test)]
#[path = "claude_env_tests.rs"]
mod tests;
