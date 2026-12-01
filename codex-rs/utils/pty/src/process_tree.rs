// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The processes that descend from a process group but left it.
//!
//! A command run under `timeout`, `setsid` or anything else that calls `setpgid` or `setsid` moves
//! into a group of its own, so signalling the command's group misses it and it outlives a timeout,
//! a stop or the exit. Claude Code kills the whole tree of the command's descendants (tree-kill);
//! these helpers find that tree, taken before the group is signalled, since a killed parent's
//! children are handed to init and can no longer be traced back to it.

use std::collections::HashSet;

/// One process: its ID, its parent's and its process group's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProcessEntry {
    pub(crate) pid: libc::pid_t,
    pub(crate) parent: libc::pid_t,
    pub(crate) group: libc::pid_t,
}

/// The processes outside `group` that descend from one of its members, parents before children.
pub(crate) fn descendants_outside_group(
    processes: &[ProcessEntry],
    group: libc::pid_t,
) -> Vec<libc::pid_t> {
    let mut reached: HashSet<libc::pid_t> = processes
        .iter()
        .filter(|process| process.group == group)
        .map(|process| process.pid)
        .collect();
    let mut outside = Vec::new();
    loop {
        let mut grew = false;
        for process in processes {
            if process.pid > 1
                && !reached.contains(&process.pid)
                && reached.contains(&process.parent)
            {
                reached.insert(process.pid);
                outside.push(process.pid);
                grew = true;
            }
        }
        if !grew {
            return outside;
        }
    }
}

/// The processes outside `group` that descend from one of its members, as the system lists them
/// now. Empty when the list cannot be read.
pub(crate) fn current_descendants_outside_group(group: libc::pid_t) -> Vec<libc::pid_t> {
    if group <= 1 {
        return Vec::new();
    }
    descendants_outside_group(&list_processes(), group)
}

/// Send `signal` to each process, ignoring those already gone.
pub(crate) fn signal_processes(pids: &[libc::pid_t], signal: libc::c_int) {
    for pid in pids {
        unsafe {
            libc::kill(*pid, signal);
        }
    }
}

#[cfg(target_os = "linux")]
fn list_processes() -> Vec<ProcessEntry> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            let (parent, group) = parse_proc_stat(&stat)?;
            Some(ProcessEntry { pid, parent, group })
        })
        .collect()
}

/// The parent and process group from a `/proc/<pid>/stat` line. The command name in parentheses
/// may itself hold spaces and parentheses, so the fields are read after its last `)`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_proc_stat(stat: &str) -> Option<(libc::pid_t, libc::pid_t)> {
    let mut fields = stat[stat.rfind(')')? + 1..].split_whitespace();
    let _state = fields.next()?;
    let parent = fields.next()?.parse().ok()?;
    let group = fields.next()?.parse().ok()?;
    Some((parent, group))
}

#[cfg(target_os = "macos")]
fn list_processes() -> Vec<ProcessEntry> {
    let Some(pids) = list_pids(|buffer, size| unsafe { libc::proc_listallpids(buffer, size) })
    else {
        return Vec::new();
    };
    pids.into_iter()
        .filter(|pid| *pid > 0)
        .filter_map(|pid| {
            let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
            let read = unsafe {
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDTBSDINFO,
                    0,
                    (&mut info as *mut libc::proc_bsdinfo).cast(),
                    size,
                )
            };
            (read == size).then_some(ProcessEntry {
                pid,
                parent: info.pbi_ppid as libc::pid_t,
                group: info.pbi_pgid as libc::pid_t,
            })
        })
        .collect()
}

/// Calls a libproc listing function with a buffer that grows until the list fits. The function
/// returns the number of IDs it wrote.
#[cfg(target_os = "macos")]
fn list_pids(
    fill: impl Fn(*mut libc::c_void, libc::c_int) -> libc::c_int,
) -> Option<Vec<libc::pid_t>> {
    let mut pids: Vec<libc::pid_t> = vec![0; 1024];
    loop {
        let size = libc::c_int::try_from(std::mem::size_of_val(pids.as_slice())).ok()?;
        let count = fill(pids.as_mut_ptr().cast(), size);
        if count < 0 {
            return None;
        }
        let count = count as usize;
        if count < pids.len() {
            pids.truncate(count);
            return Some(pids);
        }
        let grown = pids.len().checked_mul(2)?;
        pids.resize(grown, 0);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn list_processes() -> Vec<ProcessEntry> {
    Vec::new()
}

#[cfg(test)]
#[path = "process_tree_tests.rs"]
mod tests;
