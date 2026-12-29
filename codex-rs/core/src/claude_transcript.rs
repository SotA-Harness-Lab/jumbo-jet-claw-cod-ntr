// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The transcript a hook's `transcript_path` names, in Claude Code's format.
//!
//! Claude Code writes a session as JSON lines, one entry for each message: `type` `user`,
//! `assistant` or `system`, a `uuid` and the `parentUuid` it follows, the session's
//! `sessionId`, `cwd` and `version`, and the message itself in the Messages API's shape
//! (`text`, `thinking`, `tool_use` and `tool_result` blocks). Hooks read it to find the last
//! prompt or the last reply. jjcn keeps its own rollout as it is and writes this file from
//! it, under `$CODEX_HOME/claude-transcripts/<thread id>.jsonl`, each time a hook is given
//! its path: only the lines added since are converted.
//!
//! The file records what happened, as the rollout does: folding changes what the model sees
//! and leaves the transcript alone. A compaction shows as Claude Code's `compact_boundary`
//! entry followed by the summary. Instructions and the context the harness adds are not
//! written, as Claude Code writes neither its `CLAUDE.md` files nor its system prompt there.

use std::collections::HashMap;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::Mutex;

use codex_protocol::items::TurnItem;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ReasoningItemReasoningSummary;
use codex_protocol::models::ResponseItem;
use codex_protocol::protocol::SessionSource;
use codex_rollout::RolloutItem;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

/// The directory under `$CODEX_HOME` that holds the transcripts.
const TRANSCRIPTS_DIR: &str = "claude-transcripts";

/// What Claude Code writes as `userType` for everyone outside Anthropic.
const USER_TYPE: &str = "external";

/// Where the transcript of `thread_id` is written.
pub(crate) fn transcript_path(codex_home: &Path, thread_id: &str) -> PathBuf {
    codex_home
        .join(TRANSCRIPTS_DIR)
        .join(format!("{thread_id}.jsonl"))
}

/// Brings the transcript of `thread_id` up to date with its rollout and returns its path.
pub(crate) async fn sync(
    codex_home: PathBuf,
    thread_id: String,
    rollout: PathBuf,
) -> std::io::Result<PathBuf> {
    tokio::task::spawn_blocking(move || {
        let output = transcript_path(&codex_home, &thread_id);
        let mut converters = CONVERTERS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let converter = converters
            .entry(output.clone())
            .or_insert_with(|| Converter::new(&thread_id, &rollout));
        if converter.rollout != rollout {
            *converter = Converter::new(&thread_id, &rollout);
        }
        converter.sync(&output)?;
        Ok(output)
    })
    .await
    .map_err(std::io::Error::other)?
}

/// Removes the transcript of `thread_id`, once the session that wrote it has ended.
pub(crate) async fn remove(codex_home: PathBuf, thread_id: String) {
    let _ = tokio::task::spawn_blocking(move || {
        let output = transcript_path(&codex_home, &thread_id);
        CONVERTERS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&output);
        match std::fs::remove_file(&output) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
            Err(err) => tracing::warn!("failed to remove \"{}\": {err}", output.display()),
        }
        // The directory goes with the last transcript in it.
        if let Some(dir) = output.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    })
    .await;
}

/// The converters of this process, one for each transcript. A subagent's hooks are given
/// its parent's transcript too, so one session may bring another's up to date.
static CONVERTERS: LazyLock<Mutex<HashMap<PathBuf, Converter>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Turns one rollout into a transcript, a line at a time.
struct Converter {
    rollout: PathBuf,
    /// Bytes of the rollout converted so far, which end with a whole line.
    read: u64,
    /// Bytes of the transcript written so far. A transcript of another length was changed
    /// by someone else, and is written again from the start.
    written: u64,
    /// The next rollout line's number, from which the entries' ids are made.
    line: u64,
    state: State,
}

impl Converter {
    fn new(thread_id: &str, rollout: &Path) -> Self {
        Self {
            rollout: rollout.to_path_buf(),
            read: 0,
            written: 0,
            line: 0,
            state: State::new(thread_id),
        }
    }

    fn sync(&mut self, output: &Path) -> std::io::Result<()> {
        let rollout_len = std::fs::metadata(&self.rollout)?.len();
        let output_len = std::fs::metadata(output).map(|meta| meta.len()).ok();
        if rollout_len < self.read || output_len != Some(self.written) {
            let thread_id = self.state.thread_id.clone();
            let rollout = self.rollout.clone();
            *self = Self::new(&thread_id, &rollout);
        }
        let fresh = self.read == 0;
        let mut input = File::open(&self.rollout)?;
        input.seek(SeekFrom::Start(self.read))?;
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes)?;
        // A line the writer has not finished yet waits for the next sync.
        let complete = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |end| end + 1);
        let mut out = Vec::new();
        for line in bytes[..complete].split(|byte| *byte == b'\n') {
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let line_number = self.line;
            self.line += 1;
            let Ok(parsed) = codex_rollout::parse_rollout_line_bytes(line) else {
                continue;
            };
            for entry in self
                .state
                .entries(line_number, &parsed.timestamp, &parsed.item)
            {
                serde_json::to_writer(&mut out, &entry)?;
                out.push(b'\n');
            }
        }
        if fresh {
            if let Some(dir) = output.parent() {
                std::fs::create_dir_all(dir)?;
            }
            File::create(output)?.write_all(&out)?;
        } else if !out.is_empty() {
            OpenOptions::new()
                .append(true)
                .open(output)?
                .write_all(&out)?;
        }
        self.read += u64::try_from(complete).unwrap_or(u64::MAX);
        self.written += u64::try_from(out.len()).unwrap_or(u64::MAX);
        Ok(())
    }
}

/// What the converter knows of the session from the lines it has read.
struct State {
    thread_id: String,
    session_id: String,
    agent_id: Option<String>,
    cwd: String,
    version: String,
    git_branch: Option<String>,
    model: String,
    /// The last entry of the chain, which the next one follows.
    parent: Option<Uuid>,
    /// The entry of each tool call, which its result follows.
    tool_calls: HashMap<String, Uuid>,
}

impl State {
    fn new(thread_id: &str) -> Self {
        Self {
            thread_id: thread_id.to_string(),
            session_id: thread_id.to_string(),
            agent_id: None,
            cwd: String::new(),
            version: String::new(),
            git_branch: None,
            model: String::new(),
            parent: None,
            tool_calls: HashMap::new(),
        }
    }

    /// The id of the `index`-th entry made from rollout line `line`: the same on every
    /// conversion, so that a transcript written again keeps its ids.
    fn uuid(&self, line: u64, index: usize) -> Uuid {
        Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("{}:{line}:{index}", self.thread_id).as_bytes(),
        )
    }

    fn entries(&mut self, line: u64, timestamp: &str, item: &RolloutItem) -> Vec<Value> {
        match item {
            RolloutItem::SessionMeta(meta) => {
                let meta_line = meta.as_ref();
                self.session_id = meta_line.meta.session_id.to_string();
                self.agent_id = matches!(meta_line.meta.source, SessionSource::SubAgent(_))
                    .then(|| meta_line.meta.id.to_string());
                self.cwd = meta_line.meta.cwd.display().to_string();
                self.version = meta_line.meta.cli_version.clone();
                self.git_branch = meta_line.git.as_ref().and_then(|git| git.branch.clone());
                Vec::new()
            }
            RolloutItem::TurnContext(context) => {
                self.cwd = context.cwd.as_path().display().to_string();
                self.model = context.model.clone();
                Vec::new()
            }
            // A fold's header stands in the model's history for what it folded, which the
            // transcript keeps as it was.
            RolloutItem::ResponseItem(envelope)
                if envelope
                    .metadata
                    .as_ref()
                    .is_some_and(|metadata| metadata.history_fold.is_some()) =>
            {
                Vec::new()
            }
            RolloutItem::ResponseItem(envelope) => self
                .response_item(line, timestamp, &envelope.item)
                .into_iter()
                .collect(),
            RolloutItem::Compacted(compacted) => {
                let boundary = self.uuid(line, 0);
                let summary = self.uuid(line, 1);
                let mut entries = Vec::new();
                let mut entry = self.entry("system", boundary, timestamp);
                entry.insert("parentUuid".to_string(), Value::Null);
                entry.insert(
                    "logicalParentUuid".to_string(),
                    self.parent
                        .map_or(Value::Null, |uuid| uuid.to_string().into()),
                );
                entry.insert("subtype".to_string(), "compact_boundary".into());
                entry.insert("content".to_string(), "Conversation compacted".into());
                entry.insert("isMeta".to_string(), false.into());
                entry.insert("level".to_string(), "info".into());
                entries.push(Value::Object(entry));
                self.parent = Some(boundary);
                if !compacted.message.trim().is_empty() {
                    let mut entry = self.entry("user", summary, timestamp);
                    entry.insert(
                        "message".to_string(),
                        json!({"role": "user", "content": compacted.message}),
                    );
                    entry.insert("isCompactSummary".to_string(), true.into());
                    entry.insert("isVisibleInTranscriptOnly".to_string(), true.into());
                    entries.push(Value::Object(entry));
                    self.parent = Some(summary);
                }
                entries
            }
            _ => Vec::new(),
        }
    }

    fn response_item(&mut self, line: u64, timestamp: &str, item: &ResponseItem) -> Option<Value> {
        let uuid = self.uuid(line, 0);
        match item {
            ResponseItem::Message { role, content, .. } => {
                match crate::event_mapping::parse_turn_item(item)? {
                    TurnItem::UserMessage(message) if role == "user" => Some(self.user(
                        uuid,
                        timestamp,
                        Value::String(message.message()),
                        /*meta*/ false,
                    )),
                    // What a hook gave the model to go on with, as Claude Code writes the
                    // feedback of a `Stop` hook.
                    TurnItem::HookPrompt(_) if role == "user" => {
                        let text = message_text(content);
                        Some(self.user(uuid, timestamp, Value::String(text), /*meta*/ true))
                    }
                    TurnItem::AgentMessage(_) if role == "assistant" => {
                        let text = message_text(content);
                        (!text.is_empty()).then(|| {
                            self.assistant(uuid, timestamp, json!([{"type": "text", "text": text}]))
                        })
                    }
                    _ => None,
                }
            }
            ResponseItem::Reasoning { summary, .. } => {
                let thinking = summary
                    .iter()
                    .map(|part| match part {
                        ReasoningItemReasoningSummary::SummaryText { text } => text.as_str(),
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                (!thinking.trim().is_empty()).then(|| {
                    self.assistant(
                        uuid,
                        timestamp,
                        json!([{"type": "thinking", "thinking": thinking, "signature": ""}]),
                    )
                })
            }
            ResponseItem::FunctionCall {
                name,
                namespace,
                arguments,
                call_id,
                ..
            } => {
                let input = serde_json::from_str::<Value>(arguments)
                    .unwrap_or_else(|_| json!({ "input": arguments }));
                Some(self.tool_use(uuid, timestamp, call_id, &tool_name(namespace, name), input))
            }
            ResponseItem::CustomToolCall {
                name,
                namespace,
                input,
                call_id,
                ..
            } => Some(self.tool_use(
                uuid,
                timestamp,
                call_id,
                &tool_name(namespace, name),
                json!({ "input": input }),
            )),
            ResponseItem::FunctionCallOutput {
                call_id: Some(call_id),
                output,
                ..
            }
            | ResponseItem::CustomToolCallOutput {
                call_id, output, ..
            } => Some(self.tool_result(uuid, timestamp, call_id, output)),
            _ => None,
        }
    }

    /// The fields every entry of the chain carries.
    fn entry(&self, kind: &str, uuid: Uuid, timestamp: &str) -> Map<String, Value> {
        let mut entry = Map::new();
        entry.insert(
            "parentUuid".to_string(),
            self.parent
                .map_or(Value::Null, |uuid| uuid.to_string().into()),
        );
        entry.insert("isSidechain".to_string(), self.agent_id.is_some().into());
        entry.insert("userType".to_string(), USER_TYPE.into());
        entry.insert("entrypoint".to_string(), "cli".into());
        entry.insert("cwd".to_string(), self.cwd.clone().into());
        entry.insert("sessionId".to_string(), self.session_id.clone().into());
        entry.insert("version".to_string(), self.version.clone().into());
        if let Some(branch) = &self.git_branch {
            entry.insert("gitBranch".to_string(), branch.clone().into());
        }
        if let Some(agent_id) = &self.agent_id {
            entry.insert("agentId".to_string(), agent_id.clone().into());
        }
        entry.insert("type".to_string(), kind.into());
        entry.insert("uuid".to_string(), uuid.to_string().into());
        entry.insert("timestamp".to_string(), timestamp.into());
        entry
    }

    fn user(&mut self, uuid: Uuid, timestamp: &str, content: Value, meta: bool) -> Value {
        let mut entry = self.entry("user", uuid, timestamp);
        entry.insert(
            "message".to_string(),
            json!({"role": "user", "content": content}),
        );
        if meta {
            entry.insert("isMeta".to_string(), true.into());
        }
        self.parent = Some(uuid);
        Value::Object(entry)
    }

    fn assistant(&mut self, uuid: Uuid, timestamp: &str, content: Value) -> Value {
        let mut entry = self.entry("assistant", uuid, timestamp);
        entry.insert(
            "message".to_string(),
            json!({
                "id": format!("msg_{}", uuid.simple()),
                "type": "message",
                "role": "assistant",
                "model": self.model,
                "content": content,
                "stop_reason": null,
                "stop_sequence": null,
            }),
        );
        self.parent = Some(uuid);
        Value::Object(entry)
    }

    fn tool_use(
        &mut self,
        uuid: Uuid,
        timestamp: &str,
        call_id: &str,
        name: &str,
        input: Value,
    ) -> Value {
        self.tool_calls.insert(call_id.to_string(), uuid);
        self.assistant(
            uuid,
            timestamp,
            json!([{"type": "tool_use", "id": call_id, "name": name, "input": input}]),
        )
    }

    fn tool_result(
        &mut self,
        uuid: Uuid,
        timestamp: &str,
        call_id: &str,
        output: &FunctionCallOutputPayload,
    ) -> Value {
        // The rollout does not keep whether a call failed, so no result carries `is_error`.
        let block = json!({
            "type": "tool_result",
            "tool_use_id": call_id,
            "content": output.body.to_text().unwrap_or_default(),
        });
        // As in Claude Code, a result follows the call it answers.
        let source = self.tool_calls.get(call_id).copied();
        if source.is_some() {
            self.parent = source;
        }
        let mut entry = self.entry("user", uuid, timestamp);
        entry.insert(
            "message".to_string(),
            json!({"role": "user", "content": [block]}),
        );
        if let Some(source) = source {
            entry.insert(
                "sourceToolAssistantUUID".to_string(),
                source.to_string().into(),
            );
        }
        self.parent = Some(uuid);
        Value::Object(entry)
    }
}

/// The text of a message, its parts joined with line breaks.
fn message_text(content: &[ContentItem]) -> String {
    content
        .iter()
        .filter_map(|item| match item {
            ContentItem::InputText { text } | ContentItem::OutputText { text, .. } => {
                Some(text.as_str())
            }
            ContentItem::InputImage { .. } | ContentItem::InputAudio { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A tool's name as Claude Code writes it: an MCP tool as `mcp__<server>__<tool>`.
fn tool_name(namespace: &Option<String>, name: &str) -> String {
    match namespace {
        Some(namespace) if !namespace.is_empty() => format!(
            "{}__{}",
            namespace.trim_end_matches('_'),
            name.trim_start_matches('_')
        ),
        _ => name.to_string(),
    }
}

#[cfg(test)]
#[path = "claude_transcript_tests.rs"]
mod tests;
