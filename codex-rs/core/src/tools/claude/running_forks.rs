// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The `context: fork` skills that run in the background, by session: Claude Code waits for
//! the result of a forked skill invoked while an earlier invocation of the same skill is
//! still running, instead of starting a second one in the background.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_protocol::SessionId;
use codex_protocol::ThreadId;

/// The agents of the background invocations of each skill of each session.
#[derive(Debug, Default)]
pub(super) struct RunningForks {
    agents: Mutex<HashMap<(SessionId, String), Vec<ThreadId>>>,
}

/// The background forks of every session of this process.
pub(super) static RUNNING_FORKS: LazyLock<RunningForks> = LazyLock::new(RunningForks::default);

impl RunningForks {
    /// The agents started for `skill` in `session` that were not yet seen to have ended.
    pub(super) fn started_for(&self, session: SessionId, skill: &str) -> Vec<ThreadId> {
        self.agents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(session, skill.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    /// Records that `agent` runs `skill` in the background of `session`.
    pub(super) fn started(&self, session: SessionId, skill: &str, agent: ThreadId) {
        self.agents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry((session, skill.to_string()))
            .or_default()
            .push(agent);
    }

    /// Forgets the agents of `skill` in `session` that have ended, and the skill with its
    /// last one.
    pub(super) fn ended(&self, session: SessionId, skill: &str, ended: &[ThreadId]) {
        let mut agents = self.agents.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (session, skill.to_string());
        if let Some(running) = agents.get_mut(&key) {
            running.retain(|agent| !ended.contains(agent));
            if running.is_empty() {
                agents.remove(&key);
            }
        }
    }
}

#[cfg(test)]
#[path = "running_forks_tests.rs"]
mod tests;
