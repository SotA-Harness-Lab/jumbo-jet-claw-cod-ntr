// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A process killed with SIGKILL leaves none of the process groups it adopted running, nor the
//! processes that left them, and the groups it released outlive it.

#![cfg(any(target_os = "linux", target_os = "macos"))]
#![allow(clippy::expect_used)]

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

const LIMIT: Duration = Duration::from_secs(10);
const DIR: &str = "LIFELINE_TEST_DIR";

fn spawn_group(command: &mut Command) -> u32 {
    codex_utils_lifeline::prepare().expect("prepare the guard");
    let child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn");
    let pid = child.id();
    codex_utils_lifeline::adopt(pid).expect("adopt");
    // The group is reclaimed by the guard or by the test, not by this handle.
    std::mem::forget(child);
    pid
}

#[test]
#[ignore = "run by sigkilled_owner_leaves_no_adopted_process_running"]
fn owner_fixture() {
    let dir = PathBuf::from(std::env::var_os(DIR).expect("fixture directory"));
    let owned = spawn_group(Command::new("/bin/sh").current_dir(&dir).args([
        "-c",
        "sleep 300 & echo $! > grandchild; \
         perl -e 'setpgrp(0,0); exec @ARGV' sleep 301 & echo $! > escaped; \
         exec sleep 302",
    ]));
    let released = spawn_group(Command::new("sleep").arg("303"));
    codex_utils_lifeline::release(released);

    // A guard that died is replaced on the next call and told every group still adopted.
    let guard = codex_utils_lifeline::guard_pid().expect("a running guard");
    let guard = guard as libc::pid_t;
    unsafe {
        assert_eq!(libc::kill(guard, libc::SIGKILL), 0);
        let mut status = 0;
        assert_eq!(libc::waitpid(guard, &mut status, 0), guard);
    }
    codex_utils_lifeline::prepare().expect("a dead guard is replaced");
    assert_ne!(codex_utils_lifeline::guard_pid(), Some(guard as u32));

    wait_for_file(&dir.join("escaped"));
    std::fs::write(dir.join("pids.tmp"), format!("{owned} {released}")).expect("write pids");
    std::fs::rename(dir.join("pids.tmp"), dir.join("pids")).expect("publish pids");
    loop {
        std::thread::park();
    }
}

#[test]
fn sigkilled_owner_leaves_no_adopted_process_running() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut owner = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", "owner_fixture", "--ignored", "--nocapture"])
        .env(DIR, dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .expect("start the owner");

    let pids = wait_for_file(&dir.path().join("pids"));
    let mut pids = pids
        .split_whitespace()
        .map(|pid| pid.parse::<i32>().expect("pid"));
    let (owned, released) = (pids.next().expect("owned"), pids.next().expect("released"));
    let grandchild = read_pid(&dir.path().join("grandchild"));
    let escaped = read_pid(&dir.path().join("escaped"));
    assert!(exists(-owned) && exists(grandchild) && exists(escaped) && exists(-released));
    assert_ne!(
        unsafe { libc::getpgid(escaped) },
        owned,
        "the escaped process left the group"
    );

    unsafe { libc::kill(owner.id() as i32, libc::SIGKILL) };
    owner.wait().expect("reap the owner");

    let gone = wait_until(|| !exists(-owned) && !exists(grandchild) && !exists(escaped));
    let released_alive = exists(-released);
    for target in [-owned, grandchild, escaped, -released] {
        unsafe { libc::kill(target, libc::SIGKILL) };
    }
    assert!(gone, "an adopted process outlived its owner's SIGKILL");
    assert!(released_alive, "a released group must outlive its owner");
}

#[test]
fn the_spawning_thread_ending_kills_nothing() {
    let pid = std::thread::spawn(|| spawn_group(Command::new("sleep").arg("300")))
        .join()
        .expect("spawning thread");
    std::thread::sleep(Duration::from_millis(300));
    let alive = exists(pid as i32);
    unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
    assert!(alive, "the child died with the thread that spawned it");
}

#[test]
fn group_ids_that_would_signal_everything_are_refused() {
    for group in [0, 1, u32::MAX] {
        assert!(codex_utils_lifeline::adopt(group).is_err());
    }
}

fn exists(target: i32) -> bool {
    unsafe { libc::kill(target, 0) == 0 }
}

fn read_pid(path: &Path) -> i32 {
    wait_for_file(path).trim().parse().expect("pid")
}

fn wait_until(condition: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + LIMIT;
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    condition()
}

fn wait_for_file(path: &Path) -> String {
    let deadline = Instant::now() + LIMIT;
    loop {
        if let Ok(contents) = std::fs::read_to_string(path)
            && !contents.trim().is_empty()
        {
            return contents;
        }
        assert!(Instant::now() < deadline, "no {path:?} in time");
        std::thread::sleep(Duration::from_millis(10));
    }
}
