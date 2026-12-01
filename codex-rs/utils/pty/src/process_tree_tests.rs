// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

use anyhow::Context;
use anyhow::Result;
use pretty_assertions::assert_eq;
use tokio::io::AsyncBufReadExt;
use tokio::io::BufReader;
use tokio::process::Command;

use super::ProcessEntry;
use super::descendants_outside_group;
use super::parse_proc_stat;

fn entry(pid: libc::pid_t, parent: libc::pid_t, group: libc::pid_t) -> ProcessEntry {
    ProcessEntry { pid, parent, group }
}

#[test]
fn finds_descendants_that_left_the_group_at_any_depth() {
    let processes = [
        entry(1, 0, 1),
        entry(100, 1, 100),
        // The group: a shell and a member it started.
        entry(200, 100, 200),
        entry(201, 200, 200),
        // `timeout` in a group of its own, and the command under it.
        entry(300, 200, 300),
        entry(301, 300, 300),
        // A child of a member, started in a new session by `setsid`.
        entry(400, 201, 400),
        // Unrelated processes, one of them a child of init.
        entry(500, 1, 500),
        entry(501, 100, 100),
    ];

    assert_eq!(
        descendants_outside_group(&processes, 200),
        vec![300, 301, 400]
    );
}

#[test]
fn leaves_out_the_group_itself_and_its_parents() {
    let processes = [entry(1, 0, 1), entry(200, 1, 200), entry(201, 200, 200)];

    assert_eq!(
        descendants_outside_group(&processes, 200),
        Vec::<i32>::new()
    );
}

#[test]
fn never_looks_at_init_or_the_kernel() {
    assert_eq!(
        super::current_descendants_outside_group(1),
        Vec::<i32>::new()
    );
    assert_eq!(
        super::current_descendants_outside_group(0),
        Vec::<i32>::new()
    );
}

#[test]
fn reads_parent_and_group_after_the_last_parenthesis() {
    assert_eq!(
        parse_proc_stat("4242 (a) b (c)) S 17 4242 4242 0 -1 4194560"),
        Some((17, 4242))
    );
    assert_eq!(parse_proc_stat("4242 (sleep"), None);
}

fn alive(pid: libc::pid_t) -> bool {
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    // A killed process whose new parent does not reap it (PID 1 of a container) stays a zombie.
    #[cfg(target_os = "linux")]
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        && let Some(rest) = stat.rfind(')').map(|end| &stat[end + 1..])
    {
        return !rest.trim_start().starts_with('Z');
    }
    true
}

async fn wait_until(what: &str, condition: impl Fn() -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        anyhow::ensure!(Instant::now() < deadline, "timed out waiting until {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(())
}

/// Starts a shell in a group of its own that runs one sleep in a new process group (as `timeout`
/// does) and one in a new session (as `setsid` does), and returns the shell and the two sleeps.
async fn spawn_escaping_command() -> Result<(tokio::process::Child, u32, [libc::pid_t; 2])> {
    let script = r#"perl -e 'setpgrp(0, 0); exec "sleep", "30"' & group=$!
perl -MPOSIX -e 'POSIX::setsid(); exec "sleep", "30"' & session=$!
printf '%s %s\n' "$group" "$session"
wait"#;
    let mut shell = Command::new("/bin/sh")
        .args(["-c", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .process_group(0)
        .spawn()?;
    let group = shell.id().context("shell has no process ID")?;
    let stdout = shell.stdout.take().context("shell has no stdout")?;
    let line = tokio::time::timeout(
        Duration::from_secs(10),
        BufReader::new(stdout).lines().next_line(),
    )
    .await??
    .context("shell printed no IDs")?;
    let (first, second) = line.split_once(' ').context("invalid IDs")?;
    let escaped = [first.parse()?, second.parse()?];
    for pid in escaped {
        wait_until("the sleep has left the shell's group", || {
            let current = unsafe { libc::getpgid(pid) };
            current != -1 && current != group as libc::pid_t
        })
        .await?;
    }
    Ok((shell, group, escaped))
}

#[tokio::test]
async fn kill_process_group_kills_descendants_in_groups_of_their_own() -> Result<()> {
    let (mut shell, group, escaped) = spawn_escaping_command().await?;

    crate::process_group::kill_process_group(group)?;

    shell.wait().await?;
    for pid in escaped {
        wait_until("the escaped sleep is gone", || !alive(pid)).await?;
    }
    Ok(())
}

#[tokio::test]
async fn terminate_process_group_terminates_descendants_in_groups_of_their_own() -> Result<()> {
    let (mut shell, group, escaped) = spawn_escaping_command().await?;

    assert!(crate::process_group::terminate_process_group(group)?);

    shell.wait().await?;
    for pid in escaped {
        wait_until("the escaped sleep is gone", || !alive(pid)).await?;
    }
    Ok(())
}
