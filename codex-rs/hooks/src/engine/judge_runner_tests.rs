// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::turn_stop_reason;
use super::verdict_output;
use super::with_arguments;
use crate::engine::ConfiguredHandler;
use crate::engine::ConfiguredHandlerKind;
use crate::engine::HandlerRunResult;
use codex_protocol::protocol::HookEventName;
use codex_utils_absolute_path::test_support::PathBufExt;
use codex_utils_absolute_path::test_support::test_path_buf;

#[test]
fn the_hook_input_replaces_arguments_or_follows_the_prompt() {
    assert_eq!(
        with_arguments("Check $ARGUMENTS twice: $ARGUMENTS", r#"{"a":1}"#),
        r#"Check {"a":1} twice: {"a":1}"#
    );
    assert_eq!(
        with_arguments("Did the tests pass?", r#"{"a":1}"#),
        "Did the tests pass?\n\nARGUMENTS: {\"a\":1}"
    );
}

#[test]
fn a_verdict_reads_as_a_command_hook_result() {
    assert_eq!(
        verdict_output("Prompt", r#" {"ok": true} "#),
        (0, String::new(), String::new())
    );
    assert_eq!(
        verdict_output("Prompt", r#"{"ok": false, "reason": "tests did not run"}"#),
        (
            2,
            String::new(),
            "Prompt hook condition was not met: tests did not run".to_string()
        )
    );
    assert_eq!(
        verdict_output("Agent", r#"{"ok": false}"#),
        (
            2,
            String::new(),
            "Agent hook condition was not met: no reason given".to_string()
        )
    );
    let (exit_code, stdout, stderr) = verdict_output("Prompt", "looks fine to me");
    assert_eq!((exit_code, stdout.as_str()), (1, "looks fine to me"));
    assert!(stderr.starts_with("JSON validation failed: "), "{stderr}");
}

#[test]
fn only_a_prompt_hook_without_continue_on_block_ends_the_turn() {
    let not_met = run_result(
        Some(2),
        "Prompt hook condition was not met: tests did not run",
    );
    assert_eq!(
        turn_stop_reason(
            &judge(/*agentic*/ false, /*continue_on_block*/ false),
            &not_met
        ),
        Some("tests did not run".to_string())
    );
    assert_eq!(
        turn_stop_reason(
            &judge(/*agentic*/ false, /*continue_on_block*/ true),
            &not_met
        ),
        None
    );
    assert_eq!(
        turn_stop_reason(
            &judge(/*agentic*/ true, /*continue_on_block*/ false),
            &not_met
        ),
        None
    );
    assert_eq!(
        turn_stop_reason(
            &judge(/*agentic*/ false, /*continue_on_block*/ false),
            &run_result(Some(1), "Error executing prompt hook: timed out after 30s")
        ),
        None
    );
}

fn judge(agentic: bool, continue_on_block: bool) -> ConfiguredHandler {
    ConfiguredHandler {
        include_workspace_roots: false,
        builtin: false,
        plugin_trust: None,
        event_name: HookEventName::PreToolUse,
        matcher: None,
        timeout_sec: 30,
        status_message: None,
        on_failure: Default::default(),
        additional_context_limit: Default::default(),
        source_path: test_path_buf("/tmp/settings.json").abs().into(),
        source: codex_protocol::protocol::HookSource::User,
        display_order: 0,
        kind: ConfiguredHandlerKind::Judge {
            prompt: "Is it safe?".to_string(),
            agentic,
            model: None,
        },
        options: crate::engine::HandlerOptions {
            continue_on_block,
            ..Default::default()
        },
    }
}

fn run_result(exit_code: Option<i32>, stderr: &str) -> HandlerRunResult {
    HandlerRunResult {
        encrypted_context: Vec::new(),
        structured_content: None,
        context_metadata: codex_protocol::models::ContentItemMetadata::command_hook(),
        started_at: 1,
        completed_at: 2,
        duration_ms: 1,
        exit_code,
        stdout: String::new(),
        stderr: stderr.to_string(),
        error: None,
    }
}
