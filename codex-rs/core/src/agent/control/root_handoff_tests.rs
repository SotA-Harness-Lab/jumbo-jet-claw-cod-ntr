// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_protocol::AgentPath;
use serde_json::json;

use super::is_handoff;
use super::task_name;

fn path(path: &str) -> AgentPath {
    AgentPath::from_string(path.to_string()).expect("agent path")
}

#[test]
fn an_agent_call_is_the_handoff_to_the_agent_it_started() {
    let args = json!({ "description": "Review the parser", "prompt": "Read src/parser.rs" });
    let name = task_name("Review the parser", "call_AbC123xyz");
    let worker = path(&format!("/root/{name}"));

    assert!(is_handoff("Agent", Some("call_AbC123xyz"), &args, &worker));
    // An agent the worker started is reached through the same handoff.
    assert!(is_handoff(
        "Agent",
        Some("call_AbC123xyz"),
        &args,
        &path(&format!("/root/{name}/child"))
    ));
    // Another call with the same description started another agent.
    assert!(!is_handoff("Agent", Some("call_other000"), &args, &worker));
    assert!(!is_handoff(
        "Agent",
        Some("call_AbC123xyz"),
        &json!({ "description": "Write the docs", "prompt": "..." }),
        &worker
    ));
    assert!(!is_handoff(
        "Agent",
        Some("call_AbC123xyz"),
        &json!({}),
        &worker
    ));
}

#[test]
fn a_nested_agent_call_is_matched_by_its_description() {
    let args = json!({ "description": "Review the parser", "prompt": "Read src/parser.rs" });
    let name = task_name("Review the parser", "call_AbC123xyz");

    assert!(is_handoff(
        "Agent",
        /*call_id*/ None,
        &args,
        &path(&format!("/root/{name}"))
    ));
    assert!(is_handoff(
        "Agent",
        /*call_id*/ None,
        &args,
        &path(&format!("/root/{name}/child"))
    ));
    assert!(!is_handoff(
        "Agent",
        /*call_id*/ None,
        &args,
        &path("/root/review_the_parser_and_more_abc123")
    ));
    assert!(!is_handoff(
        "Agent",
        /*call_id*/ None,
        &args,
        &path("/root/write_the_docs_abc123")
    ));
}

#[test]
fn codex_handoff_tools_name_their_recipient() {
    let worker = path("/root/worker");
    assert!(is_handoff(
        "spawn_agent",
        Some("call-1"),
        &json!({ "task_name": "worker", "message": "go" }),
        &worker
    ));
    assert!(is_handoff(
        "collaboration.send_message",
        /*call_id*/ None,
        &json!({ "target": "/root/worker", "message": "more" }),
        &worker
    ));
    assert!(!is_handoff(
        "followup_task",
        Some("call-2"),
        &json!({ "target": "/root/other", "message": "more" }),
        &worker
    ));
    assert!(!is_handoff(
        "wait_agent",
        Some("call-3"),
        &json!({ "target": "/root/worker" }),
        &worker
    ));
}

#[test]
fn an_agent_call_with_a_name_hands_off_to_the_agent_of_that_name() {
    let args = json!({ "description": "Review the parser", "prompt": "...", "name": "reviewer" });
    let worker = path("/root/reviewer");

    assert!(is_handoff("Agent", Some("call_AbC123xyz"), &args, &worker));
    assert!(is_handoff("Agent", /*call_id*/ None, &args, &worker));
    assert!(!is_handoff(
        "Agent",
        Some("call_AbC123xyz"),
        &args,
        &path(&format!(
            "/root/{}",
            task_name("Review the parser", "call_AbC123xyz")
        ))
    ));
}

#[test]
fn a_send_message_call_hands_off_to_the_agent_it_names() {
    let worker = path("/root/worker");

    for to in ["worker", "/root/worker"] {
        let args = json!({ "to": to, "message": "Check the logs too." });
        assert!(
            is_handoff("SendMessage", Some("call-1"), &args, &worker),
            "{to}"
        );
        assert!(
            is_handoff("SendMessage", /*call_id*/ None, &args, &worker),
            "{to}"
        );
    }
    assert!(!is_handoff(
        "SendMessage",
        Some("call-2"),
        &json!({ "to": "other", "message": "more" }),
        &worker
    ));
    assert!(!is_handoff(
        "SendMessage",
        Some("call-3"),
        &json!({ "target": "/root/worker", "message": "more" }),
        &worker
    ));
}
