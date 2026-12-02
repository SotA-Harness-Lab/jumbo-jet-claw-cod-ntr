// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Whole turns in which the model works with Claude Code's tool set: what it is offered, and
//! what each tool does to the workspace and tells the model.

#![allow(clippy::unwrap_used)]

use std::fs;

use anyhow::Result;
use codex_protocol::models::PermissionProfile;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_function_call;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::test_codex;
use serde_json::Value;
use serde_json::json;

/// Whether the Claude tool set can be on in this run. The test scripts still set
/// `CCN_CLAUDE_COMPAT=0`, which turns it off whatever the configuration says; run these tests
/// without that variable.
fn claude_tools_can_be_on() -> bool {
    std::env::var("CCN_CLAUDE_COMPAT").as_deref() != Ok("0")
}

/// One model response that calls `tool` with `arguments`.
fn tool_call(step: usize, tool: &str, arguments: &Value) -> String {
    sse(vec![
        ev_response_created(&format!("resp-{step}")),
        ev_function_call(&format!("call-{step}"), tool, &arguments.to_string()),
        ev_completed(&format!("resp-{step}")),
    ])
}

/// The names of the function tools a request offers the model.
fn offered_tools(body: &Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| tool["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_model_works_with_claude_codes_tools_for_a_whole_turn() -> Result<()> {
    skip_if_no_network!(Ok(()));
    if !claude_tools_can_be_on() {
        return Ok(());
    }

    let server = start_mock_server().await;
    let mut builder = test_codex().with_model("gpt-5.5").with_config(|config| {
        config.mod_config.claude.tools = true;
    });
    let test = builder.build(&server).await?;
    let file = test.workspace_path("notes.txt");
    let file_path = file.to_string_lossy().to_string();
    let workspace = test.cwd_path().to_string_lossy().to_string();

    let calls = [
        (
            "Write",
            json!({ "file_path": file_path, "content": "first line\nsecond line\n" }),
        ),
        ("Read", json!({ "file_path": file_path })),
        (
            "Edit",
            json!({ "file_path": file_path, "old_string": "second", "new_string": "last" }),
        ),
        (
            "Bash",
            json!({ "command": "cat notes.txt", "description": "Show the file" }),
        ),
        (
            "Grep",
            json!({ "pattern": "last", "path": workspace, "output_mode": "content" }),
        ),
        ("Glob", json!({ "pattern": "*.txt", "path": workspace })),
        (
            "TodoWrite",
            json!({ "todos": [{
                "content": "Check the notes",
                "status": "in_progress",
                "activeForm": "Checking the notes",
            }] }),
        ),
    ];
    let mut responses: Vec<String> = calls
        .iter()
        .enumerate()
        .map(|(step, (tool, arguments))| tool_call(step, tool, arguments))
        .collect();
    responses.push(sse(vec![
        ev_assistant_message("msg-done", "done"),
        ev_completed("resp-done"),
    ]));
    let mock = mount_sse_sequence(&server, responses).await;

    // No sandbox and nothing asked: this test is about what the tools do, not about approvals.
    test.submit_turn_with_permission_profile("work on the notes", PermissionProfile::Disabled)
        .await?;

    let requests = mock.requests();
    assert_eq!(
        requests.len(),
        calls.len() + 1,
        "one request for each call, and the last"
    );

    // What the model is offered: Claude Code's tools, and not the Codex tools they stand for.
    let offered = offered_tools(&requests[0].body_json());
    for tool in ["Bash", "Read", "Write", "Edit", "Glob", "Grep", "TodoWrite"] {
        assert!(
            offered.iter().any(|name| name == tool),
            "{tool} is not offered: {offered:?}"
        );
    }
    for tool in ["exec_command", "apply_patch", "update_plan", "view_image"] {
        assert!(
            !offered.iter().any(|name| name == tool),
            "{tool} is offered: {offered:?}"
        );
    }

    // What each call told the model.
    let output = |step: usize| {
        mock.function_call_output_text(&format!("call-{step}"))
            .unwrap_or_else(|| panic!("no output for {}", calls[step].0))
    };
    let write = output(0);
    assert!(!write.contains("unsupported call"), "Write: {write}");
    let read = output(1);
    assert!(
        read.contains("first line") && read.contains("second line"),
        "Read: {read}"
    );
    let edit = output(2);
    assert!(!edit.contains("unsupported call"), "Edit: {edit}");
    let bash = output(3);
    assert!(
        bash.contains("first line") && bash.contains("last line"),
        "Bash: {bash}"
    );
    let grep = output(4);
    assert!(grep.contains("last line"), "Grep: {grep}");
    let glob = output(5);
    assert!(glob.contains("notes.txt"), "Glob: {glob}");
    let todo = output(6);
    assert!(!todo.contains("unsupported call"), "TodoWrite: {todo}");

    // What the calls did to the workspace.
    assert_eq!(fs::read_to_string(&file)?, "first line\nlast line\n");

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_codex_tool_the_claude_tools_stand_for_cannot_be_called() -> Result<()> {
    skip_if_no_network!(Ok(()));
    if !claude_tools_can_be_on() {
        return Ok(());
    }

    let server = start_mock_server().await;
    let mut builder = test_codex().with_model("gpt-5.5").with_config(|config| {
        config.mod_config.claude.tools = true;
    });
    let test = builder.build(&server).await?;

    let mock = mount_sse_sequence(
        &server,
        vec![
            tool_call(
                0,
                "exec_command",
                &json!({ "cmd": "echo ran-as-a-codex-tool" }),
            ),
            sse(vec![
                ev_assistant_message("msg-done", "done"),
                ev_completed("resp-done"),
            ]),
        ],
    )
    .await;

    test.submit_turn_with_permission_profile("run it", PermissionProfile::Disabled)
        .await?;

    let output = mock
        .function_call_output_text("call-0")
        .expect("an answer to the call");
    assert!(!output.contains("ran-as-a-codex-tool"), "{output}");

    Ok(())
}
