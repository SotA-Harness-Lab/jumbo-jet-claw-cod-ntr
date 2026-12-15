// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! What Claude Code's hooks get from a session: the conversation a `prompt` hook of `Stop`
//! judges with, the transcript `transcript_path` names, and the instruction files
//! `InstructionsLoaded` is told of.

use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use codex_features::Feature;
use core_test_support::responses::ResponseMock;
use core_test_support::responses::conversation_turn_request;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_once_match;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::TestCodex;
use core_test_support::test_codex::test_codex;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

const PROMPT: &str = "feed the walrus";
const REPLY: &str = "the walrus is fed";
const HOOK_PROMPT: &str = "Was the walrus fed?";

fn asks_the_hook(request: &wiremock::Request) -> bool {
    String::from_utf8_lossy(&request.body).contains(HOOK_PROMPT)
}

fn is_the_turn(request: &wiremock::Request) -> bool {
    !asks_the_hook(request) && conversation_turn_request(request)
}

async fn mount_turn(server: &wiremock::MockServer) -> ResponseMock {
    mount_sse_once_match(
        server,
        is_the_turn,
        sse(vec![
            ev_response_created("resp-turn"),
            ev_assistant_message("msg-turn", REPLY),
            ev_completed("resp-turn"),
        ]),
    )
    .await
}

/// A session whose project settings hold `hooks`, run without asking to trust them.
async fn session(server: &wiremock::MockServer, hooks: Value) -> Result<TestCodex> {
    session_with_files(server, hooks, Vec::new()).await
}

/// `session` with `files` (a path relative to the working directory, and its text) written
/// into the working directory.
async fn session_with_files(
    server: &wiremock::MockServer,
    hooks: Value,
    files: Vec<(&'static str, &'static str)>,
) -> Result<TestCodex> {
    let mut builder = test_codex()
        .with_workspace_setup(move |cwd, _fs| async move {
            let dir = cwd.as_path().join(".claude");
            fs::create_dir_all(&dir)?;
            fs::write(
                dir.join("settings.json"),
                json!({ "hooks": hooks }).to_string(),
            )?;
            for (path, text) in files {
                fs::write(cwd.as_path().join(path), text)?;
            }
            Ok(())
        })
        .with_config(|config| {
            config
                .features
                .enable(Feature::CodexHooks)
                .expect("enable hooks");
            config.bypass_hook_trust = true;
        });
    builder.build(server).await
}

/// Each message of a request's input: its role and its text.
fn messages(body: &Value) -> Vec<(String, String)> {
    body["input"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "message")
        .map(|item| {
            let text = item["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            (item["role"].as_str().unwrap_or_default().to_string(), text)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_prompt_hook_judges_with_the_conversation() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let _turn = mount_turn(&server).await;
    let judge = mount_sse_once_match(
        &server,
        asks_the_hook,
        sse(vec![
            ev_response_created("resp-judge"),
            ev_assistant_message("msg-judge", r#"{"ok": true, "reason": null}"#),
            ev_completed("resp-judge"),
        ]),
    )
    .await;
    let test = session(
        &server,
        json!({"Stop": [{"hooks": [
            {"type": "prompt", "prompt": format!("{HOOK_PROMPT} $ARGUMENTS")}
        ]}]}),
    )
    .await?;

    test.submit_turn(PROMPT).await?;

    let messages = messages(&judge.single_request().body_json());
    let roles = messages
        .iter()
        .map(|(role, _)| role.as_str())
        .collect::<Vec<_>>();
    // The judge's own instructions come first, then the conversation, then the hook.
    assert_eq!(
        roles,
        ["developer", "user", "assistant", "user"],
        "{messages:?}"
    );
    assert_eq!(messages[1].1, PROMPT);
    assert_eq!(messages[2].1, REPLY);
    assert!(messages[3].1.starts_with(HOOK_PROMPT), "{messages:?}");
    assert!(
        messages[3].1.contains(r#""hook_event_name":"Stop""#),
        "{messages:?}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hooks_get_a_transcript_in_claude_codes_format() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let _turn = mount_turn(&server).await;
    let copy = tempfile::TempDir::new()?;
    let copy_path = copy.path().join("transcript.jsonl");
    let script = copy.path().join("copy_transcript.py");
    fs::write(
        &script,
        format!(
            r#"import json
import shutil
import sys

payload = json.load(sys.stdin)
shutil.copyfile(payload["transcript_path"], r"{}")
"#,
            copy_path.display()
        ),
    )?;
    let test = session(
        &server,
        json!({"Stop": [{"hooks": [
            {"type": "command", "command": format!("python3 {}", script.display())}
        ]}]}),
    )
    .await?;

    test.submit_turn(PROMPT).await?;

    let entries = fs::read_to_string(&copy_path)?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let session_id = test.session_configured.session_id.to_string();
    assert!(entries.iter().all(|entry| entry["sessionId"] == session_id));
    // A hook finds the prompt as a user entry that is neither meta nor a tool result, and the
    // reply as the text block of an assistant entry.
    let prompts = entries
        .iter()
        .filter(|entry| {
            entry["type"] == "user"
                && entry.get("isMeta").is_none()
                && entry["message"]["content"].is_string()
        })
        .map(|entry| entry["message"]["content"].clone())
        .collect::<Vec<_>>();
    assert_eq!(prompts, [json!(PROMPT)]);
    let replies = entries
        .iter()
        .filter(|entry| entry["type"] == "assistant")
        .flat_map(|entry| {
            entry["message"]["content"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter(|block| block["type"] == "text")
        .map(|block| block["text"].clone())
        .collect::<Vec<_>>();
    assert_eq!(replies, [json!(REPLY)]);

    let transcripts = test.codex_home_path().join("claude-transcripts");
    assert!(transcripts.is_dir());
    test.codex.shutdown_and_wait().await?;
    assert!(!transcripts.exists(), "the transcript outlived its session");
    Ok(())
}

/// The input a hook that runs in the background wrote to `path`, once it is there.
async fn input_written_to(path: &Path) -> Result<Value> {
    for _ in 0..100 {
        if let Ok(text) = fs::read_to_string(path) {
            return Ok(serde_json::from_str(&text)?);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    anyhow::bail!("no hook wrote {}", path.display())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn instructions_loaded_hooks_hear_of_the_files_loaded_at_the_start() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let _turn = mount_turn(&server).await;
    let out = tempfile::TempDir::new()?;
    let script = out.path().join("record.py");
    fs::write(
        &script,
        format!(
            r#"import json
import os
import sys

payload = json.load(sys.stdin)
path = os.path.join(r"{}", os.path.basename(payload["file_path"]) + ".json")
with open(path + ".tmp", "w") as out:
    json.dump(payload, out)
os.replace(path + ".tmp", path)
"#,
            out.path().display()
        ),
    )?;
    let test = session_with_files(
        &server,
        json!({"InstructionsLoaded": [{"hooks": [
            {"type": "command", "command": format!("python3 {}", script.display())}
        ]}]}),
        vec![
            ("CLAUDE.md", "Feed the walrus. @walrus.md"),
            ("walrus.md", "The walrus eats fish."),
        ],
    )
    .await?;

    test.submit_turn(PROMPT).await?;

    let session_id = test.session_configured.session_id.to_string();
    let project = input_written_to(&out.path().join("CLAUDE.md.json")).await?;
    assert_eq!(project["hook_event_name"], "InstructionsLoaded");
    assert_eq!(project["session_id"], session_id.as_str());
    assert_eq!(project["memory_type"], "Project");
    assert_eq!(project["load_reason"], "session_start");
    assert!(project.get("parent_file_path").is_none(), "{project}");
    let import = input_written_to(&out.path().join("walrus.md.json")).await?;
    assert_eq!(import["memory_type"], "Project");
    assert_eq!(import["load_reason"], "include");
    assert_eq!(import["parent_file_path"], project["file_path"], "{import}");
    Ok(())
}
