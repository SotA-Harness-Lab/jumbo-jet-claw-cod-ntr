// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Ctrl+C that ends a stuck interface, and the moment each input event was read.
//!
//! The interface reads input on its own task, between draws and the handling of other events.
//! While that task is busy (a long synchronous render, an await that does not return) nothing
//! reads the terminal: keys wait in the kernel, and raw mode makes Ctrl+C a key, not a signal.
//! A sentinel thread watches the event broker: when no stream has polled input for [`STALE`],
//! it reads the waiting events itself into the queue the streams hand out first, each stamped
//! with the moment it was read.
//!
//! - Ctrl+C pressed twice within [`QUIT_SHORTCUT_TIMEOUT`] while the interface reads nothing,
//!   and still not taken by it [`UNRESPONSIVE_GRACE`] after the second press, ends the process.
//!   Each step (restoring the terminal, clearing the program status, telling the user how to
//!   resume) runs on a thread of its own with a time limit, writes to the terminal device rather
//!   than through the stdout lock the stuck interface may hold, and cannot stop the next one.
//!   The child processes are reclaimed by the lifeline guard once the process has exited.
//! - A handler that measures time between keys (a double press, a key held through a view
//!   change) takes the moment the key was read from [`event_instant`], not the moment it is
//!   handled, which a busy interface delays.

use std::io::Write;
#[cfg(unix)]
use std::os::fd::FromRawFd;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::PoisonError;
#[cfg(unix)]
use std::sync::Weak;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

use crossterm::event::Event;
use crossterm::event::KeyCode;
use crossterm::event::KeyEventKind;
use crossterm::event::KeyModifiers;

#[cfg(unix)]
use super::event_stream::EventBroker;
use crate::bottom_pane::QUIT_SHORTCUT_TIMEOUT;

/// How long after the second Ctrl+C the interface may still take it before the process ends.
pub(crate) const UNRESPONSIVE_GRACE: Duration = Duration::from_secs(2);
/// How long the interface may poll no input before the sentinel reads it.
const STALE: Duration = Duration::from_millis(50);
const TICK: Duration = Duration::from_millis(20);
/// The time limit of each step of the forced exit.
const STEP_LIMIT: Duration = Duration::from_millis(500);
/// A process ended by Ctrl+C exits with 128 + SIGINT, by convention.
const INTERRUPTED_EXIT_CODE: i32 = 130;

// The moment the input event the interface is handling was read. One interface runs per
// process, and its handler may move between threads at each await.
static HANDLING_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// While it lives, [`event_instant`] answers with `read_at`, the moment the input event being
/// handled was read ([`super::TuiEventStream::read_at`]).
pub(crate) struct EventInstantScope(());

impl EventInstantScope {
    pub(crate) fn enter(read_at: Option<Instant>) -> Self {
        *HANDLING_AT.lock().unwrap_or_else(PoisonError::into_inner) = read_at;
        Self(())
    }
}

impl Drop for EventInstantScope {
    fn drop(&mut self) {
        *HANDLING_AT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// The moment the input event being handled was read, or now outside the handling of one.
pub(crate) fn event_instant() -> Instant {
    HANDLING_AT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .unwrap_or_else(Instant::now)
}

/// The session a forced exit tells the user how to resume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResumeTarget {
    pub(crate) thread_id: String,
    /// The session's file: only a session with one saved can be resumed.
    pub(crate) rollout_path: Option<PathBuf>,
    /// For a session on a server that keeps running, the command naming that server.
    pub(crate) reconnect_command: Option<Vec<String>>,
}

static RESUME_TARGET: Mutex<Option<ResumeTarget>> = Mutex::new(None);

/// Keep the session the interface shows, for a forced exit's notice.
pub(crate) fn publish_resume_target(target: Option<ResumeTarget>) {
    let mut current = RESUME_TARGET.lock().unwrap_or_else(PoisonError::into_inner);
    if *current != target {
        *current = target;
    }
}

/// What the forced exit tells the user, in the order written.
pub(crate) fn forced_exit_notice(target: Option<&ResumeTarget>) -> Vec<String> {
    let mut lines = vec![
        tr!("jjcn was not responding and was stopped after Ctrl+C was pressed twice.")
            .to_string(),
    ];
    let Some(target) = target else {
        return lines;
    };
    match &target.reconnect_command {
        Some(command) => {
            let mut command = command.clone();
            command.extend(["resume".to_string(), target.thread_id.clone()]);
            lines.push(tr!("To reconnect, run:").to_string());
            lines.push(format!(
                "  {}",
                crate::exec_command::escape_command(&command)
            ));
        }
        None if target
            .rollout_path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .is_some_and(|metadata| metadata.is_file() && metadata.len() > 0) =>
        {
            lines.push(tr!("To continue this session, run:").to_string());
            lines.push(format!("  jjcn resume {}", target.thread_id));
        }
        None => {}
    }
    lines
}

/// Whether `event` is a press of Ctrl+C.
pub(crate) fn is_ctrl_c(event: &Event) -> bool {
    matches!(
        event,
        Event::Key(key)
            if key.code == KeyCode::Char('c')
                && key.modifiers.contains(KeyModifiers::CONTROL)
                && key.kind == KeyEventKind::Press
    )
}

/// When to end the process: a double Ctrl+C read for an interface that has not taken it.
#[derive(Debug)]
pub(crate) struct EscapeWatch {
    grace: Duration,
    last_press: Option<Instant>,
    armed: Option<(u64, Instant)>,
}

impl EscapeWatch {
    pub(crate) fn new(grace: Duration) -> Self {
        Self {
            grace,
            last_press: None,
            armed: None,
        }
    }

    /// A Ctrl+C the sentinel read, as event `seq`, at `at`.
    pub(crate) fn on_ctrl_c(&mut self, seq: u64, at: Instant) {
        let double = self
            .last_press
            .is_some_and(|last| at.saturating_duration_since(last) <= QUIT_SHORTCUT_TIMEOUT);
        // Pressing on does not move the deadline: a user mashing Ctrl+C still gets out.
        if double && self.armed.is_none() {
            self.armed = Some((seq, at + self.grace));
        }
        self.last_press = Some(at);
    }

    /// Whether to end the process now. `is_unread` tells whether the interface has still not
    /// taken an event (`None` when that cannot be told now).
    pub(crate) fn should_force_exit(
        &mut self,
        now: Instant,
        is_unread: impl Fn(u64) -> Option<bool>,
    ) -> bool {
        let Some((seq, deadline)) = self.armed else {
            return false;
        };
        if is_unread(seq) == Some(false) {
            // The interface took the second press: it handles Ctrl+C itself.
            self.armed = None;
            return false;
        }
        now >= deadline
    }
}

#[cfg(unix)]
/// Start the sentinel of `broker`; it ends when the broker is dropped.
pub(super) fn spawn(broker: Weak<EventBroker>) {
    let spawned = std::thread::Builder::new()
        .name("jjcn-input-sentinel".to_string())
        .spawn(move || run(&broker));
    if let Err(err) = spawned {
        tracing::warn!(%err, "failed to start the input sentinel");
    }
}

#[cfg(unix)]
fn run(broker: &Weak<EventBroker>) {
    let mut watch = EscapeWatch::new(UNRESPONSIVE_GRACE);
    loop {
        std::thread::sleep(TICK);
        let Some(broker) = broker.upgrade() else {
            return;
        };
        if broker
            .since_input_poll()
            .is_some_and(|since| since >= STALE)
        {
            for (seq, at, event) in broker.read_unpolled_input(read_available) {
                if is_ctrl_c(&event) {
                    watch.on_ctrl_c(seq, at);
                }
            }
        }
        if watch.should_force_exit(Instant::now(), |seq| broker.is_unread(seq)) {
            force_exit();
        }
    }
}

/// An event available without waiting, unless another reader holds the terminal.
#[cfg(unix)]
fn read_available() -> Option<Event> {
    match crossterm::event::poll(Duration::ZERO) {
        Ok(true) => crossterm::event::try_read(),
        Ok(false) | Err(_) => None,
    }
}

/// Run `step` on a thread of its own and wait for it at most `limit`; a step still running
/// then is left behind, to end with the process. Whether the step succeeded in time.
pub(crate) fn run_bounded(
    name: &'static str,
    limit: Duration,
    step: impl FnOnce() -> std::io::Result<()> + Send + 'static,
) -> bool {
    let (done_tx, done_rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name(format!("jjcn-forced-exit-{name}"))
        .spawn(move || {
            let _ = done_tx.send(step());
        });
    if let Err(err) = spawned {
        tracing::error!(step = name, %err, "forced exit step did not start");
        return false;
    }
    match done_rx.recv_timeout(limit) {
        Ok(Ok(())) => return true,
        Ok(Err(err)) => tracing::error!(step = name, %err, "forced exit step failed"),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            tracing::error!(step = name, "forced exit step timed out");
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            tracing::error!(step = name, "forced exit step panicked");
        }
    }
    false
}

#[cfg(unix)]
fn open_terminal() -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).open("/dev/tty")
}

#[cfg(unix)]
fn force_exit() -> ! {
    tracing::warn!("the interface took no Ctrl+C for {UNRESPONSIVE_GRACE:?}; ending the process");
    let restored = run_bounded("restore", STEP_LIMIT, super::restore_for_forced_exit);
    run_bounded("program-status", STEP_LIMIT, || {
        crate::terminal_program_status::clear_terminal_program_status_on(&mut open_terminal()?)
    });
    let target = RESUME_TARGET
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    run_bounded("notice", STEP_LIMIT, move || {
        let mut notice = String::new();
        for line in forced_exit_notice(target.as_ref()) {
            // Raw mode may still be on if restoring failed: end lines with a carriage return.
            notice.push_str(&line);
            notice.push_str("\r\n");
        }
        // Stderr is written by its descriptor: the stuck interface may hold the lock of
        // `std::io::stderr`. Until restoring gave stderr back, the terminal device takes it.
        if restored {
            // SAFETY: descriptor 2 stays open for the life of the process; `ManuallyDrop`
            // keeps this handle from closing it.
            let mut stderr = std::mem::ManuallyDrop::new(unsafe {
                std::fs::File::from_raw_fd(libc::STDERR_FILENO)
            });
            stderr.write_all(notice.as_bytes())
        } else {
            open_terminal()?.write_all(notice.as_bytes())
        }
    });
    // SAFETY: ends the process at once, without running the handlers of a runtime that may be
    // stuck; the lifeline guard reclaims the children when the process is gone.
    unsafe { libc::_exit(INTERRUPTED_EXIT_CODE) }
}

#[cfg(test)]
#[path = "input_sentinel_tests.rs"]
mod tests;
