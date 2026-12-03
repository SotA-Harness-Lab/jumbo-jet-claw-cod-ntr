// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: marked the remaining Windows-only code; test through Claude Code's tool set

use core_test_support::responses;
use serde_json::json;
use std::path::Path;

/// The `Bash` command line for `command`. `Bash` has no working directory parameter, so a
/// `workdir` is entered with `cd` before the command runs.
fn bash_command_line(command: &[String], workdir: Option<&Path>) -> anyhow::Result<String> {
    let command_str = shlex::try_join(command.iter().map(String::as_str))?;
    match workdir {
        Some(workdir) => {
            let workdir = workdir.to_string_lossy();
            let workdir = shlex::try_quote(&workdir)?;
            Ok(format!("cd {workdir} && {command_str}"))
        }
        None => Ok(command_str),
    }
}

/// A response in which the model calls `Bash` with `command`, stopped after `timeout_ms`.
pub fn create_command_execution_sse_response(
    command: Vec<String>,
    workdir: Option<&Path>,
    timeout_ms: Option<u64>,
    call_id: &str,
) -> anyhow::Result<String> {
    let mut arguments = json!({
        "command": bash_command_line(&command, workdir)?,
    });
    if let Some(timeout_ms) = timeout_ms {
        arguments["timeout"] = json!(timeout_ms);
    }
    Ok(responses::sse(vec![
        responses::ev_response_created("resp-1"),
        responses::ev_bash_call_with_args(call_id, &arguments),
        responses::ev_completed("resp-1"),
    ]))
}

/// A response in which the model calls `Bash` with `command` and asks to run it outside the
/// sandbox.
pub fn create_escalated_command_execution_sse_response(
    command: Vec<String>,
    workdir: Option<&Path>,
    timeout_ms: Option<u64>,
    call_id: &str,
) -> anyhow::Result<String> {
    let mut arguments = json!({
        "command": bash_command_line(&command, workdir)?,
        "dangerouslyDisableSandbox": true,
        "description": "Test approval request."
    });
    if let Some(timeout_ms) = timeout_ms {
        arguments["timeout"] = json!(timeout_ms);
    }
    Ok(responses::sse(vec![
        responses::ev_response_created("resp-1"),
        responses::ev_bash_call_with_args(call_id, &arguments),
        responses::ev_completed("resp-1"),
    ]))
}

pub fn create_final_assistant_message_sse_response(message: &str) -> anyhow::Result<String> {
    Ok(responses::sse(vec![
        responses::ev_response_created("resp-1"),
        responses::ev_assistant_message("msg-1", message),
        responses::ev_completed("resp-1"),
    ]))
}

pub fn create_exec_command_sse_response(call_id: &str) -> anyhow::Result<String> {
    // WINDOWS-REMNANT
    let (cmd, args) = if cfg!(windows) {
        ("cmd.exe", vec!["/d", "/c", "echo hi"])
    } else {
        ("/bin/sh", vec!["-c", "echo hi"])
    };
    let command = std::iter::once(cmd.to_string())
        .chain(args.into_iter().map(str::to_string))
        .collect::<Vec<_>>();
    let arguments = json!({
        "command": command.join(" "),
    });
    Ok(responses::sse(vec![
        responses::ev_response_created("resp-1"),
        responses::ev_bash_call_with_args(call_id, &arguments),
        responses::ev_completed("resp-1"),
    ]))
}

pub fn create_request_user_input_sse_response(call_id: &str) -> anyhow::Result<String> {
    // `AskUserQuestion` numbers the questions it passes on: this one reaches the client as
    // `question_1`.
    let arguments = json!({
        "questions": [{
            "header": "Confirm",
            "question": "Proceed with the plan?",
            "options": [{
                "label": "Yes (Recommended)",
                "description": "Continue the current plan."
            }, {
                "label": "No",
                "description": "Stop and revisit the approach."
            }]
        }]
    });

    Ok(responses::sse(vec![
        responses::ev_response_created("resp-1"),
        responses::ev_claude_tool_call(call_id, "AskUserQuestion", &arguments),
        responses::ev_completed("resp-1"),
    ]))
}

pub fn create_request_permissions_sse_response(call_id: &str) -> anyhow::Result<String> {
    let tool_call_arguments = serde_json::to_string(&json!({
        "reason": "Select a workspace root",
        "permissions": {
            "file_system": {
                "write": [
                    ".",
                    "../shared"
                ]
            }
        }
    }))?;

    Ok(responses::sse(vec![
        responses::ev_response_created("resp-1"),
        responses::ev_function_call(call_id, "request_permissions", &tool_call_arguments),
        responses::ev_completed("resp-1"),
    ]))
}
