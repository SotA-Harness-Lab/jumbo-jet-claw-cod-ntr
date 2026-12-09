// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use pretty_assertions::assert_eq;

/// A nested `Bash` call, which stands for `exec_command`, records its metadata although a
/// hook in another selected environment would deny it.
#[cfg_attr(windows, ignore = "no Bash on Windows")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nested_command_metadata_considers_other_selected_environments() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    let server = start_mock_server().await;
    let test = test_codex()
        .with_model("test-gpt-5.1-codex")
        .with_config(|config| {
            claude_tools_on(config);
            for feature in [
                Feature::CodexHooks,
                Feature::CodeMode,
                Feature::ExecutedToolCallMetadata,
            ] {
                config.features.enable(feature).expect("enable feature");
            }
        })
        .build_with_auto_env(&server)
        .await?;
    let (selections, _executor) = environments_with_pre_tool_use_hook(
        &test,
        HookEnvironment::Secondary,
        "^Bash$",
        json!({"permissionDecision": "deny", "permissionDecisionReason": "secondary hook"}),
    )
    .await?;
    let arguments =
        json!({"command": "echo harmless", "environment_id": selections[0].environment_id});
    // A nested `Bash` call returns its result text.
    let script = format!("text(await tools.Bash({arguments}));");
    let responses = mount_response_sequence(
        &server,
        vec![
            sse_response(sse(vec![
                ev_custom_tool_call("cell", "exec", &script),
                ev_completed("first"),
            ])),
            completed_turn_response("second"),
        ],
    )
    .await;
    test.submit_turn_with_environments("Run the command.", Some(selections))
        .await?;
    let requests = responses.requests();
    assert_eq!(requests.len(), 2);
    let output = requests[1].custom_tool_call_output("cell");
    assert!(output["output"].to_string().contains("harmless"));
    let calls = output["internal_chat_message_metadata_passthrough"]["executed_tool_calls"]
        .as_array()
        .context("recorded nested call")?;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["name"], "Bash");
    assert_eq!(
        calls[0]["arguments"]["_codex_executed_tool_call_truncated"]["max_bytes"],
        0
    );
    test.codex.shutdown_and_wait().await?;
    Ok(())
}
