// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_utils_path_uri::PathUri;
use pretty_assertions::assert_eq;
use serde_json::json;

use super::ClaudeToolOutput;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;

fn payload() -> ToolPayload {
    ToolPayload::Function {
        arguments: "{}".to_string(),
    }
}

#[test]
fn a_failed_result_is_logged_as_one() {
    let done = ClaudeToolOutput::new("ok".to_string(), json!({ "stdout": "ok" }));
    assert!(done.success_for_logging());
    assert_eq!(done.post_tool_use_failure(), None);

    let failed = ClaudeToolOutput::error("Exit code 2".to_string(), json!({ "stdout": "" }));
    assert!(!failed.success_for_logging());
    assert_eq!(
        failed.post_tool_use_failure(),
        Some("Exit code 2".to_string())
    );
}

#[test]
fn a_result_carries_what_its_tool_gives_hooks_scripts_and_the_history() {
    let plain = ClaudeToolOutput::new("text".to_string(), json!({ "stdout": "text" }));
    assert_eq!(plain.post_tool_use_cwd(), None);
    assert_eq!(
        plain.code_mode_result(&payload()).into_json(),
        json!("text")
    );
    assert_eq!(plain.fallback_token_limit_override(), None);

    let cwd = PathUri::parse("file:///w/project/sub").expect("cwd");
    let result = ClaudeToolOutput::new("text".to_string(), json!({ "stdout": "text" }))
        .with_hook_cwd(Some(cwd.clone()))
        .with_code_mode_result(Some(json!({ "stdout": "all of it", "exit_code": 0 })))
        .with_history_token_limit(Some(9_000));
    assert_eq!(result.post_tool_use_cwd(), Some(cwd));
    assert_eq!(
        result.code_mode_result(&payload()).into_json(),
        json!({ "stdout": "all of it", "exit_code": 0 })
    );
    assert_eq!(result.fallback_token_limit_override(), Some(9_000));
    assert_eq!(
        result.post_tool_use_response("call", &payload()),
        Some(json!({ "stdout": "text" }))
    );
}
