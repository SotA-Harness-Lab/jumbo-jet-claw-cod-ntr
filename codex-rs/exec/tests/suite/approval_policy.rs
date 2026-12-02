// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: marked the remaining Windows-only code; tests of
// --dangerously-approve-everything

// WINDOWS-REMNANT
#![cfg(not(target_os = "windows"))]
#![allow(clippy::unwrap_used)]

use core_test_support::responses;
use core_test_support::test_codex_exec::test_codex_exec;

async fn run_exec_with_config(config_toml: &str, extra_args: &[&str]) -> anyhow::Result<String> {
    let test = test_codex_exec();
    std::fs::write(test.home_path().join("config.toml"), config_toml)?;

    let server = responses::start_mock_server().await;
    let body = responses::sse(vec![
        responses::ev_response_created("response_1"),
        responses::ev_assistant_message("response_1", "done"),
        responses::ev_completed("response_1"),
    ]);
    responses::mount_sse_once(&server, body).await;

    let mut cmd = test.cmd_with_server(&server);
    let output = cmd
        .arg("--skip-git-repo-check")
        .args(extra_args)
        .arg("check approval mode")
        .output()?;

    assert!(output.status.success(), "exec run failed: {output:?}");

    Ok(String::from_utf8(output.stderr)?)
}

async fn run_exec_with_auto_review_config(extra_args: &[&str]) -> anyhow::Result<String> {
    run_exec_with_config(
        r#"
approval_policy = "on-request"
approvals_reviewer = "auto_review"
"#,
        extra_args,
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_preserves_on_request_for_auto_review_config() -> anyhow::Result<()> {
    let stderr = run_exec_with_auto_review_config(&[]).await?;
    assert!(
        stderr.contains("approval: on-request"),
        "stderr missing preserved auto-review approval mode: {stderr}"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_approve_for_me_flag_sets_approval_mode_and_sandbox() -> anyhow::Result<()> {
    let stderr = run_exec_with_config("", &["--approve-for-me"]).await?;
    assert!(
        stderr.contains("approval: on-request"),
        "stderr missing --approve-for-me approval mode: {stderr}"
    );
    assert!(
        stderr.contains("sandbox: workspace-write"),
        "stderr missing --approve-for-me sandbox mode: {stderr}"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_bypass_preserves_never_for_auto_review_config() -> anyhow::Result<()> {
    let stderr =
        run_exec_with_auto_review_config(&["--dangerously-bypass-approvals-and-sandbox"]).await?;
    assert!(
        stderr.contains("approval: never"),
        "stderr missing bypass approval mode: {stderr}"
    );

    Ok(())
}

/// Runs, with `flag`, a command that a `prompt` rule of the user's asks about, and returns
/// what the model was told about it.
async fn run_exec_with_prompt_rule(flag: &str) -> anyhow::Result<String> {
    let test = test_codex_exec();
    let rules = test.home_path().join("rules");
    std::fs::create_dir_all(&rules)?;
    std::fs::write(
        rules.join("ask.rules"),
        r#"prefix_rule(pattern=["echo"], decision="prompt")"#,
    )?;

    let server = responses::start_mock_server().await;
    let args = serde_json::json!({ "cmd": "echo asked-and-ran", "login": false }).to_string();
    let mock = responses::mount_sse_sequence(
        &server,
        vec![
            responses::sse(vec![
                responses::ev_function_call("call", "exec_command", &args),
                responses::ev_completed("response-1"),
            ]),
            responses::sse(vec![
                responses::ev_assistant_message("message", "done"),
                responses::ev_completed("response-2"),
            ]),
        ],
    )
    .await;

    let output = test
        .cmd_with_server(&server)
        .arg("--skip-git-repo-check")
        .arg(flag)
        .arg("run it")
        .output()?;
    let told = mock
        .function_call_output_text("call")
        .unwrap_or_else(|| panic!("no tool output: {output:?}"));
    Ok(told)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_approve_everything_says_yes_to_a_rule_that_asks() -> anyhow::Result<()> {
    let told = run_exec_with_prompt_rule("--dangerously-approve-everything").await?;
    assert!(told.contains("asked-and-ran"), "{told}");

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_bypass_cannot_answer_a_rule_that_asks() -> anyhow::Result<()> {
    let told = run_exec_with_prompt_rule("--dangerously-bypass-approvals-and-sandbox").await?;
    assert!(!told.contains("asked-and-ran"), "{told}");

    Ok(())
}
