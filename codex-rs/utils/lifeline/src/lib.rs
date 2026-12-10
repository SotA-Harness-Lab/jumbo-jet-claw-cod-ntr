// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The process groups of a process's children, reclaimed when that process dies in any way,
//! a SIGKILL and a panic included, when none of its own cleanup can run.
//!
//! A guard process, forked on first use, holds the only read end of a pipe whose write end only
//! this process holds (close-on-exec, so no child keeps it past its exec). The kernel closes the
//! write end however this process ends; the guard then reads end of file and kills every process
//! group registered with it, together with every process descended from one of them that moved
//! to a group or session of its own (`timeout`, `setsid`), as the normal stop of a command does.
//!
//! - [`prepare`] starts the guard, so that a spawn fails before its child exists when the guard
//!   cannot be started;
//! - [`adopt`] registers a child's process group once it is spawned, and [`release`] withdraws a
//!   group that is meant to outlive this process (a helper a hook left running on purpose);
//! - this process keeps the set of groups it adopted, so a guard that died is replaced on the
//!   next call and told every group still alive;
//! - the guard forgets groups that are gone every second, so that a group ID the system gave to
//!   another process later is not killed.
//!
//! `PR_SET_PDEATHSIG` is not used for this: it follows the thread that spawned the child, not the
//! process, and reaches the direct child only. A child is not reclaimed if this process dies in
//! the microseconds between its spawn and its [`adopt`].
//!
//! On platforms other than Unix the functions do nothing.

use std::io;

#[cfg(unix)]
mod guard;

#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::fd::FromRawFd;
    use std::os::fd::OwnedFd;
    use std::os::fd::RawFd;
    use std::sync::Mutex;
    use std::sync::MutexGuard;
    use std::sync::PoisonError;

    use crate::guard;

    struct Guard {
        writer: OwnedFd,
        pid: libc::pid_t,
    }

    impl Guard {
        fn start() -> io::Result<Self> {
            let (reader, writer) = cloexec_pipe()?;
            // Everything the guard uses is allocated here: after a fork of a multithreaded
            // process the child may not allocate.
            let mut memory = guard::Memory::new();
            // SAFETY: the child runs only async-signal-safe calls on memory allocated before the
            // fork, and never returns.
            let pid = unsafe { libc::fork() };
            if pid < 0 {
                return Err(io::Error::last_os_error());
            }
            if pid == 0 {
                guard::run(reader.as_raw_fd(), writer.as_raw_fd(), &mut memory);
            }
            // This process must hold no read end, or a dead guard would never give EPIPE.
            drop(reader);
            Ok(Self { writer, pid })
        }

        fn is_alive(&self) -> bool {
            let mut status = 0;
            // SAFETY: the guard is a child of this process; WNOHANG never blocks.
            unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) == 0 }
        }

        fn send(&self, op: u8, group: libc::pid_t) -> io::Result<()> {
            guard::write_record(self.writer.as_raw_fd(), &guard::encode(op, group))
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            // A guard is dropped once it is found dead; collect its exit status if it is there.
            let mut status = 0;
            // SAFETY: see `is_alive`.
            unsafe {
                libc::waitpid(self.pid, &mut status, libc::WNOHANG);
            }
        }
    }

    struct State {
        guard: Option<Guard>,
        groups: Vec<libc::pid_t>,
    }

    static STATE: Mutex<State> = Mutex::new(State {
        guard: None,
        groups: Vec::new(),
    });

    fn lock() -> MutexGuard<'static, State> {
        STATE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    impl State {
        /// The running guard, started (and told every group still alive) when there is none.
        fn guard(&mut self) -> io::Result<&Guard> {
            if self.guard.as_ref().is_some_and(Guard::is_alive) {
                return self
                    .guard
                    .as_ref()
                    .ok_or_else(|| io::Error::other("no guard"));
            }
            self.guard = None;
            self.groups.retain(|&group| guard::group_exists(group));
            let started = Guard::start()?;
            for &group in &self.groups {
                started.send(guard::REGISTER, group)?;
            }
            Ok(self.guard.insert(started))
        }
    }

    pub(crate) fn prepare() -> io::Result<()> {
        lock().guard().map(|_| ())
    }

    pub(crate) fn adopt(group: libc::pid_t) -> io::Result<()> {
        let mut state = lock();
        state
            .groups
            .retain(|&known| known != group && guard::group_exists(known));
        if state.groups.len() >= guard::GROUP_CAPACITY {
            return Err(io::Error::other(
                "too many process groups to reclaim on exit",
            ));
        }
        state.groups.push(group);
        if state
            .guard()
            .and_then(|running| running.send(guard::REGISTER, group))
            .is_ok()
        {
            return Ok(());
        }
        // The guard died after it was last checked; its successor is told every group.
        state.guard = None;
        state.guard().map(|_| ())
    }

    pub(crate) fn release(group: libc::pid_t) {
        let mut state = lock();
        state.groups.retain(|&known| known != group);
        if let Some(running) = state.guard.as_ref() {
            // A guard that cannot be told is dead and holds no group any more.
            let _ = running.send(guard::RELEASE, group);
        }
    }

    pub(crate) fn kill_group(group: libc::pid_t) {
        // SAFETY: killpg only sends a signal.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
    }

    pub(crate) fn guard_pid() -> Option<libc::pid_t> {
        lock()
            .guard
            .as_ref()
            .filter(|running| running.is_alive())
            .map(|running| running.pid)
    }

    fn cloexec_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
        let mut fds: [RawFd; 2] = [0; 2];
        #[cfg(target_os = "linux")]
        // SAFETY: pipe2 writes two descriptors into the array.
        let created = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
        #[cfg(not(target_os = "linux"))]
        // SAFETY: pipe writes two descriptors into the array.
        let created = unsafe { libc::pipe(fds.as_mut_ptr()) };
        if created == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both descriptors were just created and are owned by nothing else.
        let pipe = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        #[cfg(not(target_os = "linux"))]
        for fd in [pipe.0.as_raw_fd(), pipe.1.as_raw_fd()] {
            // SAFETY: fcntl only changes the flags of a descriptor this function owns.
            if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } == -1 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(pipe)
    }
}

#[cfg(not(unix))]
mod unix {
    use std::io;

    pub(crate) fn prepare() -> io::Result<()> {
        Ok(())
    }

    pub(crate) fn adopt(_group: i32) -> io::Result<()> {
        Ok(())
    }

    pub(crate) fn release(_group: i32) {}

    pub(crate) fn guard_pid() -> Option<i32> {
        None
    }

    pub(crate) fn kill_group(_group: i32) {}
}

fn group_id(process_group: u32) -> io::Result<i32> {
    i32::try_from(process_group)
        .ok()
        .filter(|group| *group > 1)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid process group ID {process_group}"),
            )
        })
}

/// Start the guard if it is not running, so that a spawn can fail before its child exists.
pub fn prepare() -> io::Result<()> {
    unix::prepare()
}

/// Register the process group `process_group`, led by a child just spawned, to be killed when
/// this process dies. On an error the group is not registered and the caller should stop the
/// child rather than leave it unreclaimed.
pub fn adopt(process_group: u32) -> io::Result<()> {
    unix::adopt(group_id(process_group)?)
}

/// [`adopt`], killing the group when it cannot be registered.
pub fn adopt_or_kill(process_group: u32) -> io::Result<()> {
    let adopted = adopt(process_group);
    if adopted.is_err()
        && let Ok(group) = group_id(process_group)
    {
        unix::kill_group(group);
    }
    adopted
}

/// Withdraw `process_group`, so that it outlives this process.
pub fn release(process_group: u32) {
    if let Ok(group) = group_id(process_group) {
        unix::release(group);
    }
}

/// The guard's process ID while it runs, for tests.
#[doc(hidden)]
pub fn guard_pid() -> Option<u32> {
    unix::guard_pid().and_then(|pid| u32::try_from(pid).ok())
}
