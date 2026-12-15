// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use codex_history::CodexHarnessMetadata;
use codex_history::CompactedItem;
use codex_history::HistoryFoldRecord;
use codex_history::ResponseItemEnvelope;
use codex_history::RolloutLine;
use codex_protocol::ThreadId;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputBody;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ReasoningItemReasoningSummary;
use codex_protocol::models::ResponseItem;
use codex_protocol::protocol::SessionMeta;
use codex_protocol::protocol::SessionMetaLine;
use codex_protocol::protocol::SessionSource;
use codex_protocol::protocol::SubAgentSource;
use codex_rollout::RolloutItem;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;
use tempfile::TempDir;

use super::remove;
use super::sync;
use super::transcript_path;

const TIMESTAMP: &str = "2026-12-15T10:00:00.000Z";

fn message(role: &str, text: &str) -> RolloutItem {
    let content = if role == "assistant" {
        ContentItem::OutputText {
            text: text.to_string(),
            annotations: None,
            logprobs: None,
        }
    } else {
        ContentItem::InputText {
            text: text.to_string(),
        }
    };
    response_item(ResponseItem::Message {
        encrypted_content: None,
        status: None,
        id: None,
        role: role.to_string(),
        content: vec![content],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    })
}

fn response_item(item: ResponseItem) -> RolloutItem {
    RolloutItem::ResponseItem(ResponseItemEnvelope {
        item,
        metadata: None,
    })
}

fn session_meta(thread_id: ThreadId, source: SessionSource) -> RolloutItem {
    RolloutItem::SessionMeta(Box::new(SessionMetaLine {
        meta: SessionMeta {
            id: thread_id,
            session_id: thread_id.into(),
            cwd: PathBuf::from("/work"),
            cli_version: "1.2.3".to_string(),
            source,
            ..SessionMeta::default()
        },
        git: None,
    }))
}

fn compacted(summary: &str) -> RolloutItem {
    RolloutItem::Compacted(Box::new(CompactedItem {
        message: summary.to_string(),
        replacement_history: None,
        retained_context: None,
        guardian_history: None,
        mcp_resource_origins: None,
        window_number: None,
        first_window_id: None,
        previous_window_id: None,
        window_id: None,
        compaction_response_id: None,
        latest_token_usage_record: None,
        resume_metadata: None,
    }))
}

fn fold_header(summary: &str) -> RolloutItem {
    let RolloutItem::ResponseItem(envelope) = message("assistant", summary) else {
        unreachable!("a message is a response item");
    };
    RolloutItem::ResponseItem(ResponseItemEnvelope {
        item: envelope.item,
        metadata: Some(CodexHarnessMetadata {
            history_fold: Some(Box::new(HistoryFoldRecord {
                namespace: "000000aa".to_string(),
                number: 1,
                first_sequence: 1,
                last_sequence: 4,
                replaces: Vec::new(),
                skills: Vec::new(),
                topic: "the listing".to_string(),
                source_tokens: 100,
                summary_tokens: 10,
                call_id: None,
            })),
            ..CodexHarnessMetadata::default()
        }),
    })
}

fn append(rollout: &Path, items: Vec<RolloutItem>) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(rollout)
        .expect("open rollout");
    for item in items {
        let line = RolloutLine {
            timestamp: TIMESTAMP.to_string(),
            ordinal: None,
            item,
        };
        serde_json::to_writer(&mut file, &line).expect("write line");
        file.write_all(b"\n").expect("write newline");
    }
}

fn read(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .expect("read transcript")
        .lines()
        .map(|line| serde_json::from_str(line).expect("transcript line"))
        .collect()
}

/// Each entry's type, its parent's index in the transcript, and what it says.
fn outline(entries: &[Value]) -> Vec<(String, Option<usize>, Value)> {
    entries
        .iter()
        .map(|entry| {
            let parent = entry["parentUuid"].as_str().map(|parent| {
                entries
                    .iter()
                    .position(|other| other["uuid"] == parent)
                    .expect("the parent is in the transcript")
            });
            let said = match entry["type"].as_str() {
                Some("system") => entry["subtype"].clone(),
                _ => entry["message"]["content"].clone(),
            };
            (
                entry["type"].as_str().unwrap_or_default().to_string(),
                parent,
                said,
            )
        })
        .collect()
}

#[tokio::test]
async fn the_rollout_becomes_a_transcript_in_claude_codes_format() {
    let tmp = TempDir::new().expect("temp dir");
    let thread_id = ThreadId::new();
    let rollout = tmp.path().join("rollout.jsonl");
    append(
        &rollout,
        vec![
            session_meta(thread_id, SessionSource::Cli),
            message(
                "developer",
                "<permissions instructions>stay inside</permissions instructions>",
            ),
            message("user", "fix the bug"),
            response_item(ResponseItem::Reasoning {
                id: None,
                summary: vec![ReasoningItemReasoningSummary::SummaryText {
                    text: "look at the tests first".to_string(),
                }],
                content: None,
                encrypted_content: None,
                internal_chat_message_metadata_passthrough: None,
            }),
            response_item(ResponseItem::FunctionCall {
                encrypted_content: None,
                status: None,
                id: None,
                name: "Bash".to_string(),
                namespace: None,
                arguments: r#"{"command":"ls"}"#.to_string(),
                encrypted_function_args: None,
                call_id: "call-1".to_string(),
                internal_chat_message_metadata_passthrough: None,
            }),
            response_item(ResponseItem::FunctionCallOutput {
                id: None,
                call_id: Some("call-1".to_string()),
                name: None,
                namespace: None,
                output: FunctionCallOutputPayload {
                    body: FunctionCallOutputBody::Text("a.txt".to_string()),
                    success: Some(false),
                },
                internal_chat_message_metadata_passthrough: None,
            }),
            message("assistant", "fixed"),
            fold_header("listed the files"),
            compacted("we fixed the bug"),
        ],
    );

    let path = sync(
        tmp.path().to_path_buf(),
        thread_id.to_string(),
        rollout.clone(),
    )
    .await
    .expect("sync");

    assert_eq!(path, transcript_path(tmp.path(), &thread_id.to_string()));
    let entries = read(&path);
    assert_eq!(
        outline(&entries),
        vec![
            ("user".to_string(), None, json!("fix the bug")),
            (
                "assistant".to_string(),
                Some(0),
                json!([{"type": "thinking", "thinking": "look at the tests first", "signature": ""}])
            ),
            (
                "assistant".to_string(),
                Some(1),
                json!([{"type": "tool_use", "id": "call-1", "name": "Bash", "input": {"command": "ls"}}])
            ),
            (
                "user".to_string(),
                Some(2),
                json!([{"type": "tool_result", "tool_use_id": "call-1", "content": "a.txt"}])
            ),
            (
                "assistant".to_string(),
                Some(3),
                json!([{"type": "text", "text": "fixed"}])
            ),
            ("system".to_string(), None, json!("compact_boundary")),
            ("user".to_string(), Some(5), json!("we fixed the bug")),
        ]
    );
    let first = &entries[0];
    assert_eq!(first["sessionId"], thread_id.to_string());
    assert_eq!(first["cwd"], "/work");
    assert_eq!(first["version"], "1.2.3");
    assert_eq!(first["isSidechain"], false);
    assert_eq!(first["userType"], "external");
    assert_eq!(first["timestamp"], TIMESTAMP);
    assert!(first.get("agentId").is_none());
    assert_eq!(entries[3]["sourceToolAssistantUUID"], entries[2]["uuid"]);
    assert_eq!(entries[5]["logicalParentUuid"], entries[4]["uuid"]);
    assert_eq!(entries[6]["isCompactSummary"], true);
    assert_eq!(entries[6]["isVisibleInTranscriptOnly"], true);

    // Only what the rollout gained since is converted, and it follows the chain.
    append(&rollout, vec![message("user", "thanks")]);
    sync(
        tmp.path().to_path_buf(),
        thread_id.to_string(),
        rollout.clone(),
    )
    .await
    .expect("sync again");
    let grown = read(&path);
    assert_eq!(grown[..entries.len()], entries[..]);
    assert_eq!(grown.len(), entries.len() + 1);
    assert_eq!(grown[7]["parentUuid"], entries[6]["uuid"]);

    // A transcript someone else changed is written again whole, with the same ids.
    fs::write(&path, "").expect("truncate");
    sync(tmp.path().to_path_buf(), thread_id.to_string(), rollout)
        .await
        .expect("sync after the change");
    assert_eq!(read(&path), grown);

    remove(tmp.path().to_path_buf(), thread_id.to_string()).await;
    assert!(!path.exists());
}

#[tokio::test]
async fn a_subagents_transcript_is_a_sidechain_with_its_agent_id() {
    let tmp = TempDir::new().expect("temp dir");
    let parent = ThreadId::new();
    let child = ThreadId::new();
    let rollout = tmp.path().join("child.jsonl");
    let mut meta = session_meta(
        child,
        SessionSource::SubAgent(SubAgentSource::ThreadSpawn {
            parent_thread_id: parent,
            depth: 1,
            agent_path: None,
            agent_nickname: None,
            agent_role: None,
        }),
    );
    if let RolloutItem::SessionMeta(line) = &mut meta {
        line.meta.session_id = parent.into();
    }
    append(&rollout, vec![meta, message("user", "count the files")]);

    let path = sync(tmp.path().to_path_buf(), child.to_string(), rollout)
        .await
        .expect("sync");

    let entries = read(&path);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["isSidechain"], true);
    assert_eq!(entries[0]["agentId"], child.to_string());
    assert_eq!(entries[0]["sessionId"], parent.to_string());
}
