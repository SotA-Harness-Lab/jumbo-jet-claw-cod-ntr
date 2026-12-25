// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: follow more of Claude Code's behaviour; take continue:false
// from tool hooks, a permission request's updatedPermissions and interrupt, and a PostToolUse
// hook's replacement output

#[derive(Debug, Clone)]
pub(crate) struct UniversalOutput {
    pub continue_processing: bool,
    pub stop_reason: Option<String>,
    pub suppress_output: bool,
    pub system_message: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct SessionStartOutput {
    pub universal: UniversalOutput,
    pub additional_context: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct PreToolUseOutput {
    pub universal: UniversalOutput,
    pub block_reason: Option<String>,
    pub additional_context: Option<String>,
    pub updated_input: Option<serde_json::Value>,
    /// What the hook decided about asking the user, short of blocking.
    pub permission: Option<crate::PreToolUsePermission>,
    pub invalid_reason: Option<String>,
}

/// Claude Code's reason for a block that gives none.
const DEFAULT_BLOCK_REASON: &str = "Blocked by hook";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PermissionRequestDecision {
    Allow,
    Deny { message: String },
}

#[derive(Debug, Clone)]
pub(crate) struct PermissionRequestOutput {
    pub universal: UniversalOutput,
    pub decision: Option<PermissionRequestDecision>,
    /// The `updatedPermissions` entries of an `allow`, as the hook wrote them.
    pub updated_permissions: Vec<serde_json::Value>,
    /// The `updatedInput` of an `allow`: the whole input the call is to run with.
    pub updated_input: Option<serde_json::Value>,
    /// `interrupt: true` beside a `deny`: the turn ends.
    pub interrupt: bool,
    pub invalid_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct PostToolUseOutput {
    pub universal: UniversalOutput,
    pub should_block: bool,
    pub reason: Option<String>,
    pub invalid_block_reason: Option<String>,
    pub additional_context: Option<String>,
    /// `updatedToolOutput`, which replaces any tool's output.
    pub updated_tool_output: Option<serde_json::Value>,
    /// `updatedMCPToolOutput`, which replaces an MCP tool's output only.
    pub updated_mcp_tool_output: Option<serde_json::Value>,
    pub invalid_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct UserPromptSubmitOutput {
    pub universal: UniversalOutput,
    pub should_block: bool,
    pub reason: Option<String>,
    pub invalid_block_reason: Option<String>,
    pub additional_context: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct StopOutput {
    pub universal: UniversalOutput,
    pub should_block: bool,
    pub reason: Option<String>,
    pub invalid_block_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct StatelessHookOutput {
    pub universal: UniversalOutput,
    pub invalid_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct InterruptOutput {
    pub system_message: Option<String>,
}

use crate::schema::BlockDecisionWire;
use crate::schema::HookUniversalOutputWire;
use crate::schema::InterruptCommandOutputWire;
use crate::schema::PermissionRequestBehaviorWire;
use crate::schema::PermissionRequestCommandOutputWire;
use crate::schema::PermissionRequestDecisionWire;
use crate::schema::PostCompactCommandOutputWire;
use crate::schema::PostToolUseCommandOutputWire;
use crate::schema::PreCompactCommandOutputWire;
use crate::schema::PreToolUseCommandOutputWire;
use crate::schema::PreToolUseDecisionWire;
use crate::schema::PreToolUsePermissionDecisionWire;
use crate::schema::SessionStartCommandOutputWire;
use crate::schema::StopCommandOutputWire;
use crate::schema::SubagentStartCommandOutputWire;
use crate::schema::SubagentStopCommandOutputWire;
use crate::schema::UserPromptSubmitCommandOutputWire;

pub(crate) fn parse_session_start(stdout: &str) -> Option<SessionStartOutput> {
    let wire: SessionStartCommandOutputWire = parse_json(stdout)?;
    Some(session_start_output(
        wire.universal,
        wire.hook_specific_output
            .and_then(|output| output.additional_context),
    ))
}

pub(crate) fn parse_subagent_start(stdout: &str) -> Option<SessionStartOutput> {
    let wire: SubagentStartCommandOutputWire = parse_json(stdout)?;
    Some(session_start_output(
        wire.universal,
        wire.hook_specific_output
            .and_then(|output| output.additional_context),
    ))
}

fn session_start_output(
    universal: HookUniversalOutputWire,
    additional_context: Option<String>,
) -> SessionStartOutput {
    SessionStartOutput {
        universal: UniversalOutput::from(universal),
        additional_context,
    }
}

pub(crate) fn parse_pre_tool_use(stdout: &str) -> Option<PreToolUseOutput> {
    let PreToolUseCommandOutputWire {
        universal: universal_wire,
        decision,
        reason,
        hook_specific_output,
    } = parse_json(stdout)?;
    let universal = UniversalOutput::from(universal_wire);
    let hook_specific_output = hook_specific_output.as_ref();
    let additional_context =
        hook_specific_output.and_then(|output| output.additional_context.clone());

    // As in Claude Code: the top-level `decision` first, then the more specific
    // `permissionDecision`, which wins; a block without a reason still blocks.
    let mut block_reason = None;
    let mut permission = None;
    match decision {
        Some(PreToolUseDecisionWire::Block) => {
            block_reason = Some(reason_or_default(reason.as_deref()));
        }
        Some(PreToolUseDecisionWire::Approve) => {
            permission = Some(crate::PreToolUsePermission::Allow)
        }
        None => {}
    }
    if let Some(output) = hook_specific_output
        && let Some(permission_decision) = &output.permission_decision
    {
        let specific_reason = output
            .permission_decision_reason
            .as_deref()
            .and_then(trimmed_reason);
        match permission_decision {
            PreToolUsePermissionDecisionWire::Deny => {
                permission = None;
                block_reason =
                    Some(specific_reason.unwrap_or_else(|| reason_or_default(reason.as_deref())));
            }
            PreToolUsePermissionDecisionWire::Ask => {
                block_reason = None;
                permission = Some(crate::PreToolUsePermission::Ask {
                    reason: specific_reason.or_else(|| reason.as_deref().and_then(trimmed_reason)),
                });
            }
            PreToolUsePermissionDecisionWire::Allow => {
                block_reason = None;
                permission = Some(crate::PreToolUsePermission::Allow);
            }
            PreToolUsePermissionDecisionWire::Defer => {
                block_reason = None;
                permission = Some(crate::PreToolUsePermission::Defer);
            }
        }
    }
    // `continue: false` does not block the call, as in Claude Code: the call goes as the
    // rest of the output says, and the turn ends after it.
    // Beside `defer` an `updatedInput` is ignored, as in Claude Code.
    let updated_input =
        if block_reason.is_none() && permission != Some(crate::PreToolUsePermission::Defer) {
            hook_specific_output.and_then(|output| output.updated_input.clone())
        } else {
            None
        };

    Some(PreToolUseOutput {
        universal,
        block_reason,
        additional_context,
        updated_input,
        permission,
        invalid_reason: None,
    })
}

pub(crate) fn parse_permission_request(stdout: &str) -> Option<PermissionRequestOutput> {
    let wire: PermissionRequestCommandOutputWire = parse_json(stdout)?;
    let universal = UniversalOutput::from(wire.universal);
    let hook_specific_output = wire.hook_specific_output.as_ref();
    let decision = hook_specific_output.and_then(|output| output.decision.as_ref());
    let invalid_reason = hook_specific_output.and_then(|output| {
        unsupported_permission_request_hook_specific_output(output.decision.as_ref())
    });
    let is_deny = decision
        .is_some_and(|decision| matches!(decision.behavior, PermissionRequestBehaviorWire::Deny));
    // `interrupt` is read beside a denial, `updatedPermissions` and `updatedInput` beside an
    // allow, as in Claude Code.
    let interrupt = is_deny && decision.is_some_and(|decision| decision.interrupt);
    let updated_input = match decision {
        Some(decision) if !is_deny && invalid_reason.is_none() => decision.updated_input.clone(),
        _ => None,
    };
    let updated_permissions = match decision {
        Some(decision) if !is_deny && invalid_reason.is_none() => decision
            .updated_permissions
            .as_ref()
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let decision = if invalid_reason.is_none() {
        decision.map(permission_request_decision)
    } else {
        // What Codex does not honour beside it does not undo a denial.
        decision
            .filter(|_| is_deny)
            .map(permission_request_decision)
    };

    Some(PermissionRequestOutput {
        universal,
        decision,
        updated_permissions,
        updated_input,
        interrupt,
        invalid_reason,
    })
}

pub(crate) fn parse_post_tool_use(stdout: &str) -> Option<PostToolUseOutput> {
    let wire: PostToolUseCommandOutputWire = parse_json(stdout)?;
    let universal = UniversalOutput::from(wire.universal);
    let invalid_reason = None;
    let should_block = matches!(wire.decision, Some(BlockDecisionWire::Block));
    let reason = should_block.then(|| reason_or_default(wire.reason.as_deref()));
    let invalid_block_reason = None;
    let (additional_context, updated_tool_output, updated_mcp_tool_output) =
        match wire.hook_specific_output {
            Some(output) => (
                output.additional_context,
                output.updated_tool_output,
                output.updated_mcp_tool_output,
            ),
            None => (None, None, None),
        };

    Some(PostToolUseOutput {
        universal,
        should_block,
        reason: reason.or(wire.reason),
        invalid_block_reason,
        additional_context,
        updated_tool_output,
        updated_mcp_tool_output,
        invalid_reason,
    })
}

pub(crate) fn parse_pre_compact(stdout: &str) -> Option<StatelessHookOutput> {
    let wire: PreCompactCommandOutputWire = parse_json(stdout)?;
    let universal = UniversalOutput::from(wire.universal);
    Some(StatelessHookOutput {
        universal,
        invalid_reason: None,
    })
}

pub(crate) fn parse_post_compact(stdout: &str) -> Option<StatelessHookOutput> {
    let wire: PostCompactCommandOutputWire = parse_json(stdout)?;
    let universal = UniversalOutput::from(wire.universal);
    Some(StatelessHookOutput {
        universal,
        invalid_reason: None,
    })
}

pub(crate) fn parse_interrupt(stdout: &str) -> Option<InterruptOutput> {
    let wire: InterruptCommandOutputWire = parse_json(stdout)?;
    Some(InterruptOutput {
        system_message: wire.system_message,
    })
}

pub(crate) fn parse_user_prompt_submit(stdout: &str) -> Option<UserPromptSubmitOutput> {
    // Inspect the flag before the universal wire type defaults an omitted continue to true.
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
    let explicitly_allowed = value
        .as_object()?
        .get("continue")
        .and_then(serde_json::Value::as_bool)
        == Some(true);
    let wire: UserPromptSubmitCommandOutputWire = serde_json::from_value(value).ok()?;
    let should_block = matches!(wire.decision, Some(BlockDecisionWire::Block));
    // As in Claude Code, a block without a reason still blocks, with the default reason.
    let reason = if should_block {
        Some(reason_or_default(wire.reason.as_deref()))
    } else {
        wire.reason
            .filter(|reason| explicitly_allowed && !reason.trim().is_empty())
    };
    let invalid_block_reason = None;
    let additional_context = wire
        .hook_specific_output
        .and_then(|output| output.additional_context);
    Some(UserPromptSubmitOutput {
        universal: UniversalOutput::from(wire.universal),
        should_block,
        reason,
        invalid_block_reason,
        additional_context,
    })
}

pub(crate) fn parse_stop(stdout: &str) -> Option<StopOutput> {
    let wire: StopCommandOutputWire = parse_json(stdout)?;
    Some(stop_output(wire.universal, wire.decision, wire.reason))
}

pub(crate) fn parse_subagent_stop(stdout: &str) -> Option<StopOutput> {
    let wire: SubagentStopCommandOutputWire = parse_json(stdout)?;
    Some(stop_output(wire.universal, wire.decision, wire.reason))
}

fn stop_output(
    universal: HookUniversalOutputWire,
    decision: Option<BlockDecisionWire>,
    reason: Option<String>,
) -> StopOutput {
    let should_block = matches!(decision, Some(BlockDecisionWire::Block));
    StopOutput {
        universal: UniversalOutput::from(universal),
        should_block,
        reason: if should_block {
            Some(reason_or_default(reason.as_deref()))
        } else {
            reason
        },
        invalid_block_reason: None,
    }
}

impl From<HookUniversalOutputWire> for UniversalOutput {
    fn from(value: HookUniversalOutputWire) -> Self {
        Self {
            continue_processing: value.r#continue,
            stop_reason: value.stop_reason,
            suppress_output: value.suppress_output,
            system_message: value.system_message,
        }
    }
}

fn parse_json<T>(stdout: &str) -> Option<T>
where
    T: for<'de> serde::Deserialize<'de>,
{
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    if !value.is_object() {
        return None;
    }
    serde_json::from_value(value).ok()
}

pub(crate) fn looks_like_json(stdout: &str) -> bool {
    let trimmed = stdout.trim_start();
    trimmed.starts_with('{') || trimmed.starts_with('[')
}

fn unsupported_permission_request_hook_specific_output(
    decision: Option<&PermissionRequestDecisionWire>,
) -> Option<String> {
    let decision = decision?;
    if decision
        .updated_input
        .as_ref()
        .is_some_and(|input| !input.is_object())
    {
        // The value takes the place of the whole input, which is an object.
        Some("PermissionRequest hook returned updatedInput that is not an object".to_string())
    } else if decision
        .updated_permissions
        .as_ref()
        .is_some_and(|updates| !updates.is_array())
    {
        Some("PermissionRequest hook returned updatedPermissions that is not an array".to_string())
    } else {
        None
    }
}

fn permission_request_decision(
    decision: &PermissionRequestDecisionWire,
) -> PermissionRequestDecision {
    match decision.behavior {
        PermissionRequestBehaviorWire::Allow => PermissionRequestDecision::Allow,
        PermissionRequestBehaviorWire::Deny => PermissionRequestDecision::Deny {
            message: decision
                .message
                .as_deref()
                .and_then(trimmed_reason)
                .unwrap_or_else(|| "PermissionRequest hook denied approval".to_string()),
        },
    }
}

fn reason_or_default(reason: Option<&str>) -> String {
    reason
        .and_then(trimmed_reason)
        .unwrap_or_else(|| DEFAULT_BLOCK_REASON.to_string())
}

fn trimmed_reason(reason: &str) -> Option<String> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::parse_permission_request;
    use super::parse_pre_tool_use;
    use super::parse_user_prompt_submit;

    #[test]
    fn structured_output_rejects_invalid_shapes_and_types() {
        for stdout in [
            "[]",
            r#"{"systemMessage":123}"#,
            r#"{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":123}}"#,
            r#"{"hookSpecificOutput":{"additionalContext":"missing event name"}}"#,
            "{",
        ] {
            assert!(
                parse_user_prompt_submit(stdout).is_none(),
                "invalid structured output should fail: {stdout}",
            );
        }
    }

    #[test]
    fn permission_request_reads_updated_input_beside_an_allow() {
        let output = |behavior: &str, updated_input: serde_json::Value| {
            parse_permission_request(
                &json!({
                    "continue": true,
                    "hookSpecificOutput": {
                        "hookEventName": "PermissionRequest",
                        "decision": {
                            "behavior": behavior,
                            "updatedInput": updated_input
                        }
                    }
                })
                .to_string(),
            )
            .expect("permission request hook output should parse")
        };

        let allowed = output("allow", json!({"command": "npm run lint"}));
        assert_eq!(
            (
                allowed.decision,
                allowed.updated_input,
                allowed.invalid_reason
            ),
            (
                Some(super::PermissionRequestDecision::Allow),
                Some(json!({"command": "npm run lint"})),
                None
            )
        );

        // It is read beside an allow only.
        let denied = output("deny", json!({"command": "npm run lint"}));
        assert!(matches!(
            denied.decision,
            Some(super::PermissionRequestDecision::Deny { .. })
        ));
        assert_eq!(denied.updated_input, None);

        let malformed = output("allow", json!("npm run lint"));
        assert_eq!(malformed.decision, None);
        assert_eq!(malformed.updated_input, None);
        assert_eq!(
            malformed.invalid_reason,
            Some("PermissionRequest hook returned updatedInput that is not an object".to_string())
        );
    }

    #[test]
    fn permission_request_reads_updated_permissions_beside_an_allow() {
        let entry = json!({
            "type": "addRules",
            "rules": [{"toolName": "Bash", "ruleContent": "npm test"}],
            "behavior": "allow",
            "destination": "session"
        });
        let parsed = parse_permission_request(
            &json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": {"behavior": "allow", "updatedPermissions": [entry]}
                }
            })
            .to_string(),
        )
        .expect("permission request hook output should parse");
        assert_eq!(
            (
                parsed.decision,
                parsed.updated_permissions,
                parsed.invalid_reason
            ),
            (
                Some(super::PermissionRequestDecision::Allow),
                vec![entry.clone()],
                None
            )
        );

        let denied = parse_permission_request(
            &json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": {"behavior": "deny", "updatedPermissions": [entry]}
                }
            })
            .to_string(),
        )
        .expect("permission request hook output should parse");
        assert_eq!(denied.updated_permissions, Vec::<serde_json::Value>::new());

        let not_a_list = parse_permission_request(
            &json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": {"behavior": "allow", "updatedPermissions": {}}
                }
            })
            .to_string(),
        )
        .expect("permission request hook output should parse");
        assert_eq!(
            (not_a_list.decision, not_a_list.invalid_reason),
            (
                None,
                Some(
                    "PermissionRequest hook returned updatedPermissions that is not an array"
                        .to_string()
                )
            )
        );
    }

    #[test]
    fn permission_request_reads_interrupt_beside_a_denial_only() {
        let interrupt = |behavior: &str| {
            parse_permission_request(
                &json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PermissionRequest",
                        "decision": {"behavior": behavior, "interrupt": true}
                    }
                })
                .to_string(),
            )
            .expect("permission request hook output should parse")
        };
        let denied = interrupt("deny");
        assert_eq!((denied.interrupt, denied.invalid_reason), (true, None));
        let allowed = interrupt("allow");
        assert_eq!(
            (allowed.interrupt, allowed.decision),
            (false, Some(super::PermissionRequestDecision::Allow))
        );
    }

    #[test]
    fn a_pre_tool_use_decision_stands_beside_continue_false() {
        for output in [
            json!({
                "continue": false,
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": "no secrets"
                }
            }),
            json!({"continue": false, "decision": "block", "reason": "no secrets"}),
        ] {
            let parsed = parse_pre_tool_use(&output.to_string()).expect("output should parse");
            assert_eq!(
                (
                    parsed.block_reason,
                    parsed.invalid_reason,
                    parsed.universal.continue_processing
                ),
                (Some("no secrets".to_string()), None, false),
                "{output}"
            );
        }

        let allowed = parse_pre_tool_use(
            &json!({
                "continue": false,
                "stopReason": "done",
                "hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "allow"}
            })
            .to_string(),
        )
        .expect("output should parse");
        assert_eq!(
            (
                allowed.block_reason,
                allowed.permission,
                allowed.universal.stop_reason
            ),
            (
                None,
                Some(crate::PreToolUsePermission::Allow),
                Some("done".to_string())
            )
        );
    }

    #[test]
    fn post_tool_use_reads_both_replacement_outputs() {
        let parsed = super::parse_post_tool_use(
            &json!({
                "hookSpecificOutput": {
                    "hookEventName": "PostToolUse",
                    "updatedToolOutput": {"stdout": "[redacted]"},
                    "updatedMCPToolOutput": [{"type": "text", "text": "[redacted]"}]
                }
            })
            .to_string(),
        )
        .expect("output should parse");
        assert_eq!(
            (
                parsed.updated_tool_output,
                parsed.updated_mcp_tool_output,
                parsed.invalid_reason
            ),
            (
                Some(json!({"stdout": "[redacted]"})),
                Some(json!([{"type": "text", "text": "[redacted]"}])),
                None
            )
        );
    }

    #[test]
    fn a_permission_request_denial_stands_beside_interrupt() {
        let parsed = parse_permission_request(
            &json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": {"behavior": "deny", "message": "no", "interrupt": true}
                }
            })
            .to_string(),
        )
        .expect("permission request hook output should parse");

        assert_eq!(
            parsed.decision,
            Some(super::PermissionRequestDecision::Deny {
                message: "no".to_string()
            })
        );
    }
}
