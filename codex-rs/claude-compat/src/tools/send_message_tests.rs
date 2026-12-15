// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::StoppedStatus;
use super::description;
use super::is_broadcast;
use super::queued_text;
use super::result_text;
use super::resume_failed_text;
use super::resumed_text;
use super::unknown_agent_text;

#[test]
fn the_results_are_claude_codes_texts() {
    assert_eq!(
        queued_text("a1"),
        "Message queued for delivery to a1 at its next tool round."
    );
    assert_eq!(
        resumed_text("a1", StoppedStatus::Completed.as_str()),
        "Agent \"a1\" was stopped (completed); resumed it in the background with your message. You'll be notified when it finishes."
    );
    assert_eq!(
        resume_failed_text("a1", StoppedStatus::Failed.as_str(), "no rollout"),
        "Agent \"a1\" is stopped (failed) and could not be resumed: no rollout"
    );
    assert_eq!(StoppedStatus::Killed.as_str(), "killed");
}

#[test]
fn the_result_is_the_json_claude_code_returns() {
    let text = result_text(true, "Message queued.");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(
        value,
        serde_json::json!({ "success": true, "message": "Message queued." })
    );
}

#[test]
fn the_description_names_the_agent_tool() {
    let text = description();
    assert!(text.starts_with("Send a message to another agent.\n\n```json\n{\"to\": "));
    assert!(text.contains("`to` is the agentId an Agent result gave you"));
    assert!(!text.contains("{AGENT}"));
    assert!(unknown_agent_text("x").contains("SendMessage reaches the agents you started"));
}

#[test]
fn only_a_star_is_a_broadcast() {
    assert!(is_broadcast("*"));
    assert!(is_broadcast(" * "));
    assert!(!is_broadcast("a*"));
}
