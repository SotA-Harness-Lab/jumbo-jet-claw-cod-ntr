// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::write_claude_tools_on;
use core_test_support::skip_if_no_network;

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_resume_enforces_read_only_on_first_shell_call() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    core_test_support::skip_if_sandbox!(Ok(()));
    #[cfg(target_os = "linux")]
    if super::super::sandbox::linux_sandbox_test_env()
        .await
        .is_none()
    {
        return Ok(());
    }

    let test = test_codex_exec();
    write_claude_tools_on(test.home_path())?;
    let server = responses::start_sse_server().await;
    std::fs::write(
        test.home_path().join("config.toml"),
        "default_permissions = ':workspace'",
    )?;
    let shell_args = serde_json::json!({
        "command": "printf 'shell reached\\n'; printf probe > resume-write.txt",
    });
    let mock = responses::mount_sse_sequence(
        &server,
        vec![
            exec_sse_response(/*index*/ 0),
            responses::sse(vec![
                responses::ev_function_call("write-probe", "Bash", &shell_args.to_string()),
                responses::ev_completed("response-with-probe"),
            ]),
            exec_sse_response(/*index*/ 2),
        ],
    )
    .await;

    let marker = format!("resume-enforcement-{}", Uuid::new_v4());
    test.cmd_with_server(&server)
        .args([
            "--skip-git-repo-check",
            "-c",
            "default_permissions=':read-only'",
        ])
        .arg(&marker)
        .assert()
        .success();
    let path = find_session_file_containing_marker(&test.home_path().join("sessions"), &marker)
        .context("missing initial session")?;
    let session_id = extract_conversation_id(&path);

    test.cmd_with_server(&server)
        .args([
            "--skip-git-repo-check",
            "resume",
            &session_id,
            "check workspace write access",
        ])
        .assert()
        .success();

    let tool_output = mock
        .last_request()
        .and_then(|request| request.function_call_output_text("write-probe"))
        .context("missing first-turn shell output")?;
    assert!(
        tool_output.lines().any(|line| line == "shell reached"),
        "the shell did not start: {tool_output}",
    );
    let tool_output_lower = tool_output.to_ascii_lowercase();
    assert!(
        [
            "permission denied",
            "operation not permitted",
            "read-only file system"
        ]
        .iter()
        .any(|denial| tool_output_lower.contains(denial)),
        "expected the shell write to be denied: {tool_output}",
    );
    assert!(!test.cwd_path().join("resume-write.txt").try_exists()?);
    Ok(())
}
