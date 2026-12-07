// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: read the sandbox request of a Bash call

//! Selects tool calls for classification using the resolved model policy.

use codex_extension_api::ToolPayload;
use codex_protocol::ToolName;
use codex_protocol::claude_tools::ShellSandboxRequest;
use codex_protocol::claude_tools::shell_sandbox_request;
use codex_protocol::config_types::ApprovalsReviewer;
use codex_protocol::openai_models::GuardianModelPolicy;
use codex_protocol::openai_models::GuardianReviewMode::Adaptive;
use codex_protocol::openai_models::GuardianScope;

/// Full Access can require inspecting selected environments; evaluate it only for Auto Review.
pub(super) fn background_scoring_allowed(
    reviewer: ApprovalsReviewer,
    full_access: impl FnOnce() -> bool,
) -> bool {
    reviewer == ApprovalsReviewer::AutoReview && !full_access()
}

pub(super) fn scores_tool(
    policy: &GuardianModelPolicy,
    tool: &ToolName,
    payload: &ToolPayload,
    scope: Option<GuardianScope>,
) -> bool {
    if scope.map_or(policy.other_tools, |scope| policy.review_mode(scope)) != Adaptive {
        return false;
    }
    if policy.sandboxed_exec_commands.unwrap_or(/*default*/ true) {
        return true;
    }
    // A command that stays in the sandbox is left out; the call says so in its own
    // arguments, `Bash`'s or `exec_command`'s.
    let arguments = match payload {
        ToolPayload::Function { arguments } => serde_json::from_str(arguments).ok(),
        _ => None,
    }
    .unwrap_or(serde_json::Value::Null);
    !matches!(
        shell_sandbox_request(tool, &arguments),
        Some(ShellSandboxRequest::Sandboxed | ShellSandboxRequest::AdditionalPermissions)
    )
}
