// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use codex_app_server_protocol::AgentMessageDeltaNotification;
use codex_app_server_protocol::CommandExecutionOutputDeltaNotification;
use codex_app_server_protocol::ItemCompletedNotification;
use codex_app_server_protocol::ItemStartedNotification;
use codex_app_server_protocol::RawResponseItemCompletedNotification;
use codex_app_server_protocol::ReasoningSummaryPartAddedNotification;
use codex_app_server_protocol::ReasoningSummaryTextDeltaNotification;
use codex_app_server_protocol::ThreadNameUpdatedNotification;
use codex_app_server_protocol::TurnPlanUpdatedNotification;
use pretty_assertions::assert_eq;

// Fixtures are written as the wire JSON of the app-server protocol, so the tests also pin the
// shapes this module reads.

fn item(value: Value) -> ThreadItem {
    serde_json::from_value(value).expect("thread item fixture")
}

fn started(value: Value) -> ServerNotification {
    ServerNotification::ItemStarted(ItemStartedNotification {
        item: item(value),
        thread_id: "t".to_string(),
        turn_id: "turn".to_string(),
        started_at_ms: 0,
    })
}

fn completed(value: Value) -> ServerNotification {
    ServerNotification::ItemCompleted(ItemCompletedNotification {
        item: item(value),
        thread_id: "t".to_string(),
        turn_id: "turn".to_string(),
        content_token_count: None,
        completed_at_ms: 0,
    })
}

fn raw(value: Value) -> ServerNotification {
    ServerNotification::RawResponseItemCompleted(RawResponseItemCompletedNotification {
        thread_id: "t".to_string(),
        turn_id: "turn".to_string(),
        item: serde_json::from_value(value).expect("response item fixture"),
    })
}

fn raw_call(call_id: &str, name: &str, arguments: Value) -> ServerNotification {
    raw(json!({
        "type": "function_call",
        "name": name,
        "arguments": arguments.to_string(),
        "call_id": call_id,
    }))
}

fn raw_output(call_id: &str, output: &str) -> ServerNotification {
    raw(json!({ "type": "function_call_output", "call_id": call_id, "output": output }))
}

fn command(id: &str, status: &str, output: Option<&str>, exit_code: Option<i32>) -> Value {
    json!({
        "type": "commandExecution",
        "id": id,
        "command": "cargo test",
        "cwd": "/w",
        "processId": null,
        "status": status,
        "commandActions": [],
        "aggregatedOutput": output,
        "exitCode": exit_code,
        "durationMs": 12,
    })
}

fn encode(updates: Vec<acp::SessionUpdate>) -> Value {
    serde_json::to_value(updates).expect("updates encode")
}

fn send(mapper: &mut Mapper, notification: ServerNotification) -> Value {
    encode(mapper.notification(&notification))
}

#[test]
fn message_deltas_stream_and_the_completed_item_adds_nothing() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    let delta = ServerNotification::AgentMessageDelta(AgentMessageDeltaNotification {
        thread_id: "t".to_string(),
        turn_id: "turn".to_string(),
        item_id: "msg-1".to_string(),
        delta: "Hel".to_string(),
        delta_encoded: None,
    });
    assert_eq!(
        send(&mut mapper, delta),
        json!([{
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "Hel" },
            "messageId": "msg-1",
        }])
    );
    assert_eq!(
        send(
            &mut mapper,
            completed(json!({ "type": "agentMessage", "id": "msg-1", "text": "Hello" }))
        ),
        json!([])
    );
}

#[test]
fn message_without_deltas_is_sent_whole() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    assert_eq!(
        send(
            &mut mapper,
            completed(json!({ "type": "agentMessage", "id": "msg-2", "text": "Done." }))
        ),
        json!([{
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "Done." },
            "messageId": "msg-2",
        }])
    );
}

#[test]
fn reasoning_becomes_thought_chunks() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    let delta =
        ServerNotification::ReasoningSummaryTextDelta(ReasoningSummaryTextDeltaNotification {
            thread_id: "t".to_string(),
            turn_id: "turn".to_string(),
            item_id: "rs-1".to_string(),
            delta: "Thinking".to_string(),
            summary_index: 0,
        });
    assert_eq!(
        send(&mut mapper, delta),
        json!([{
            "sessionUpdate": "agent_thought_chunk",
            "content": { "type": "text", "text": "Thinking" },
            "messageId": "rs-1",
        }])
    );
    let part = |summary_index| {
        ServerNotification::ReasoningSummaryPartAdded(ReasoningSummaryPartAddedNotification {
            thread_id: "t".to_string(),
            turn_id: "turn".to_string(),
            item_id: "rs-1".to_string(),
            summary_index,
        })
    };
    assert_eq!(send(&mut mapper, part(0)), json!([]));
    assert_eq!(
        send(&mut mapper, part(1)),
        json!([{
            "sessionUpdate": "agent_thought_chunk",
            "content": { "type": "text", "text": "\n\n" },
            "messageId": "rs-1",
        }])
    );
    // A reasoning item that never streamed is sent whole when it completes.
    assert_eq!(
        send(
            &mut mapper,
            completed(json!({
                "type": "reasoning",
                "id": "rs-2",
                "summary": ["First.", "Second."],
                "content": [],
            }))
        ),
        json!([{
            "sessionUpdate": "agent_thought_chunk",
            "content": { "type": "text", "text": "First.\n\nSecond." },
            "messageId": "rs-2",
        }])
    );
}

#[test]
fn raw_call_announces_and_typed_item_updates_the_same_id() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    assert_eq!(
        send(
            &mut mapper,
            raw_call("call-1", "Bash", json!({ "command": "cargo test" }))
        ),
        json!([{
            "sessionUpdate": "tool_call",
            "toolCallId": "call-1",
            "title": "cargo test",
            "name": "Bash",
            "kind": "execute",
            "rawInput": { "command": "cargo test" },
        }])
    );
    // `pending`, the status of a call just announced, is the protocol's default and is not
    // written out; the same holds for the kind `other`.
    assert!(mapper.is_announced("call-1"));

    // The typed item keeps the title, kind and input the raw call announced.
    assert_eq!(
        send(
            &mut mapper,
            started(command("call-1", "inProgress", None, None))
        ),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "status": "in_progress",
        }])
    );

    // Without a terminal, output deltas are held back and the text goes out once.
    let delta =
        ServerNotification::CommandExecutionOutputDelta(CommandExecutionOutputDeltaNotification {
            thread_id: "t".to_string(),
            turn_id: "turn".to_string(),
            item_id: "call-1".to_string(),
            delta: "ok\n".to_string(),
        });
    assert_eq!(send(&mut mapper, delta), json!([]));
    assert_eq!(
        send(
            &mut mapper,
            completed(command("call-1", "completed", Some("ok\n"), Some(0)))
        ),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "status": "completed",
            "content": [{ "type": "content", "content": { "type": "text", "text": "ok\n" } }],
            "rawOutput": { "exit_code": 0, "duration_ms": 12 },
        }])
    );

    // The model-facing output arrives after the typed item and must not repeat the result.
    assert_eq!(send(&mut mapper, raw_output("call-1", "ok\n")), json!([]));
}

#[test]
fn failed_command_is_marked_failed() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    send(
        &mut mapper,
        raw_call("call-1", "Bash", json!({ "command": "false" })),
    );
    let updates = send(
        &mut mapper,
        completed(command("call-1", "failed", Some(""), Some(1))),
    );
    assert_eq!(
        updates,
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "status": "failed",
            "rawOutput": { "exit_code": 1, "duration_ms": 12 },
        }])
    );
}

#[test]
fn terminal_clients_get_output_through_meta() {
    let mut mapper = Mapper::new(/*terminal_output*/ true);
    send(
        &mut mapper,
        raw_call("call-1", "Bash", json!({ "command": "cargo test" })),
    );
    assert_eq!(
        send(
            &mut mapper,
            started(command("call-1", "inProgress", None, None))
        ),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "status": "in_progress",
            "content": [{ "type": "terminal", "terminalId": "call-1" }],
            "_meta": { "terminal_info": { "terminal_id": "call-1", "cwd": "/w" } },
        }])
    );
    let delta =
        ServerNotification::CommandExecutionOutputDelta(CommandExecutionOutputDeltaNotification {
            thread_id: "t".to_string(),
            turn_id: "turn".to_string(),
            item_id: "call-1".to_string(),
            delta: "ok\n".to_string(),
        });
    assert_eq!(
        send(&mut mapper, delta),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "_meta": { "terminal_output": { "terminal_id": "call-1", "data": "ok\n" } },
        }])
    );
    assert_eq!(
        send(
            &mut mapper,
            completed(command("call-1", "completed", Some("ok\n"), Some(0)))
        ),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "status": "completed",
            "rawOutput": { "exit_code": 0, "duration_ms": 12 },
            "_meta": {
                "terminal_exit": { "terminal_id": "call-1", "exit_code": 0, "signal": null },
            },
        }])
    );
}

#[test]
fn typed_item_alone_announces_a_full_tool_call() {
    // A thread without raw events: the typed item is all there is.
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    assert_eq!(
        send(
            &mut mapper,
            completed(command("call-9", "completed", Some("ok\n"), Some(0)))
        ),
        json!([{
            "sessionUpdate": "tool_call",
            "toolCallId": "call-9",
            "title": "cargo test",
            "kind": "execute",
            "status": "completed",
            "content": [{ "type": "content", "content": { "type": "text", "text": "ok\n" } }],
            "rawInput": { "command": "cargo test", "cwd": "/w" },
            "rawOutput": { "exit_code": 0, "duration_ms": 12 },
        }])
    );
}

#[test]
fn tool_without_a_typed_item_completes_on_its_raw_output() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    send(
        &mut mapper,
        raw_call("call-2", "Read", json!({ "file_path": "/w/a.rs" })),
    );
    assert_eq!(
        send(&mut mapper, raw_output("call-2", "fn main() {}")),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-2",
            "status": "completed",
            "content": [{
                "type": "content",
                "content": { "type": "text", "text": "fn main() {}" },
            }],
            "rawOutput": "fn main() {}",
        }])
    );
    // The typed output item of the same call adds nothing.
    assert_eq!(
        send(
            &mut mapper,
            completed(json!({
                "type": "functionCallOutput",
                "id": "call-2",
                "name": "Read",
                "namespace": null,
                "output": "fn main() {}",
            }))
        ),
        json!([])
    );
}

#[test]
fn file_change_carries_diffs_and_locations() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    send(
        &mut mapper,
        raw_call(
            "call-3",
            "Edit",
            json!({ "file_path": "/w/a.rs", "old_string": "a", "new_string": "b" }),
        ),
    );
    assert_eq!(
        send(
            &mut mapper,
            completed(json!({
                "type": "fileChange",
                "id": "call-3",
                "changes": [{
                    "path": "/w/a.rs",
                    "kind": { "type": "update", "move_path": null },
                    "diff": "@@ -1 +1 @@\n-a\n+b\n",
                }],
                "status": "completed",
            }))
        ),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-3",
            "status": "completed",
            "content": [{ "type": "diff", "path": "/w/a.rs", "oldText": "a\n", "newText": "b\n" }],
            "locations": [{ "path": "/w/a.rs" }],
        }])
    );
}

#[test]
fn mcp_call_waits_for_its_typed_item_and_names_server_and_tool() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    assert_eq!(
        send(
            &mut mapper,
            raw(json!({
                "type": "function_call",
                "name": "search",
                "namespace": "mcp__docs__",
                "arguments": "{\"q\":\"acp\"}",
                "call_id": "call-4",
            }))
        ),
        json!([])
    );
    assert!(!mapper.is_announced("call-4"));
    let mcp = |status: &str, result: Value| {
        json!({
            "type": "mcpToolCall",
            "id": "call-4",
            "server": "docs",
            "environmentId": null,
            "tool": "search",
            "status": status,
            "arguments": { "q": "acp" },
            "appContext": null,
            "mcpAppUi": null,
            "pluginId": null,
            "readOnlyHint": null,
            "result": result,
            "error": null,
            "durationMs": null,
        })
    };
    assert_eq!(
        send(&mut mapper, started(mcp("inProgress", Value::Null))),
        json!([{
            "sessionUpdate": "tool_call",
            "toolCallId": "call-4",
            "title": "docs: search",
            "name": "mcp__docs__search",
            "status": "in_progress",
            "rawInput": { "server": "docs", "tool": "search", "arguments": { "q": "acp" } },
        }])
    );
    let result = json!({
        "content": [{ "type": "text", "text": "found" }],
        "structuredContent": null,
        "_meta": null,
    });
    let updates = send(&mut mapper, completed(mcp("completed", result)));
    assert_eq!(updates[0]["sessionUpdate"], json!("tool_call_update"));
    assert_eq!(updates[0]["status"], json!("completed"));
    assert_eq!(
        updates[0]["content"],
        json!([{ "type": "content", "content": { "type": "text", "text": "found" } }])
    );
    assert_eq!(
        updates[0]["rawOutput"]["result"]["content"],
        json!([{ "type": "text", "text": "found" }])
    );
    assert_eq!(updates[0]["rawOutput"]["error"], Value::Null);
}

#[test]
fn hidden_tools_never_become_tool_calls() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    assert_eq!(
        send(
            &mut mapper,
            raw_call("call-5", "TodoWrite", json!({ "todos": [] }))
        ),
        json!([])
    );
    assert_eq!(send(&mut mapper, raw_output("call-5", "ok")), json!([]));
    assert_eq!(
        send(
            &mut mapper,
            completed(json!({
                "type": "functionCallOutput",
                "id": "call-6",
                "name": "AskUserQuestion",
                "namespace": null,
                "output": "answered",
            }))
        ),
        json!([])
    );
    assert_eq!(encode(mapper.finish_turn(/*completed*/ true)), json!([]));
}

#[test]
fn plan_updates_become_plan_entries() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    let update = ServerNotification::TurnPlanUpdated(TurnPlanUpdatedNotification {
        thread_id: "t".to_string(),
        turn_id: "turn".to_string(),
        explanation: None,
        plan: vec![
            TurnPlanStep {
                step: "Read the code".to_string(),
                status: TurnPlanStepStatus::Completed,
            },
            TurnPlanStep {
                step: "Write the fix".to_string(),
                status: TurnPlanStepStatus::InProgress,
            },
            TurnPlanStep {
                step: "Run the tests".to_string(),
                status: TurnPlanStepStatus::Pending,
            },
        ],
    });
    assert_eq!(
        send(&mut mapper, update),
        json!([{
            "sessionUpdate": "plan",
            "entries": [
                { "content": "Read the code", "priority": "medium", "status": "completed" },
                { "content": "Write the fix", "priority": "medium", "status": "in_progress" },
                { "content": "Run the tests", "priority": "medium", "status": "pending" },
            ],
        }])
    );
}

#[test]
fn thread_name_becomes_the_session_title() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    let update = ServerNotification::ThreadNameUpdated(ThreadNameUpdatedNotification {
        thread_id: "t".to_string(),
        thread_name: Some("Fix the parser".to_string()),
    });
    assert_eq!(
        send(&mut mapper, update),
        json!([{ "sessionUpdate": "session_info_update", "title": "Fix the parser" }])
    );
}

#[test]
fn finishing_a_turn_closes_open_calls() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    send(
        &mut mapper,
        raw_call("call-7", "Bash", json!({ "command": "sleep 100" })),
    );
    send(
        &mut mapper,
        raw_call("call-8", "Read", json!({ "file_path": "/w/a.rs" })),
    );
    send(&mut mapper, raw_output("call-8", "text"));
    assert_eq!(
        encode(mapper.finish_turn(/*completed*/ false)),
        json!([{
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-7",
            "status": "failed",
        }])
    );
    assert!(!mapper.is_announced("call-7"));
}

#[test]
fn replay_shows_user_messages_and_finished_items() {
    let mut mapper = Mapper::new(/*terminal_output*/ true);
    let user = item(json!({
        "type": "userMessage",
        "id": "u-1",
        "clientId": null,
        "content": [{ "type": "text", "text": "Fix it", "text_elements": [] }],
    }));
    assert_eq!(
        encode(mapper.replay_item(&user)),
        json!([{
            "sessionUpdate": "user_message_chunk",
            "content": { "type": "text", "text": "Fix it" },
            "messageId": "u-1",
        }])
    );
    // A replayed command has no terminal to write to: its output is text content.
    let replayed =
        encode(mapper.replay_item(&item(command("call-1", "completed", Some("ok\n"), Some(0)))));
    assert_eq!(replayed[0]["sessionUpdate"], json!("tool_call"));
    assert_eq!(
        replayed[0]["content"],
        json!([{ "type": "content", "content": { "type": "text", "text": "ok\n" } }])
    );
    assert_eq!(replayed[0].get("_meta"), None);
}

#[test]
fn typed_item_after_the_raw_output_still_adds_its_result() {
    let mut mapper = Mapper::new(/*terminal_output*/ false);
    send(
        &mut mapper,
        raw_call("call-3", "Edit", json!({ "file_path": "/w/a.rs" })),
    );
    send(&mut mapper, raw_output("call-3", "updated"));
    let updates = send(
        &mut mapper,
        completed(json!({
            "type": "fileChange",
            "id": "call-3",
            "changes": [{
                "path": "/w/a.rs",
                "kind": { "type": "add" },
                "diff": "new file\n",
            }],
            "status": "completed",
        })),
    );
    assert_eq!(
        updates[0]["content"],
        json!([{ "type": "diff", "path": "/w/a.rs", "newText": "new file\n" }])
    );
    // And only once.
    assert_eq!(
        send(
            &mut mapper,
            completed(command("call-3", "completed", Some("x"), Some(0)))
        ),
        json!([])
    );
}
