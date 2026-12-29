// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code compatibility: an edit of Claude Code's settings files applied in the running
//! session, as Claude Code applies it. The hooks and the Claude tool set's permission rules
//! are read again where they are used; this applies the rest that can change without a new
//! session: `env` for the commands run from then on, which of Claude Code's MCP servers are
//! approved, the auto memory directory, and the Bash rules that Codex's command policy takes
//! over while the Claude tool set is off. Claude Code's `ConfigChange` hooks see each changed
//! file first, and one that blocks keeps the edit from taking effect anywhere
//! (`codex_claude_compat::hold_settings_edit`); another file changed at the same moment then
//! waits for the next change too.

use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_claude_compat::SettingsStamp;
use codex_config::types::McpServerConfig;
use codex_hooks::ClaudeOnlyCommon;
use codex_hooks::ConfigChangeRequest;
use codex_utils_absolute_path::AbsolutePathBuf;

use super::Session;
use super::session::SessionSettingsUpdate;
use crate::McpRefreshReason;

/// What the session last saw of Claude Code's settings files.
struct ClaudeSettingsWatch {
    /// The settings files and `~/.claude.json`, which holds the user's approvals of a
    /// project's MCP servers.
    paths: Vec<PathBuf>,
    seen: Mutex<Seen>,
}

struct Seen {
    stamp: SettingsStamp,
    mcp_servers: BTreeMap<String, McpServerConfig>,
}

impl Session {
    /// Applies an edit of Claude Code's settings files made since the last call. Checked
    /// before each prompt and each tool call, where the hooks are read again too;
    /// `permission_mode` is Claude Code's name for the session's, for the hooks' input.
    pub(crate) async fn apply_claude_settings_changes(&self, permission_mode: String) {
        // Unit tests never read the real home directory's Claude Code settings.
        if cfg!(test) || !codex_claude_compat::enabled() {
            return;
        }
        let config = self.get_config().await;
        let cwd = config.cwd.clone();
        let trusted = config.active_project.is_trusted();
        let extension_data = &self.services.session_extension_data;
        let Some(watch) = extension_data.get::<ClaudeSettingsWatch>() else {
            // The first look: what the session started with.
            let paths = watched_paths(cwd.as_path());
            let stamp = codex_claude_compat::settings_stamp(&paths);
            let mcp_servers = crate::config::claude_code_mcp_servers(&cwd, trusted);
            let env = crate::config::claude_code_settings_env(&cwd, trusted);
            crate::claude_env::update_settings_env(
                self,
                || env.clone(),
                || crate::config::codex_shell_environment_set(&config),
                env.clone(),
            );
            extension_data.insert(ClaudeSettingsWatch {
                paths,
                seen: Mutex::new(Seen { stamp, mcp_servers }),
            });
            return;
        };
        let stamp = codex_claude_compat::settings_stamp(&watch.paths);
        let before = {
            let seen = watch.seen.lock().unwrap_or_else(PoisonError::into_inner);
            if seen.stamp == stamp {
                return;
            }
            seen.stamp.clone()
        };
        let blocked = self
            .run_config_change_hooks(&watch.paths, &before, &stamp, &cwd, permission_mode)
            .await;
        // A held edit now reads as before, in this stamp too.
        watch
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stamp = codex_claude_compat::settings_stamp(&watch.paths);
        if blocked {
            return;
        }

        let env = crate::config::claude_code_settings_env(&cwd, trusted);
        let at_start = env.clone();
        crate::claude_env::update_settings_env(
            self,
            || at_start,
            || crate::config::codex_shell_environment_set(&config),
            env,
        );

        // `~/.claude.json` changes whenever Claude Code runs, so the servers are compared
        // before the MCP runtime is asked to look again.
        let mcp_servers = crate::config::claude_code_mcp_servers(&cwd, trusted);
        let mcp_changed = {
            let mut seen = watch.seen.lock().unwrap_or_else(PoisonError::into_inner);
            let changed = seen.mcp_servers != mcp_servers;
            seen.mcp_servers = mcp_servers;
            changed
        };
        if mcp_changed {
            self.request_mcp_runtime_refresh(McpRefreshReason::McpConfigReloaded);
        }

        if !config.active_project.is_untrusted() {
            let before = crate::claude_memory::known_auto_memory_dir(cwd.as_path());
            let after = crate::claude_memory::local_auto_memory_dir(cwd.as_path(), trusted).await;
            if after.is_some() && after != before {
                self.reapply_permission_profile().await;
            }
        }
    }

    /// Takes the settings files as they are now for what the session has seen, after the
    /// session itself wrote one (a hook's permission update): as in Claude Code, its own
    /// write runs no `ConfigChange` hook. What reads the permission rules reads them again
    /// on its own.
    pub(crate) fn note_own_claude_settings_write(&self) {
        let Some(watch) = self
            .services
            .session_extension_data
            .get::<ClaudeSettingsWatch>()
        else {
            return;
        };
        watch
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stamp = codex_claude_compat::settings_stamp(&watch.paths);
    }

    /// Runs Claude Code's `ConfigChange` hooks for each settings file that differs between
    /// `before` and `now` (not `~/.claude.json`, which is no settings file), and holds back
    /// the edit of each one a hook blocks. `true` when one was blocked.
    async fn run_config_change_hooks(
        &self,
        paths: &[PathBuf],
        before: &SettingsStamp,
        now: &SettingsStamp,
        cwd: &AbsolutePathBuf,
        permission_mode: String,
    ) -> bool {
        let hooks = self.hooks();
        if !hooks.has_config_change_hooks() {
            return false;
        }
        let user_settings =
            codex_claude_compat::user_config_dir().map(|dir| dir.join("settings.json"));
        let mut blocked = false;
        for index in before.changed_files(now) {
            let Some(path) = paths.get(index) else {
                continue;
            };
            let Some(source) = config_change_source(path, user_settings.as_deref()) else {
                continue;
            };
            let request = ConfigChangeRequest {
                common: ClaudeOnlyCommon {
                    session_id: self.session_id().into(),
                    cwd: cwd.clone(),
                    transcript_path: self.hook_transcript_path().await,
                    permission_mode: permission_mode.clone(),
                },
                source: source.to_string(),
                file_path: path.clone(),
            };
            if hooks.run_config_change(request).await {
                tracing::debug!(
                    "a `ConfigChange` hook blocked the edit of \"{}\"",
                    path.display()
                );
                codex_claude_compat::hold_settings_edit(path, before, index);
                blocked = true;
            }
        }
        blocked
    }

    /// Sets the session's permission profile again as it is, so that a moved auto memory
    /// directory is made writable as the first one was.
    async fn reapply_permission_profile(&self) {
        let snapshot = {
            let state = self.state.lock().await;
            state
                .session_configuration
                .permission_profile_state
                .snapshot()
        };
        let update = SessionSettingsUpdate {
            permission_profile: Some(snapshot.permission_profile().clone()),
            active_permission_profile: snapshot.active_permission_profile(),
            profile_workspace_roots: Some(snapshot.profile_workspace_roots().to_vec()),
            ..Default::default()
        };
        if let Err(err) = self.update_settings(update).await {
            tracing::warn!("failed to make the moved Claude Code memory directory writable: {err}");
        }
    }
}

/// Claude Code's name for the kind of settings file `path` is, which `ConfigChange` hooks
/// match against; `None` for `~/.claude.json`.
fn config_change_source(path: &Path, user_settings: Option<&Path>) -> Option<&'static str> {
    if Some(path) == user_settings {
        Some("user_settings")
    } else if path.file_name()? == "settings.local.json" {
        Some("local_settings")
    } else if path.file_name()? == "settings.json" {
        Some("project_settings")
    } else {
        None
    }
}

fn watched_paths(cwd: &std::path::Path) -> Vec<PathBuf> {
    let home = dirs::home_dir();
    let claude_home = codex_claude_compat::user_config_dir();
    let mut paths =
        codex_claude_compat::settings_paths(claude_home.as_deref(), home.as_deref(), Some(cwd));
    paths.extend(codex_claude_compat::user_state_file());
    paths
}
