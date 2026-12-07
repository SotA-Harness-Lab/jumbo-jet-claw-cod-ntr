// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::skip_if_no_network;
use pretty_assertions::assert_eq;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_tool_mode_selector_overrides_feature_flags() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let mut direct_model = remote_model("test-tool-mode-direct");
    direct_model.tool_mode = Some(ToolMode::Direct);
    let direct_body = response_body_for_remote_model(direct_model, |config| {
        claude_tools_on(config);
        config
            .features
            .enable(Feature::CodeModeOnly)
            .expect("test config should allow feature update");
    })
    .await?;
    let direct_tools = tool_names(&direct_body);
    assert!(
        direct_tools
            .iter()
            .all(|name| name != codex_code_mode::PUBLIC_TOOL_NAME
                && name != codex_code_mode::WAIT_TOOL_NAME),
        "direct mode should override enabled code mode flags: {direct_tools:?}"
    );

    let mut code_mode_only_model = remote_model("test-tool-mode-code-mode-only");
    code_mode_only_model.tool_mode = Some(ToolMode::CodeModeOnly);
    code_mode_only_model.input_modalities = vec![InputModality::Text, InputModality::Image];
    let code_mode_only_body =
        response_body_for_remote_model(code_mode_only_model, claude_tools_on).await?;
    assert_eq!(
        tool_names(&code_mode_only_body),
        vec![
            // Code-mode entrypoints.
            codex_code_mode::PUBLIC_TOOL_NAME.to_string(),
            codex_code_mode::WAIT_TOOL_NAME.to_string(),
            // The question tool is offered to the model directly, not inside code mode.
            "AskUserQuestion".to_string(),
            // Hosted Responses tool.
            "web_search".to_string(),
        ]
    );

    let unsupported_model = remote_model("test-tool-mode-unsupported");
    let unsupported_response = response_for_remote_model(unsupported_model, |config| {
        claude_tools_on(config);
        config
            .features
            .enable(Feature::CodeModeOnly)
            .expect("test config should allow feature update");
    })
    .await?;
    assert!(
        tool_names(&unsupported_response.body)
            .iter()
            .any(|name| name == codex_code_mode::PUBLIC_TOOL_NAME)
    );
    assert_eq!(
        unsupported_response
            .warnings
            .iter()
            .filter(|warning| warning.contains(UNSUPPORTED_CODE_MODE_WARNING))
            .count(),
        1
    );

    Ok(())
}
