// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The guard process: the registry of process groups, and what it kills once the process that
//! forked it is gone.
//!
//! It runs in the child of a fork of a multithreaded process, so it makes async-signal-safe
//! calls only, allocates nothing (its memory is allocated before the fork) and never returns.

use std::io;
use std::os::fd::RawFd;

pub(crate) const REGISTER: u8 = b'R';
pub(crate) const RELEASE: u8 = b'U';
pub(crate) const RECORD_LEN: usize = 5;
/// The most process groups the guard holds at once.
pub(crate) const GROUP_CAPACITY: usize = 4096;
/// The most processes read when the tree below the groups is looked for.
const PROCESS_CAPACITY: usize = 32_768;
/// How often groups that are gone are forgotten: this bounds how long a group ID the system may
/// give to another process stays registered.
const PRUNE_INTERVAL_MS: libc::c_int = 1000;

pub(crate) fn encode(op: u8, group: libc::pid_t) -> [u8; RECORD_LEN] {
    let [a, b, c, d] = group.to_le_bytes();
    [op, a, b, c, d]
}

/// Write one record. A pipe write of at most `PIPE_BUF` bytes is atomic, so records written by
/// several threads never interleave.
pub(crate) fn write_record(fd: RawFd, record: &[u8; RECORD_LEN]) -> io::Result<()> {
    loop {
        // SAFETY: the buffer is valid for its length.
        let written = unsafe { libc::write(fd, record.as_ptr().cast(), RECORD_LEN) };
        if written == RECORD_LEN as isize {
            return Ok(());
        }
        if written == -1 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        return Err(io::Error::from_raw_os_error(libc::EIO));
    }
}

/// Whether a process group still has a member. A group the system refuses to signal (EPERM) is
/// taken to exist: keeping it costs at most a refused signal, forgetting it could leave it alive.
pub(crate) fn group_exists(group: libc::pid_t) -> bool {
    // SAFETY: signal 0 only checks that the group can be signalled.
    unsafe { libc::kill(-group, 0) == 0 || *errno() == libc::EPERM }
}

#[cfg(target_os = "linux")]
fn errno() -> *mut libc::c_int {
    // SAFETY: returns the calling thread's errno location.
    unsafe { libc::__errno_location() }
}

#[cfg(not(target_os = "linux"))]
fn errno() -> *mut libc::c_int {
    // SAFETY: returns the calling thread's errno location.
    unsafe { libc::__error() }
}

/// One process: its ID, its parent's and its process group's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProcessEntry {
    pub(crate) pid: libc::pid_t,
    pub(crate) parent: libc::pid_t,
    pub(crate) group: libc::pid_t,
}

/// Everything the guard uses, allocated before the fork.
pub(crate) struct Memory {
    pub(crate) registry: Registry,
    processes: Vec<ProcessEntry>,
    reached: Vec<bool>,
    #[cfg(target_os = "macos")]
    pids: Vec<libc::pid_t>,
}

impl Memory {
    pub(crate) fn new() -> Self {
        Self {
            registry: Registry::new(),
            processes: vec![ProcessEntry::default(); PROCESS_CAPACITY],
            reached: vec![false; PROCESS_CAPACITY],
            #[cfg(target_os = "macos")]
            pids: vec![0; PROCESS_CAPACITY],
        }
    }
}

/// The registered groups, in a table of fixed size.
pub(crate) struct Registry {
    groups: Vec<libc::pid_t>,
    len: usize,
}

impl Registry {
    pub(crate) fn new() -> Self {
        Self {
            groups: vec![0; GROUP_CAPACITY],
            len: 0,
        }
    }

    pub(crate) fn groups(&self) -> &[libc::pid_t] {
        &self.groups[..self.len]
    }

    pub(crate) fn apply(
        &mut self,
        [op, a, b, c, d]: [u8; RECORD_LEN],
        exists: impl Fn(libc::pid_t) -> bool,
    ) {
        let group = libc::pid_t::from_le_bytes([a, b, c, d]);
        if group <= 1 {
            return;
        }
        let position = self.groups().iter().position(|&known| known == group);
        match (op, position) {
            (REGISTER, None) => {
                if self.len == self.groups.len() {
                    self.prune(exists);
                }
                // A table full of live groups takes no more; the normal stop still applies.
                if self.len < self.groups.len() {
                    self.groups[self.len] = group;
                    self.len += 1;
                }
            }
            (RELEASE, Some(index)) => self.remove(index),
            _ => {}
        }
    }

    pub(crate) fn prune(&mut self, exists: impl Fn(libc::pid_t) -> bool) {
        let mut index = 0;
        while index < self.len {
            if exists(self.groups[index]) {
                index += 1;
            } else {
                self.remove(index);
            }
        }
    }

    fn remove(&mut self, index: usize) {
        self.len -= 1;
        self.groups[index] = self.groups[self.len];
    }
}

/// Mark in `reached` the processes of `processes` that are in one of `groups` or descend from
/// one that is.
pub(crate) fn mark_tree(processes: &[ProcessEntry], groups: &[libc::pid_t], reached: &mut [bool]) {
    for (process, reached) in processes.iter().zip(reached.iter_mut()) {
        *reached = groups.contains(&process.group);
    }
    loop {
        let mut grew = false;
        for index in 0..processes.len() {
            let process = processes[index];
            if reached[index] || process.pid <= 1 {
                continue;
            }
            let parent_reached = processes
                .iter()
                .zip(reached.iter())
                .any(|(candidate, &reached)| reached && candidate.pid == process.parent);
            if parent_reached {
                reached[index] = true;
                grew = true;
            }
        }
        if !grew {
            return;
        }
    }
}

#[cfg(any(target_os = "linux", test))]
/// The parent and process group in a `/proc/<pid>/stat` line, read after the command name's last
/// `)` since the name may itself hold spaces and parentheses.
pub(crate) fn parse_stat(stat: &[u8]) -> Option<(libc::pid_t, libc::pid_t)> {
    let close = stat.iter().rposition(|&byte| byte == b')')?;
    let mut fields = stat[close + 1..]
        .split(|&byte| byte == b' ')
        .filter(|field| !field.is_empty());
    let _state = fields.next()?;
    let parent = parse_pid(fields.next()?)?;
    let group = parse_pid(fields.next()?)?;
    Some((parent, group))
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_pid(digits: &[u8]) -> Option<libc::pid_t> {
    if digits.is_empty() || digits.len() > 10 {
        return None;
    }
    let mut value: i64 = 0;
    for &digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = value * 10 + i64::from(digit - b'0');
    }
    libc::pid_t::try_from(value).ok()
}

/// The guard's main function.
pub(crate) fn run(reader: RawFd, writer: RawFd, memory: &mut Memory) -> ! {
    detach(reader, writer);
    let mut buffer = [0_u8; 4096];
    let mut pending = 0_usize;
    loop {
        let mut poll = libc::pollfd {
            fd: reader,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd.
        if unsafe { libc::poll(&mut poll, 1, PRUNE_INTERVAL_MS) } == 0 {
            memory.registry.prune(group_exists);
            continue;
        }
        let free = &mut buffer[pending..];
        // SAFETY: the buffer is valid for its length.
        let count = unsafe { libc::read(reader, free.as_mut_ptr().cast(), free.len()) };
        if count == 0 {
            reclaim(memory);
        }
        if count < 0 {
            // SAFETY: errno of this thread.
            if unsafe { *errno() } == libc::EINTR {
                continue;
            }
            // Watching is lost while the owner may still live, and killing its children now
            // would be worse: the owner starts another guard on its next spawn.
            // SAFETY: ends the process without running anything of the parent's.
            unsafe { libc::_exit(1) };
        }
        let filled = pending + count as usize;
        let complete = filled - filled % RECORD_LEN;
        for &record in buffer[..complete].as_chunks::<RECORD_LEN>().0 {
            memory.registry.apply(record, group_exists);
        }
        buffer.copy_within(complete..filled, 0);
        pending = filled - complete;
    }
}

/// Leave the owner's session and signals, and close every descriptor but the pipe's read end, so
/// that no pipe or socket of the owner's is kept open by the guard.
fn detach(reader: RawFd, writer: RawFd) {
    // SAFETY: async-signal-safe calls on this process's own state.
    unsafe {
        libc::setsid();
        for signal in [
            libc::SIGHUP,
            libc::SIGINT,
            libc::SIGQUIT,
            libc::SIGTERM,
            libc::SIGPIPE,
            libc::SIGTSTP,
            libc::SIGTTIN,
            libc::SIGTTOU,
        ] {
            libc::signal(signal, libc::SIG_IGN);
        }
        libc::close(writer);
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        if null >= 0 {
            for fd in 0..=2 {
                libc::dup2(null, fd);
            }
        }
        close_all_except(reader);
        #[cfg(target_os = "linux")]
        libc::prctl(libc::PR_SET_NAME, c"jjcn-lifeline".as_ptr());
    }
}

/// Close every descriptor above stderr except `keep`.
unsafe fn close_all_except(keep: RawFd) {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `close_range` only closes descriptors of this process.
        let below = if keep > 3 {
            unsafe { libc::syscall(libc::SYS_close_range, 3_u32, (keep - 1) as u32, 0_u32) }
        } else {
            0
        };
        // SAFETY: as above.
        let above =
            unsafe { libc::syscall(libc::SYS_close_range, (keep + 1) as u32, u32::MAX, 0_u32) };
        if below == 0 && above == 0 {
            return;
        }
    }
    #[cfg(target_os = "macos")]
    {
        let mut descriptors = [libc::proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0,
        }; 1024];
        // SAFETY: `proc_pidinfo` writes descriptor records into the stack buffer.
        let bytes = unsafe {
            libc::proc_pidinfo(
                libc::getpid(),
                libc::PROC_PIDLISTFDS,
                0,
                descriptors.as_mut_ptr().cast(),
                std::mem::size_of_val(&descriptors) as libc::c_int,
            )
        };
        if bytes > 0 && (bytes as usize) < std::mem::size_of_val(&descriptors) {
            let count = bytes as usize / std::mem::size_of::<libc::proc_fdinfo>();
            for descriptor in descriptors.iter().take(count) {
                if descriptor.proc_fd > 2 && descriptor.proc_fd != keep {
                    // SAFETY: closes a descriptor of this process.
                    unsafe { libc::close(descriptor.proc_fd) };
                }
            }
            return;
        }
    }
    // SAFETY: getrlimit writes into the struct.
    let mut limit: libc::rlimit = unsafe { std::mem::zeroed() };
    let limit = if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } == 0 {
        limit.rlim_cur.min(1 << 20) as RawFd
    } else {
        65_536
    };
    for fd in 3..limit.max(keep + 1) {
        if fd != keep {
            // SAFETY: closes a descriptor of this process, or fails on one not open.
            unsafe { libc::close(fd) };
        }
    }
}

/// Kill the registered groups and the processes that descend from them in groups of their own,
/// then exit.
fn reclaim(memory: &mut Memory) -> ! {
    let Memory {
        registry,
        processes,
        reached,
        #[cfg(target_os = "macos")]
        pids,
    } = memory;
    let groups = registry.groups();
    // Stopped, the groups' members can start no process that the list below would miss.
    for &group in groups {
        // SAFETY: killpg only sends a signal.
        unsafe { libc::killpg(group, libc::SIGSTOP) };
    }
    #[cfg(target_os = "macos")]
    let count = list_processes(processes, pids);
    #[cfg(not(target_os = "macos"))]
    let count = list_processes(processes);
    let processes = &processes[..count];
    let reached = &mut reached[..count];
    mark_tree(processes, groups, reached);
    for &group in groups {
        // SAFETY: killpg only sends a signal; errno is this thread's.
        let denied = unsafe { libc::killpg(group, libc::SIGKILL) == -1 && *errno() == libc::EPERM };
        if denied {
            // macOS refuses a group signal when one member may not be signalled: kill the
            // others one by one.
            for process in processes.iter().filter(|process| process.group == group) {
                // SAFETY: kill only sends a signal.
                unsafe { libc::kill(process.pid, libc::SIGKILL) };
            }
        }
    }
    for (process, &reached) in processes.iter().zip(reached.iter()) {
        if reached && process.pid > 1 && !groups.contains(&process.group) {
            // SAFETY: kill only sends a signal.
            unsafe { libc::kill(process.pid, libc::SIGKILL) };
        }
    }
    // SAFETY: ends the process without running anything of the parent's.
    unsafe { libc::_exit(0) }
}

#[cfg(target_os = "macos")]
fn list_processes(processes: &mut [ProcessEntry], pids: &mut [libc::pid_t]) -> usize {
    let size = std::mem::size_of_val(pids).min(libc::c_int::MAX as usize) as libc::c_int;
    // SAFETY: `proc_listallpids` writes at most `size` bytes of IDs into the buffer.
    let listed = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    let listed = usize::try_from(listed).unwrap_or(0).min(pids.len());
    let mut count = 0;
    for &pid in &pids[..listed] {
        if pid <= 0 || count == processes.len() {
            continue;
        }
        // SAFETY: the struct is plain data that `proc_pidinfo` fills.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: `proc_pidinfo` writes at most `size` bytes into `info`.
        let read = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            )
        };
        if read == size {
            processes[count] = ProcessEntry {
                pid,
                parent: info.pbi_ppid as libc::pid_t,
                group: info.pbi_pgid as libc::pid_t,
            };
            count += 1;
        }
    }
    count
}

#[cfg(target_os = "linux")]
fn list_processes(processes: &mut [ProcessEntry]) -> usize {
    // SAFETY: open of a constant path.
    let dir = unsafe {
        libc::open(
            c"/proc".as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    };
    if dir < 0 {
        return 0;
    }
    let mut count = 0;
    let mut buffer = [0_u8; 8192];
    loop {
        // SAFETY: getdents64 writes at most the buffer's length.
        let read =
            unsafe { libc::syscall(libc::SYS_getdents64, dir, buffer.as_mut_ptr(), buffer.len()) };
        if read <= 0 {
            break;
        }
        let read = read as usize;
        let mut offset = 0;
        // `struct linux_dirent64`: `d_ino` (8 bytes), `d_off` (8), `d_reclen` (2), `d_type` (1),
        // `d_name`.
        while offset + 19 <= read {
            let record_len =
                u16::from_ne_bytes([buffer[offset + 16], buffer[offset + 17]]) as usize;
            if record_len == 0 || offset + record_len > read {
                break;
            }
            let name = &buffer[offset + 19..offset + record_len];
            let name = &name[..name
                .iter()
                .position(|&byte| byte == 0)
                .unwrap_or(name.len())];
            if count < processes.len()
                && let Some(pid) = parse_pid(name)
                && let Some((parent, group)) = read_stat(pid)
            {
                processes[count] = ProcessEntry { pid, parent, group };
                count += 1;
            }
            offset += record_len;
        }
    }
    // SAFETY: closes the descriptor opened above.
    unsafe { libc::close(dir) };
    count
}

#[cfg(target_os = "linux")]
fn read_stat(pid: libc::pid_t) -> Option<(libc::pid_t, libc::pid_t)> {
    let mut path = [0_u8; 32];
    let mut len = 0;
    for &byte in b"/proc/" {
        path[len] = byte;
        len += 1;
    }
    let mut digits = [0_u8; 10];
    let mut digit_count = 0;
    let mut rest = pid;
    loop {
        digits[digit_count] = b'0' + (rest % 10) as u8;
        digit_count += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    for index in (0..digit_count).rev() {
        path[len] = digits[index];
        len += 1;
    }
    for &byte in b"/stat" {
        path[len] = byte;
        len += 1;
    }
    // The array was zeroed, so the path ends with a NUL.
    // SAFETY: a NUL-terminated path in a stack buffer.
    let fd = unsafe { libc::open(path.as_ptr().cast(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    let mut stat = [0_u8; 1024];
    // SAFETY: the buffer is valid for its length.
    let read = unsafe { libc::read(fd, stat.as_mut_ptr().cast(), stat.len()) };
    // SAFETY: closes the descriptor opened above.
    unsafe { libc::close(fd) };
    let read = usize::try_from(read).ok()?;
    parse_stat(&stat[..read])
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn list_processes(_processes: &mut [ProcessEntry]) -> usize {
    0
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
