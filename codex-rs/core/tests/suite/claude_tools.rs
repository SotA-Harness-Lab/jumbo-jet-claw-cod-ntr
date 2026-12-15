// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Whole turns in which the model works with Claude Code's tool set: what it is offered, and
//! what each tool does to the workspace and tells the model.

#![allow(clippy::unwrap_used)]

use std::fs;

use anyhow::Result;
use codex_protocol::config_types::TrustLevel;
use codex_protocol::models::PermissionProfile;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_function_call;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::TestCodexBuilder;
use core_test_support::test_codex::test_codex;
use serde_json::Value;
use serde_json::json;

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

    let server = start_mock_server().await;
    let mut builder = test_codex().with_model("gpt-5.5");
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

    let server = start_mock_server().await;
    let mut builder = test_codex().with_model("gpt-5.5");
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

/// A builder whose workspace holds the project's skill `name`, with `frontmatter` (its
/// `hooks` among it) after its name and description, in a project trusted as `trust`.
fn with_project_skill(
    name: &'static str,
    frontmatter: String,
    trust: TrustLevel,
) -> TestCodexBuilder {
    test_codex()
        .with_model("gpt-5.5")
        .with_config(move |config| {
            config.active_project.trust_level = Some(trust);
        })
        .with_workspace_setup(move |cwd, _fs| async move {
            let dir = cwd.as_path().join(".claude/skills").join(name);
            fs::create_dir_all(&dir)?;
            fs::write(
                dir.join("SKILL.md"),
                format!(
                    "---\nname: {name}\ndescription: Work on the shell.\n{frontmatter}---\n\nWork on the shell.\n"
                ),
            )?;
            Ok(())
        })
}

/// `hooks` frontmatter with one `PreToolUse` handler on `Bash`, `extra` being more of the
/// handler's keys.
fn bash_hook_frontmatter(command: &str, extra: &str) -> String {
    format!(
        "hooks:\n  PreToolUse:\n    - matcher: Bash\n      hooks:\n        - type: command\n          command: {}\n{extra}",
        serde_json::to_string(command).unwrap()
    )
}

fn done(step: usize) -> String {
    sse(vec![
        ev_assistant_message(&format!("msg-{step}"), "done"),
        ev_completed(&format!("resp-{step}")),
    ])
}

/// A skill's `hooks` hold from the call that invoked it on: its `PreToolUse` hook refuses
/// the `Bash` call that comes after it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skills_hooks_hold_once_it_is_invoked() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mut builder = with_project_skill(
        "guard",
        bash_hook_frontmatter(
            "echo 'the shell is closed while guard runs' >&2; exit 2",
            "",
        ),
        TrustLevel::Trusted,
    );
    let test = builder.build(&server).await?;
    let marker = test.workspace_path("ran.txt");
    let mock = mount_sse_sequence(
        &server,
        vec![
            tool_call(0, "Skill", &json!({ "skill": "guard" })),
            tool_call(
                1,
                "Bash",
                &json!({ "command": "printf ran > ran.txt", "description": "Mark" }),
            ),
            done(2),
        ],
    )
    .await;

    test.submit_turn_with_permission_profile("use the guard skill", PermissionProfile::Disabled)
        .await?;

    let bash = mock
        .function_call_output_text("call-1")
        .expect("an answer to the Bash call");
    assert!(
        bash.contains("the shell is closed while guard runs"),
        "Bash: {bash}"
    );
    assert!(!marker.exists(), "the refused command ran");
    Ok(())
}

/// A skill's handler with `once: true` runs for the first call it matches only.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skills_once_hook_runs_for_the_first_call_only() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mut builder = with_project_skill(
        "count",
        bash_hook_frontmatter("printf x >> once.log", "          once: true\n"),
        TrustLevel::Trusted,
    );
    let test = builder.build(&server).await?;
    let mock = mount_sse_sequence(
        &server,
        vec![
            tool_call(0, "Skill", &json!({ "skill": "count" })),
            tool_call(
                1,
                "Bash",
                &json!({ "command": "true", "description": "One" }),
            ),
            tool_call(
                2,
                "Bash",
                &json!({ "command": "true", "description": "Two" }),
            ),
            done(3),
        ],
    )
    .await;

    test.submit_turn_with_permission_profile("use the count skill", PermissionProfile::Disabled)
        .await?;

    assert_eq!(
        mock.requests().len(),
        4,
        "one request for each call, and the last"
    );
    assert_eq!(fs::read_to_string(test.workspace_path("once.log"))?, "x");
    Ok(())
}

/// A project's skill registers no hooks while the project is not trusted, as a project's
/// settings files' hooks wait for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_project_skills_hooks_wait_for_the_project_to_be_trusted() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mut builder = with_project_skill(
        "guard",
        bash_hook_frontmatter("exit 2", ""),
        TrustLevel::Untrusted,
    );
    let test = builder.build(&server).await?;
    let marker = test.workspace_path("ran.txt");
    mount_sse_sequence(
        &server,
        vec![
            tool_call(0, "Skill", &json!({ "skill": "guard" })),
            tool_call(
                1,
                "Bash",
                &json!({ "command": "printf ran > ran.txt", "description": "Mark" }),
            ),
            done(2),
        ],
    )
    .await;

    test.submit_turn_with_permission_profile("use the guard skill", PermissionProfile::Disabled)
        .await?;

    assert_eq!(fs::read_to_string(&marker)?, "ran");
    Ok(())
}

/// A test whose workspace has the skill `demo`, with `body` after its frontmatter, whose
/// model invokes it with the `Skill` tool and then ends the turn. What the call told the
/// model.
async fn invoke_skill_with_body(body: &'static str) -> Result<String> {
    let server = start_mock_server().await;
    let mut builder =
        test_codex()
            .with_model("gpt-5.5")
            .with_workspace_setup(move |cwd, _fs| async move {
                let dir = cwd.join(".agents").join("skills").join("demo");
                fs::create_dir_all(dir.as_path())?;
                fs::write(
                    dir.join("SKILL.md").as_path(),
                    format!("---\nname: demo\ndescription: demo skill\n---\n\n{body}\n"),
                )?;
                Ok(())
            });
    let test = builder.build(&server).await?;
    let mock = mount_sse_sequence(
        &server,
        vec![
            tool_call(0, "Skill", &json!({ "skill": "demo" })),
            sse(vec![
                ev_assistant_message("msg-done", "done"),
                ev_completed("resp-done"),
            ]),
        ],
    )
    .await;

    test.submit_turn_with_permission_profile("use the skill", PermissionProfile::Disabled)
        .await?;

    Ok(mock
        .function_call_output_text("call-0")
        .expect("an answer to the call"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skills_shell_commands_run_as_it_is_invoked() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let output = invoke_skill_with_body(
        "Branch: !`echo inline-output`\n\n```!\necho block-output\n```\n\nNot run: `!`echo x``",
    )
    .await?;

    assert!(output.contains("Branch: inline-output"), "{output}");
    assert!(output.contains("block-output"), "{output}");
    assert!(!output.contains("```!"), "{output}");
    assert!(output.contains("`!`echo x``"), "{output}");

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skills_failed_shell_command_stops_the_invocation() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let output = invoke_skill_with_body("Before !`false` after").await?;

    assert!(
        output.contains("Shell command failed for pattern \"!`false`\""),
        "{output}"
    );
    assert!(!output.contains("Before"), "{output}");

    Ok(())
}
