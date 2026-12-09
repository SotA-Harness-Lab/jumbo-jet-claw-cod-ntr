// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! App-server notifications to ACP `session/update` values.
//!
//! A tool call reaches this module on two streams that share one id. The raw response item
//! (sent because the thread was started with raw events) carries the tool's name and JSON
//! input as the model wrote them; the typed thread item carries status, diffs, exit codes and
//! output. [`Mapper`] joins them: the first sight of an id announces a `tool_call`, everything
//! after it is a `tool_call_update`. A thread without raw events (a resumed one) is shown from
//! its typed items alone.
//!
//! Nothing here performs I/O: every function takes protocol values and returns ACP values.

use crate::diff::changes_content;
use crate::tools::is_hidden_tool;
use crate::tools::is_namespaced_tool;
use crate::tools::mcp_tool_name;
use crate::tools::present_tool;
use agent_client_protocol_schema::v1 as acp;
use codex_app_server_protocol::CollabAgentToolCallStatus;
use codex_app_server_protocol::CommandExecutionStatus;
use codex_app_server_protocol::DynamicToolCallStatus;
use codex_app_server_protocol::McpToolCallStatus;
use codex_app_server_protocol::PatchApplyStatus;
use codex_app_server_protocol::ServerNotification;
use codex_app_server_protocol::SubAgentActivityKind;
use codex_app_server_protocol::ThreadItem;
use codex_app_server_protocol::ThreadItemPayload;
use codex_app_server_protocol::TurnPlanStep;
use codex_app_server_protocol::TurnPlanStepStatus;
use codex_app_server_protocol::UserInput;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseItem;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::HashSet;

/// Client `_meta` key that says shell output may be streamed into a display-only terminal.
pub(crate) const TERMINAL_OUTPUT_META: &str = "terminal_output";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Started,
    Completed,
}

/// A tool call whose announcement waits for its typed item.
#[derive(Debug)]
struct DeferredCall {
    name: String,
    input: Value,
}

#[derive(Debug, Default)]
struct CallState {
    /// A `tool_call` went to the client.
    announced: bool,
    /// The announcement came from the raw call, so title, kind and input are the model's.
    from_raw: bool,
    /// A final status went to the client.
    done: bool,
    /// The final status came from the output the model received, not from a typed item. A
    /// typed item that arrives afterwards still adds what only it knows (diffs, exit codes).
    closed_by_output: bool,
    /// Never shown as a tool call.
    hidden: bool,
    /// Output is streamed into a display-only terminal.
    terminal: bool,
    deferred: Option<DeferredCall>,
}

/// What a typed item says about its tool call.
struct ToolView {
    id: String,
    name: Option<String>,
    kind: acp::ToolKind,
    title: String,
    status: acp::ToolCallStatus,
    content: Option<Vec<acp::ToolCallContent>>,
    locations: Option<Vec<acp::ToolCallLocation>>,
    raw_input: Option<Value>,
    raw_output: Option<Value>,
    meta: Option<acp::Meta>,
    /// The typed item names the call better than the raw call did, so it replaces title,
    /// kind, name and input even on a call the raw stream announced.
    replaces_raw: bool,
}

impl ToolView {
    fn new(id: &str, kind: acp::ToolKind, title: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            name: None,
            kind,
            title: title.into(),
            status: acp::ToolCallStatus::InProgress,
            content: None,
            locations: None,
            raw_input: None,
            raw_output: None,
            meta: None,
            replaces_raw: false,
        }
    }
}

fn is_final(status: acp::ToolCallStatus) -> bool {
    matches!(
        status,
        acp::ToolCallStatus::Completed | acp::ToolCallStatus::Failed
    )
}

fn chunk(text: &str, message_id: &str) -> acp::ContentChunk {
    acp::ContentChunk::new(acp::ContentBlock::from(text))
        .message_id(acp::MessageId::new(message_id))
}

fn text_content(text: impl Into<String>) -> acp::ToolCallContent {
    acp::ToolCallContent::Content(acp::Content::new(text.into()))
}

fn meta_entry(key: &str, value: Value) -> acp::Meta {
    let mut meta = acp::Meta::new();
    meta.insert(key.to_string(), value);
    meta
}

/// Parses the JSON a function call's `arguments` string holds; text that is not JSON stays text.
fn parse_arguments(arguments: &str) -> Value {
    serde_json::from_str(arguments).unwrap_or_else(|_| Value::String(arguments.to_string()))
}

fn output_text(output: &FunctionCallOutputPayload) -> String {
    output.body.to_text().unwrap_or_default()
}

/// ACP plan entries for a to-do list. The protocol has no priority of ours to carry, so every
/// entry is `medium`.
pub(crate) fn plan(steps: &[TurnPlanStep]) -> acp::Plan {
    acp::Plan::new(
        steps
            .iter()
            .map(|step| {
                acp::PlanEntry::new(
                    step.step.clone(),
                    acp::PlanEntryPriority::Medium,
                    match step.status {
                        TurnPlanStepStatus::Pending => acp::PlanEntryStatus::Pending,
                        TurnPlanStepStatus::InProgress => acp::PlanEntryStatus::InProgress,
                        TurnPlanStepStatus::Completed => acp::PlanEntryStatus::Completed,
                    },
                )
            })
            .collect(),
    )
}

/// Joins raw and typed tool-call events of one session and remembers what the client was told.
pub(crate) struct Mapper {
    terminal_output: bool,
    calls: HashMap<String, CallState>,
    /// Message, reasoning and plan items whose text already went out as deltas.
    streamed: HashSet<String>,
}

impl Mapper {
    /// `terminal_output`: the client shows shell output in a display-only terminal fed through
    /// `_meta` (it declared [`TERMINAL_OUTPUT_META`] in its capabilities).
    pub(crate) fn new(terminal_output: bool) -> Self {
        Self {
            terminal_output,
            calls: HashMap::new(),
            streamed: HashSet::new(),
        }
    }

    /// Whether the client has been told about this tool call.
    pub(crate) fn is_announced(&self, call_id: &str) -> bool {
        self.calls.get(call_id).is_some_and(|call| call.announced)
    }

    /// Updates for one live notification, in the order they must be sent.
    pub(crate) fn notification(
        &mut self,
        notification: &ServerNotification,
    ) -> Vec<acp::SessionUpdate> {
        match notification {
            ServerNotification::AgentMessageDelta(delta) => {
                self.message_delta(&delta.item_id, &delta.delta)
            }
            ServerNotification::PlanDelta(delta) => {
                self.message_delta(&delta.item_id, &delta.delta)
            }
            ServerNotification::ReasoningSummaryTextDelta(delta) => {
                self.thought_delta(&delta.item_id, &delta.delta)
            }
            ServerNotification::ReasoningTextDelta(delta) => {
                self.thought_delta(&delta.item_id, &delta.delta)
            }
            ServerNotification::ReasoningSummaryPartAdded(part) if part.summary_index > 0 => {
                // A new summary part starts a new paragraph of the same thought.
                self.thought_delta(&part.item_id, "\n\n")
            }
            ServerNotification::RawResponseItemCompleted(raw) => self.raw_item(&raw.item),
            ServerNotification::ItemStarted(started) => self.item(&started.item, Phase::Started),
            ServerNotification::ItemCompleted(completed) => {
                self.item(&completed.item, Phase::Completed)
            }
            ServerNotification::CommandExecutionOutputDelta(delta) => {
                self.command_output(&delta.item_id, &delta.delta)
            }
            ServerNotification::FileChangePatchUpdated(patch) => {
                let (content, locations) = changes_content(&patch.changes);
                self.update_if_open(
                    &patch.item_id,
                    acp::ToolCallUpdateFields::new()
                        .content(content)
                        .locations(locations),
                )
            }
            ServerNotification::TurnPlanUpdated(update) => {
                vec![acp::SessionUpdate::Plan(plan(&update.plan))]
            }
            ServerNotification::ThreadTokenUsageUpdated(usage) => {
                let used = u64::try_from(usage.token_usage.last.total_tokens).ok();
                let size = usage
                    .token_usage
                    .model_context_window
                    .and_then(|window| u64::try_from(window).ok())
                    .filter(|window| *window > 0);
                match (used, size) {
                    (Some(used), Some(size)) => vec![acp::SessionUpdate::UsageUpdate(
                        acp::UsageUpdate::new(used, size),
                    )],
                    _ => Vec::new(),
                }
            }
            ServerNotification::ThreadNameUpdated(name) => {
                vec![acp::SessionUpdate::SessionInfoUpdate(
                    acp::SessionInfoUpdate::new().title(name.thread_name.clone()),
                )]
            }
            _ => Vec::new(),
        }
    }

    /// Updates that show one stored item of a thread's history, as `session/load` replays it.
    pub(crate) fn replay_item(&mut self, item: &ThreadItem) -> Vec<acp::SessionUpdate> {
        if let ThreadItemPayload::UserMessage { id, content, .. } = &item.payload {
            return content
                .iter()
                .filter_map(|input| match input {
                    UserInput::Text { text, .. } if !text.is_empty() => {
                        Some(acp::SessionUpdate::UserMessageChunk(chunk(text, id)))
                    }
                    _ => None,
                })
                .collect();
        }
        self.item(item, Phase::Completed)
    }

    /// Closes the tool calls a turn left open, so no call stays `in_progress` after its turn.
    /// `completed` is whether the turn ended normally.
    pub(crate) fn finish_turn(&mut self, completed: bool) -> Vec<acp::SessionUpdate> {
        let status = if completed {
            acp::ToolCallStatus::Completed
        } else {
            acp::ToolCallStatus::Failed
        };
        let mut open: Vec<&String> = self
            .calls
            .iter()
            .filter(|(_, call)| call.announced && !call.done)
            .map(|(id, _)| id)
            .collect();
        open.sort();
        let updates = open
            .into_iter()
            .map(|id| {
                acp::SessionUpdate::ToolCallUpdate(acp::ToolCallUpdate::new(
                    acp::ToolCallId::new(id.as_str()),
                    acp::ToolCallUpdateFields::new().status(status),
                ))
            })
            .collect();
        self.calls.clear();
        self.streamed.clear();
        updates
    }

    fn message_delta(&mut self, item_id: &str, delta: &str) -> Vec<acp::SessionUpdate> {
        if delta.is_empty() {
            return Vec::new();
        }
        self.streamed.insert(item_id.to_string());
        vec![acp::SessionUpdate::AgentMessageChunk(chunk(delta, item_id))]
    }

    fn thought_delta(&mut self, item_id: &str, delta: &str) -> Vec<acp::SessionUpdate> {
        if delta.is_empty() {
            return Vec::new();
        }
        self.streamed.insert(item_id.to_string());
        vec![acp::SessionUpdate::AgentThoughtChunk(chunk(delta, item_id))]
    }

    /// The whole text of a message item, unless its deltas already carried it.
    fn whole_message(&mut self, id: &str, text: &str, phase: Phase) -> Vec<acp::SessionUpdate> {
        if phase != Phase::Completed || self.streamed.remove(id) || text.is_empty() {
            return Vec::new();
        }
        vec![acp::SessionUpdate::AgentMessageChunk(chunk(text, id))]
    }

    fn raw_item(&mut self, item: &ResponseItem) -> Vec<acp::SessionUpdate> {
        match item {
            ResponseItem::FunctionCall {
                name,
                namespace,
                arguments,
                call_id,
                ..
            } => self.raw_call(
                call_id,
                name,
                namespace.as_deref(),
                parse_arguments(arguments),
            ),
            ResponseItem::CustomToolCall {
                call_id,
                name,
                namespace,
                input,
                ..
            } => self.raw_call(
                call_id,
                name,
                namespace.as_deref(),
                Value::String(input.clone()),
            ),
            ResponseItem::FunctionCallOutput {
                call_id: Some(call_id),
                output,
                ..
            }
            | ResponseItem::CustomToolCallOutput {
                call_id, output, ..
            } => self.raw_output(call_id, output),
            _ => Vec::new(),
        }
    }

    fn raw_call(
        &mut self,
        call_id: &str,
        name: &str,
        namespace: Option<&str>,
        input: Value,
    ) -> Vec<acp::SessionUpdate> {
        let call = self.calls.entry(call_id.to_string()).or_default();
        if call.announced || call.hidden {
            return Vec::new();
        }
        if is_hidden_tool(name) {
            call.hidden = true;
            return Vec::new();
        }
        if is_namespaced_tool(name, namespace) {
            // The model-visible name of an MCP tool may be sanitized or hashed. Its typed item
            // names the server and the tool, so the announcement waits for that.
            call.deferred = Some(DeferredCall {
                name: name.to_string(),
                input,
            });
            return Vec::new();
        }
        call.announced = true;
        call.from_raw = true;
        let presentation = present_tool(name, &input);
        vec![acp::SessionUpdate::ToolCall(
            acp::ToolCall::new(acp::ToolCallId::new(call_id), presentation.title)
                .name(name)
                .kind(presentation.kind)
                .status(acp::ToolCallStatus::Pending)
                .locations(presentation.locations)
                .raw_input(input),
        )]
    }

    /// The output of a tool call as the model receives it. For a tool that produces no typed
    /// item (reading a text file, an inline skill, a language-server query) this is the only
    /// sign that it ran.
    fn raw_output(
        &mut self,
        call_id: &str,
        output: &FunctionCallOutputPayload,
    ) -> Vec<acp::SessionUpdate> {
        let text = output_text(output);
        let status = if output.success == Some(false) {
            acp::ToolCallStatus::Failed
        } else {
            acp::ToolCallStatus::Completed
        };
        self.finish_with_output(call_id, /*name*/ None, &text, status)
    }

    fn finish_with_output(
        &mut self,
        call_id: &str,
        name: Option<&str>,
        text: &str,
        status: acp::ToolCallStatus,
    ) -> Vec<acp::SessionUpdate> {
        let known = self.calls.contains_key(call_id);
        let call = self.calls.entry(call_id.to_string()).or_default();
        if call.hidden || call.done {
            return Vec::new();
        }
        let content = (!text.is_empty()).then(|| vec![text_content(text)]);
        let raw_output = (!text.is_empty()).then(|| Value::String(text.to_string()));
        if call.announced {
            call.done = true;
            call.closed_by_output = true;
            return vec![acp::SessionUpdate::ToolCallUpdate(
                acp::ToolCallUpdate::new(
                    acp::ToolCallId::new(call_id),
                    acp::ToolCallUpdateFields::new()
                        .status(status)
                        .content(content)
                        .raw_output(raw_output),
                ),
            )];
        }
        // Not announced yet: a deferred call whose typed item never came, or a call of a
        // thread without raw events, known by its output item alone.
        let deferred = call.deferred.take();
        let name = deferred
            .as_ref()
            .map(|deferred| deferred.name.as_str())
            .or(name);
        let Some(name) = name else {
            if !known {
                self.calls.remove(call_id);
            }
            return Vec::new();
        };
        if is_hidden_tool(name) {
            call.hidden = true;
            return Vec::new();
        }
        call.announced = true;
        call.done = true;
        call.closed_by_output = true;
        let input = deferred.as_ref().map(|deferred| deferred.input.clone());
        let presentation = present_tool(name, input.as_ref().unwrap_or(&Value::Null));
        vec![acp::SessionUpdate::ToolCall(
            acp::ToolCall::new(acp::ToolCallId::new(call_id), presentation.title)
                .name(name)
                .kind(presentation.kind)
                .status(status)
                .content(content.unwrap_or_default())
                .locations(presentation.locations)
                .raw_input(input)
                .raw_output(raw_output),
        )]
    }

    fn command_output(&mut self, item_id: &str, delta: &str) -> Vec<acp::SessionUpdate> {
        let streams = self
            .calls
            .get(item_id)
            .is_some_and(|call| call.terminal && !call.done);
        if !streams || delta.is_empty() {
            // Without a terminal the whole output goes out once, when the command ends.
            return Vec::new();
        }
        vec![acp::SessionUpdate::ToolCallUpdate(
            acp::ToolCallUpdate::new(
                acp::ToolCallId::new(item_id),
                acp::ToolCallUpdateFields::new(),
            )
            .meta(meta_entry(
                TERMINAL_OUTPUT_META,
                json!({ "terminal_id": item_id, "data": delta }),
            )),
        )]
    }

    fn update_if_open(
        &mut self,
        call_id: &str,
        fields: acp::ToolCallUpdateFields,
    ) -> Vec<acp::SessionUpdate> {
        let open = self
            .calls
            .get(call_id)
            .is_some_and(|call| call.announced && !call.done);
        if !open {
            return Vec::new();
        }
        vec![acp::SessionUpdate::ToolCallUpdate(
            acp::ToolCallUpdate::new(acp::ToolCallId::new(call_id), fields),
        )]
    }

    fn item(&mut self, item: &ThreadItem, phase: Phase) -> Vec<acp::SessionUpdate> {
        match &item.payload {
            ThreadItemPayload::AgentMessage { id, text, .. }
            | ThreadItemPayload::Plan { id, text, .. } => self.whole_message(id, text, phase),
            ThreadItemPayload::ExitedReviewMode { id, review, .. } => {
                self.whole_message(id, review, phase)
            }
            ThreadItemPayload::Reasoning {
                id,
                summary,
                content,
                ..
            } => {
                if phase != Phase::Completed || self.streamed.remove(id) {
                    return Vec::new();
                }
                let text = if summary.is_empty() {
                    content.join("\n\n")
                } else {
                    summary.join("\n\n")
                };
                if text.is_empty() {
                    return Vec::new();
                }
                vec![acp::SessionUpdate::AgentThoughtChunk(chunk(&text, id))]
            }
            ThreadItemPayload::FunctionCallOutput {
                id, name, output, ..
            } => {
                if phase != Phase::Completed {
                    return Vec::new();
                }
                let text = output.to_text().unwrap_or_default();
                self.finish_with_output(id, Some(name), &text, acp::ToolCallStatus::Completed)
            }
            ThreadItemPayload::CommandExecution {
                id,
                command,
                cwd,
                status,
                aggregated_output,
                exit_code,
                duration_ms,
                ..
            } => {
                let mut view = ToolView::new(id, acp::ToolKind::Execute, command.clone());
                view.status = match status {
                    CommandExecutionStatus::InProgress => acp::ToolCallStatus::InProgress,
                    CommandExecutionStatus::Completed => acp::ToolCallStatus::Completed,
                    CommandExecutionStatus::Failed | CommandExecutionStatus::Declined => {
                        acp::ToolCallStatus::Failed
                    }
                };
                view.raw_input = Some(json!({ "command": command, "cwd": cwd.as_str() }));
                let terminal = self.terminal_for(id, phase, is_final(view.status));
                if terminal && !is_final(view.status) {
                    view.content = Some(vec![acp::ToolCallContent::Terminal(acp::Terminal::new(
                        acp::TerminalId::new(id.as_str()),
                    ))]);
                    view.meta = Some(meta_entry(
                        "terminal_info",
                        json!({ "terminal_id": id, "cwd": cwd.as_str() }),
                    ));
                }
                if is_final(view.status) {
                    let output = aggregated_output.as_deref().unwrap_or_default();
                    if terminal {
                        view.meta = Some(meta_entry(
                            "terminal_exit",
                            json!({ "terminal_id": id, "exit_code": exit_code, "signal": null }),
                        ));
                    } else if !output.is_empty() {
                        view.content = Some(vec![text_content(output)]);
                    }
                    // A client that falls back to `rawOutput` for the text would show this
                    // object for a command that printed nothing, so it is left out then.
                    if !output.is_empty() || *exit_code != Some(0) {
                        view.raw_output = Some(json!({
                            "exit_code": exit_code,
                            "duration_ms": duration_ms,
                        }));
                    }
                }
                self.tool(view)
            }
            ThreadItemPayload::FileChange {
                id,
                changes,
                status,
                ..
            } => {
                let title = match changes.as_slice() {
                    [change] => format!("Edit {}", change.path),
                    _ => format!("Edit {} files", changes.len()),
                };
                let mut view = ToolView::new(id, acp::ToolKind::Edit, title);
                view.status = match status {
                    PatchApplyStatus::InProgress => acp::ToolCallStatus::InProgress,
                    PatchApplyStatus::Completed => acp::ToolCallStatus::Completed,
                    PatchApplyStatus::Failed | PatchApplyStatus::Declined => {
                        acp::ToolCallStatus::Failed
                    }
                };
                let (content, locations) = changes_content(changes);
                view.content = Some(content);
                view.locations = Some(locations);
                self.tool(view)
            }
            ThreadItemPayload::McpToolCall {
                id,
                server,
                tool,
                status,
                arguments,
                result,
                error,
                ..
            } => {
                let mut view = ToolView::new(id, acp::ToolKind::Other, format!("{server}: {tool}"));
                view.name = Some(mcp_tool_name(server, tool));
                view.replaces_raw = true;
                view.status = match status {
                    McpToolCallStatus::InProgress => acp::ToolCallStatus::InProgress,
                    McpToolCallStatus::Completed => acp::ToolCallStatus::Completed,
                    McpToolCallStatus::Failed => acp::ToolCallStatus::Failed,
                };
                view.raw_input = Some(json!({
                    "server": server,
                    "tool": tool,
                    "arguments": arguments,
                }));
                if is_final(view.status) {
                    let texts: Vec<acp::ToolCallContent> = result
                        .iter()
                        .flat_map(|result| result.content.iter())
                        .filter_map(|block| block.get("text").and_then(Value::as_str))
                        .filter(|text| !text.is_empty())
                        .map(text_content)
                        .chain(
                            error
                                .iter()
                                .map(|error| text_content(error.message.clone())),
                        )
                        .collect();
                    if !texts.is_empty() {
                        view.content = Some(texts);
                    }
                    view.raw_output = Some(json!({ "result": result, "error": error }));
                }
                self.tool(view)
            }
            ThreadItemPayload::DynamicToolCall {
                id,
                tool,
                arguments,
                status,
                ..
            } => {
                let mut view = ToolView::new(id, acp::ToolKind::Other, tool.clone());
                view.name = Some(tool.clone());
                view.replaces_raw = true;
                view.status = match status {
                    DynamicToolCallStatus::InProgress => acp::ToolCallStatus::InProgress,
                    DynamicToolCallStatus::Completed => acp::ToolCallStatus::Completed,
                    DynamicToolCallStatus::Failed => acp::ToolCallStatus::Failed,
                };
                view.raw_input = Some(arguments.clone());
                self.tool(view)
            }
            ThreadItemPayload::CollabAgentToolCall {
                id,
                tool,
                status,
                prompt,
                ..
            } => {
                let tool_name = serde_json::to_value(tool)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_string))
                    .unwrap_or_else(|| "agent".to_string());
                let title = match prompt.as_deref().filter(|prompt| !prompt.is_empty()) {
                    Some(prompt) => prompt.lines().next().unwrap_or(prompt).to_string(),
                    None => tool_name.clone(),
                };
                let mut view = ToolView::new(id, acp::ToolKind::Other, title);
                view.status = match status {
                    CollabAgentToolCallStatus::InProgress => acp::ToolCallStatus::InProgress,
                    CollabAgentToolCallStatus::Completed => acp::ToolCallStatus::Completed,
                    CollabAgentToolCallStatus::Failed | CollabAgentToolCallStatus::Interrupted => {
                        acp::ToolCallStatus::Failed
                    }
                };
                view.raw_input = Some(json!({ "tool": tool_name, "prompt": prompt }));
                self.tool(view)
            }
            ThreadItemPayload::SubAgentActivity {
                id,
                kind,
                agent_path,
                ..
            } => {
                let mut view =
                    ToolView::new(id, acp::ToolKind::Other, format!("Agent {agent_path}"));
                view.status = match (kind, phase) {
                    (SubAgentActivityKind::Interrupted, _) => acp::ToolCallStatus::Failed,
                    (_, Phase::Completed) => acp::ToolCallStatus::Completed,
                    (_, Phase::Started) => acp::ToolCallStatus::InProgress,
                };
                self.tool(view)
            }
            ThreadItemPayload::WebSearch(search) => {
                let title = if search.query.is_empty() {
                    "Web search"
                } else {
                    search.query.as_str()
                };
                let mut view = ToolView::new(&search.id, acp::ToolKind::Search, title);
                view.status = phase_status(phase);
                view.raw_input = Some(json!({ "query": search.query }));
                self.tool(view)
            }
            ThreadItemPayload::ImageView { id, path, .. } => {
                let path = path.as_str();
                let name = path.rsplit('/').next().unwrap_or(path);
                let mut view = ToolView::new(id, acp::ToolKind::Read, format!("View image {path}"));
                view.status = phase_status(phase);
                view.content = Some(vec![acp::ToolCallContent::Content(acp::Content::new(
                    acp::ContentBlock::ResourceLink(acp::ResourceLink::new(
                        name,
                        format!("file://{path}"),
                    )),
                ))]);
                view.locations = Some(vec![acp::ToolCallLocation::new(path)]);
                view.raw_input = Some(json!({ "file_path": path }));
                self.tool(view)
            }
            ThreadItemPayload::ContextCompaction { id, .. } => {
                let mut view = ToolView::new(id, acp::ToolKind::Think, "Compact conversation");
                view.status = phase_status(phase);
                self.tool(view)
            }
            ThreadItemPayload::UserMessage { .. }
            | ThreadItemPayload::HookPrompt { .. }
            | ThreadItemPayload::Sleep(_)
            | ThreadItemPayload::ImageGeneration(_)
            | ThreadItemPayload::EnteredReviewMode { .. } => Vec::new(),
        }
    }

    /// Whether a command's output goes to a display-only terminal. Decided when the command
    /// starts: one first seen at its end has no terminal to write to.
    fn terminal_for(&mut self, id: &str, phase: Phase, ended: bool) -> bool {
        let terminal_output = self.terminal_output;
        let call = self.calls.entry(id.to_string()).or_default();
        if phase == Phase::Started && !ended && terminal_output && !call.hidden {
            call.terminal = true;
        }
        call.terminal
    }

    fn tool(&mut self, view: ToolView) -> Vec<acp::SessionUpdate> {
        let call = self.calls.entry(view.id.clone()).or_default();
        if call.hidden || (call.done && !call.closed_by_output) {
            return Vec::new();
        }
        call.closed_by_output = false;
        let ended = is_final(view.status);
        let id = acp::ToolCallId::new(view.id.as_str());
        if !call.announced {
            call.announced = true;
            call.done = ended;
            // A deferred raw call supplies nothing the typed item lacks.
            call.deferred = None;
            return vec![acp::SessionUpdate::ToolCall(
                acp::ToolCall::new(id, view.title)
                    .name(view.name)
                    .kind(view.kind)
                    .status(view.status)
                    .content(view.content.unwrap_or_default())
                    .locations(view.locations.unwrap_or_default())
                    .raw_input(view.raw_input)
                    .raw_output(view.raw_output)
                    .meta(view.meta),
            )];
        }
        call.done = ended;
        let mut fields = acp::ToolCallUpdateFields::new()
            .status(view.status)
            .content(view.content)
            .locations(view.locations)
            .raw_output(view.raw_output);
        if !call.from_raw || view.replaces_raw {
            fields = fields
                .title(view.title)
                .kind(view.kind)
                .name(view.name)
                .raw_input(view.raw_input);
        }
        vec![acp::SessionUpdate::ToolCallUpdate(
            acp::ToolCallUpdate::new(id, fields).meta(view.meta),
        )]
    }
}

fn phase_status(phase: Phase) -> acp::ToolCallStatus {
    match phase {
        Phase::Started => acp::ToolCallStatus::InProgress,
        Phase::Completed => acp::ToolCallStatus::Completed,
    }
}

#[cfg(test)]
#[path = "mapping_tests.rs"]
mod tests;
