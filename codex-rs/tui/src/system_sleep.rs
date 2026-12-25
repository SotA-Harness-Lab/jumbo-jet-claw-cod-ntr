// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed Windows-only code

//! Local operating-system suspend notifications for voice-session cleanup.

use crate::app_event::AppEvent;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;
use tokio::sync::mpsc::UnboundedSender;

/// Every view in one TUI shares a single voice owner. Keep the observation
/// and the current app mailbox together across view changes and reconnects.
#[derive(Clone, Debug)]
pub(crate) struct SystemSleepSender {
    state: Arc<Mutex<SleepState>>,
    #[cfg(target_os = "linux")]
    pub(crate) linux: linux::Control,
}

#[derive(Debug)]
struct SleepState {
    sender: UnboundedSender<AppEvent>,
    first: Option<Instant>,
    #[cfg(target_os = "macos")]
    started: Option<Instant>,
}

impl SystemSleepSender {
    pub(crate) fn new(sender: UnboundedSender<AppEvent>) -> Self {
        Self {
            state: Arc::new(Mutex::new(SleepState {
                sender,
                first: None,
                #[cfg(target_os = "macos")]
                started: None,
            })),
            #[cfg(target_os = "linux")]
            linux: linux::Control::default(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, SleepState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn replace(&self, sender: UnboundedSender<AppEvent>) {
        let mut state = self.state();
        state.sender = sender;
        // Reconnect discards the old mailbox, possibly with a wakeup still queued.
        if state.first.is_some() {
            let _ = state.sender.send(AppEvent::SystemSleep);
        }
    }

    pub(crate) fn begin_active_session(&self) -> Instant {
        let mut state = self.state();
        state.first = None;
        let start = Instant::now();
        #[cfg(target_os = "macos")]
        {
            state.started = Some(start);
        }
        start
    }

    pub(crate) fn observed_at(&self) -> Option<Instant> {
        #[cfg(target_os = "macos")]
        {
            let mut state = self.state();
            macos::observe(&mut state, macos::last_sleep);
            state.first
        }
        #[cfg(not(target_os = "macos"))]
        self.state().first
    }
}

#[cfg(any(test, target_os = "linux"))]
pub(crate) fn publish(app_event_tx: &SystemSleepSender) {
    let mut state = app_event_tx.state();
    state.first.get_or_insert_with(Instant::now);
    // An event only wakes the app. A new session clears the old observation
    // before accepting events, including a delayed wakeup from a previous call.
    let _ = state.sender.send(AppEvent::SystemSleep);
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod fallback {
    use super::*;

    #[derive(Default)]
    pub(crate) struct SystemSleepMonitor;

    pub(crate) fn start(_app_event_tx: SystemSleepSender) -> SystemSleepMonitor {
        SystemSleepMonitor
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use fallback as platform;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;

#[cfg(target_os = "linux")]
pub(crate) use platform::Control;
#[cfg(target_os = "linux")]
pub(crate) use platform::VoiceSession;
pub(crate) use platform::start;
