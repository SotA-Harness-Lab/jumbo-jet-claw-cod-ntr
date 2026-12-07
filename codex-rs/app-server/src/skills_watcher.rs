// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: reload skills only for changes that can change them; leave hidden folders unwatched

use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use crate::outgoing_message::OutgoingMessageSender;
use codex_app_server_protocol::ServerNotification;
use codex_app_server_protocol::SkillsChangedNotification;
use codex_core::ThreadManager;
use codex_core::config::Config;
use codex_file_watcher::FileWatcher;
use codex_file_watcher::FileWatcherSubscriber;
use codex_file_watcher::Receiver;
use codex_file_watcher::ThrottledWatchReceiver;
use codex_file_watcher::WatchPath;
use codex_file_watcher::WatchRegistration;
use codex_protocol::protocol::TurnEnvironmentSelection;
use codex_skills::system_cache_root_dir;
use codex_skills_extension::HostSkillsLoadInput;
use codex_skills_extension::HostSkillsService;
use codex_utils_absolute_path::AbsolutePathBuf;
use tokio_util::sync::CancellationToken;
use tokio_util::sync::DropGuard;
use tracing::warn;

#[cfg(not(test))]
const WATCHER_THROTTLE_INTERVAL: Duration = Duration::from_secs(10);
#[cfg(test)]
const WATCHER_THROTTLE_INTERVAL: Duration = Duration::from_millis(50);

pub(crate) struct SkillsWatcher {
    subscriber: FileWatcherSubscriber,
    runtime_extra_roots_registration: Mutex<WatchRegistration>,
    /// Every skill root ever watched, to tell where a changed path lies within its root.
    watched_roots: Arc<Mutex<HashSet<PathBuf>>>,
    shutdown_token: CancellationToken,
    _shutdown_drop_guard: DropGuard,
}

impl SkillsWatcher {
    pub(crate) fn new(
        skills_service: Arc<HostSkillsService>,
        codex_home: &AbsolutePathBuf,
        outgoing: Arc<OutgoingMessageSender>,
    ) -> Arc<Self> {
        let file_watcher = match FileWatcher::new_skipping_hidden_dirs() {
            Ok(file_watcher) => Arc::new(file_watcher),
            Err(err) => {
                warn!("failed to initialize skills file watcher: {err}");
                Arc::new(FileWatcher::noop())
            }
        };
        let (subscriber, rx) = file_watcher.add_subscriber();
        let shutdown_token = CancellationToken::new();
        let shutdown_drop_guard = shutdown_token.clone().drop_guard();
        let system_skills_root = system_cache_root_dir(codex_home);
        let watched_roots = Arc::new(Mutex::new(HashSet::new()));
        Self::spawn_event_loop(
            rx,
            skills_service,
            system_skills_root,
            Arc::clone(&watched_roots),
            outgoing,
            shutdown_token.child_token(),
        );
        Arc::new(Self {
            subscriber,
            runtime_extra_roots_registration: Mutex::new(WatchRegistration::default()),
            watched_roots,
            shutdown_token,
            _shutdown_drop_guard: shutdown_drop_guard,
        })
    }

    pub(crate) fn shutdown(&self) {
        self.shutdown_token.cancel();
    }

    pub(crate) fn register_runtime_extra_roots(&self, extra_roots: &[AbsolutePathBuf]) {
        let roots = extra_roots
            .iter()
            .map(|root| WatchPath {
                path: root.clone().into_path_buf(),
                recursive: true,
            })
            .collect();
        let registration = self.register_roots(roots);
        let mut guard = self
            .runtime_extra_roots_registration
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = registration;
    }

    pub(crate) async fn register_thread_config(
        &self,
        config: &Config,
        thread_manager: &ThreadManager,
        environments: &[TurnEnvironmentSelection],
    ) -> WatchRegistration {
        // TODO(anp): Watch skill roots in every selected environment.
        let [environment_selection] = environments else {
            return WatchRegistration::default();
        };
        let Some(environment) = thread_manager
            .environment_manager()
            .get_environment(&environment_selection.environment_id)
        else {
            warn!(
                "failed to register skills watcher for unknown environment `{}`",
                environment_selection.environment_id
            );
            return WatchRegistration::default();
        };
        if environment.is_remote() {
            return WatchRegistration::default();
        }

        let plugins_input = config.plugins_config_input();
        let plugins_manager = thread_manager.plugins_manager();
        let plugin_outcome = plugins_manager.plugins_for_config(&plugins_input).await;
        let skills_input = HostSkillsLoadInput::new(
            config.cwd.clone(),
            plugin_outcome.effective_plugin_skill_roots(),
            config.config_layer_stack.clone(),
        );
        let roots = thread_manager
            .skills_service()
            .watchable_skill_root_paths(&skills_input, environment.get_filesystem())
            .await
            .into_iter()
            .map(|path| WatchPath {
                path: path.into_path_buf(),
                recursive: true,
            })
            .collect();
        self.register_roots(roots)
    }

    fn register_roots(&self, roots: Vec<WatchPath>) -> WatchRegistration {
        self.watched_roots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(roots.iter().map(|root| root.path.clone()));
        self.subscriber.register_paths(roots)
    }

    fn spawn_event_loop(
        rx: Receiver,
        skills_service: Arc<HostSkillsService>,
        system_skills_root: AbsolutePathBuf,
        watched_roots: Arc<Mutex<HashSet<PathBuf>>>,
        outgoing: Arc<OutgoingMessageSender>,
        shutdown_token: CancellationToken,
    ) {
        let mut rx = ThrottledWatchReceiver::new(rx, WATCHER_THROTTLE_INTERVAL);
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            warn!("skills watcher listener skipped: no Tokio runtime available");
            return;
        };
        handle.spawn(async move {
            loop {
                let event = tokio::select! {
                    _ = shutdown_token.cancelled() => break,
                    event = rx.recv() => event,
                };
                let Some(event) = event else {
                    break;
                };
                let changed = {
                    let roots = watched_roots
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    event
                        .paths
                        .iter()
                        .any(|path| is_skill_change(path, &roots, system_skills_root.as_path()))
                };
                if !changed {
                    continue;
                }
                skills_service.clear_cache();
                outgoing
                    .send_server_notification(ServerNotification::SkillsChanged(
                        SkillsChangedNotification {},
                    ))
                    .await;
            }
        });
    }
}

/// Whether a changed path can change the skills: a watched root itself, a Markdown file
/// (a `SKILL.md`, a command), or a directory (a skill folder added, moved or removed). The
/// system skills, which the legacy user-skills root holds in `.system`, other files, and
/// anything in a hidden folder, `__pycache__` or `node_modules` below the root do not
/// count, as in Claude Code, so that a script or a build run inside a skill's folder does
/// not reload the skills. A path under no known root counts.
fn is_skill_change(path: &Path, roots: &HashSet<PathBuf>, system_skills_root: &Path) -> bool {
    if path.starts_with(system_skills_root) {
        return false;
    }
    if roots.contains(path) {
        return true;
    }
    let Some(relative) = roots
        .iter()
        .filter_map(|root| path.strip_prefix(root).ok())
        .min_by_key(|relative| relative.components().count())
    else {
        return true;
    };
    let ignored = relative.components().any(|component| {
        let name = component.as_os_str().to_string_lossy();
        name.starts_with('.') || name == "__pycache__" || name == "node_modules"
    });
    if ignored {
        return false;
    }
    let extension = path.extension();
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
        || path.is_dir()
        // A directory that went away: its contents may have been skills.
        || (extension.is_none() && !path.exists())
}

#[cfg(test)]
#[path = "skills_watcher_tests.rs"]
mod tests;
