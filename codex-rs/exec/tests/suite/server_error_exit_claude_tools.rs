// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::write_claude_tools_on;

#[cfg(unix)]
#[tokio::test]
async fn sigterm_stops_the_command_and_child_with_blocked_json_stdout() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    check_sigterm_cleanup(BlockedPipe::JsonStdout).await
}

#[cfg(unix)]
#[tokio::test]
async fn sigterm_stops_the_command_and_child_with_blocked_human_stderr() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    check_sigterm_cleanup(BlockedPipe::HumanStderr).await
}
use core_test_support::claude_tools::ev_bash_call_with_args;

#[cfg(unix)]
async fn check_sigterm_cleanup(pipe: BlockedPipe) -> anyhow::Result<()> {
    use pretty_assertions::assert_eq;
    use std::process::Command;
    use tokio::io::AsyncReadExt;
    use tokio::time::timeout_at;

    core_test_support::skip_if_no_network!(Ok(()));
    core_test_support::skip_if_sandbox!(Ok(()));
    let test = test_codex_exec();
    write_claude_tools_on(test.home_path())?;
    let server = responses::start_mock_server().await;
    let fifo = test.cwd_path().join("ready");
    assert!(Command::new("mkfifo").arg(&fifo).status()?.success());
    let mut ready = tokio::net::unix::pipe::OpenOptions::new().open_receiver(&fifo)?;
    // The command appears in both the JSON start event and the human log.
    // Keep it larger than a typical pipe but below Linux's 128 KiB argument limit.
    // The FIFO byte signals that sleep has started. EOF requires both processes to exit.
    let padding = "x".repeat(112 * 1024);
    let args = serde_json::json!({
        "command": format!("exec > ready; sleep 60 & printf .; wait # {padding}"),
        "timeout": 60_000,
    });
    responses::mount_sse_once(
        &server,
        responses::sse(vec![
            ev_bash_call_with_args("wait", &args),
            responses::ev_completed("r1"),
        ]),
    )
    .await;

    let mut cmd = test.cmd_with_server(&server);
    #[cfg(target_os = "macos")]
    cmd.args(["--sandbox", "workspace-write"]);
    #[cfg(not(target_os = "macos"))]
    cmd.arg("--dangerously-bypass-approvals-and-sandbox");
    let mut cli = tokio::process::Command::new(cmd.get_program());
    cli.args(cmd.get_args())
        .envs(cmd.get_envs().filter_map(|(k, v)| v.map(|v| (k, v))))
        // Only the event processor should fill the pipe in this test.
        .env("RUST_LOG", "off")
        .current_dir(test.cwd_path())
        .arg("--skip-git-repo-check")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    match pipe {
        BlockedPipe::JsonStdout => cli.arg("--json").stdout(std::process::Stdio::piped()),
        BlockedPipe::HumanStderr => cli.stderr(std::process::Stdio::piped()),
    };
    let mut cli = cli.arg("wait").spawn()?;
    tokio::select! {
        byte = ready.read_u8() => byte?,
        status = cli.wait() => anyhow::bail!("exec exited before the command started: {status:?}"),
    };
    // Read into the large event, then hold the pipe open without draining it.
    let reader: &mut (dyn tokio::io::AsyncRead + Unpin) = match pipe {
        BlockedPipe::JsonStdout => cli.stdout.as_mut().expect("stdout is piped"),
        BlockedPipe::HumanStderr => cli.stderr.as_mut().expect("stderr is piped"),
    };
    reader.read_exact(&mut [0; 8192]).await?;
    let pid = cli.id().expect("exec is running").to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()?
            .success()
    );
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    assert_eq!(timeout_at(deadline, cli.wait()).await??.code(), Some(1));
    assert_eq!(timeout_at(deadline, ready.read(&mut [0])).await??, 0);
    Ok(())
}
