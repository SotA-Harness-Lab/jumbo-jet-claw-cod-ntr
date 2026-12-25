// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: honour the if condition of Claude Code's hooks;
// follow more of Claude Code's behaviour; do not deny on exit code 2; take updatedPermissions,
// interrupt and continue:false; take updatedInput

//! Permission-request hook execution.
//!
//! This event runs in the approval path, before guardian or user approval UI is
//! shown. Unlike `pre_tool_use`, handlers do not block by stopping execution
//! outright; instead they can return a concrete allow/deny decision, an allow
//! with the input the call is to run with in place of its own, or decline to
//! decide and let the normal approval flow continue.
//!
//! The event also mirrors the rest of the hook system's lifecycle:
//!
//! 1. Preview matching handlers so the UI can render pending hook rows.
//! 2. Execute every matching handler in precedence order.
//! 3. Parse each handler into transcript-visible output plus an optional
//!    decision.
//! 4. Fold the decisions conservatively: any deny wins, otherwise the last
//!    allow wins, otherwise there is no hook verdict.
use std::path::PathBuf;

use super::common;
use crate::engine::ClaudeHooksEngine;
use crate::engine::ConfiguredHandler;
use crate::engine::HandlerRunResult;
use crate::engine::dispatcher;
use crate::engine::output_parser;
use crate::schema::PermissionRequestCommandInput;
use crate::schema::SubagentCommandInputFields;
use codex_protocol::ThreadId;
use codex_protocol::protocol::HookCompletedEvent;
use codex_protocol::protocol::HookEventName;
use codex_protocol::protocol::HookOutputEntry;
use codex_protocol::protocol::HookOutputEntryKind;
use codex_protocol::protocol::HookRunStatus;
use codex_protocol::protocol::HookRunSummary;
use codex_utils_path_uri::PathUri;
use serde_json::Value;

/// The reason a hook that ended the turn with `continue: false` gives when it names none.
const EXECUTION_STOPPED: &str =
    codex_prompt_texts::text!("hooks/events/permission_request/execution_stopped.md");

#[derive(Debug, Clone)]
pub struct PermissionRequestRequest {
    pub session_id: ThreadId,
    pub turn_id: String,
    pub subagent: Option<common::SubagentHookContext>,
    pub cwd: PathBuf,
    /// Local approval action cwd for hook stdin. Remote commands leave this unset
    /// to retain the host cwd. The hook process still runs in `cwd`.
    pub tool_cwd: Option<PathUri>,
    pub transcript_path: Option<PathBuf>,
    pub model: String,
    pub permission_mode: String,
    pub tool_name: String,
    pub matcher_aliases: Vec<String>,
    pub run_id_suffix: String,
    pub tool_input: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionRequestDecision {
    Allow,
    Deny { message: String },
}

#[derive(Debug)]
pub struct PermissionRequestOutcome {
    pub hook_events: Vec<HookCompletedEvent>,
    pub decision: Option<PermissionRequestDecision>,
    /// The `updatedPermissions` entries of the hooks that allowed the request, in their
    /// order, when the request is allowed; Claude Code's permission update entries, as the
    /// hooks wrote them.
    pub updated_permissions: Vec<Value>,
    /// The `updatedInput` of the allow that decided, when the request is allowed: the
    /// whole input the call is to run with. Of several allows with one, the last counts,
    /// as the last allow does.
    pub updated_input: Option<Value>,
    /// Set when a hook asked for the turn to end (`continue: false`, or `interrupt` beside a
    /// denial): the message for the user and model.
    pub stop_reason: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct PermissionRequestHandlerData {
    decision: Option<PermissionRequestDecision>,
    updated_permissions: Vec<Value>,
    updated_input: Option<Value>,
}

pub(crate) fn preview(
    handlers: &[ConfiguredHandler],
    request: &PermissionRequestRequest,
) -> Vec<HookRunSummary> {
    let matcher_inputs = common::matcher_inputs(&request.tool_name, &request.matcher_aliases);
    dispatcher::select_handlers_for_tool(
        handlers,
        HookEventName::PermissionRequest,
        &matcher_inputs,
        &request.tool_input,
        request.cwd.as_path(),
    )
    .into_iter()
    .map(|handler| {
        common::hook_run_for_tool_use(
            dispatcher::running_summary(&handler),
            &request.run_id_suffix,
        )
    })
    .collect()
}

pub(crate) async fn run(
    engine: &ClaudeHooksEngine,
    request: PermissionRequestRequest,
) -> PermissionRequestOutcome {
    let matcher_inputs = common::matcher_inputs(&request.tool_name, &request.matcher_aliases);
    let matched = dispatcher::select_handlers_for_tool(
        &engine.handlers,
        HookEventName::PermissionRequest,
        &matcher_inputs,
        &request.tool_input,
        request.cwd.as_path(),
    );
    if matched.is_empty() {
        return PermissionRequestOutcome {
            hook_events: Vec::new(),
            decision: None,
            updated_permissions: Vec::new(),
            updated_input: None,
            stop_reason: None,
        };
    }

    let input = match serde_json::to_value(build_command_input(&request)) {
        Ok(input) => input,
        Err(error) => {
            let decision = matched
                .iter()
                .find_map(ConfiguredHandler::failure_block_reason)
                .map(|message| PermissionRequestDecision::Deny { message });
            let hook_events = common::serialization_failure_hook_events_for_tool_use(
                matched,
                Some(request.turn_id.clone()),
                format!("failed to serialize permission request hook input: {error}"),
                &request.run_id_suffix,
            );
            return PermissionRequestOutcome {
                hook_events,
                decision,
                updated_permissions: Vec::new(),
                updated_input: None,
                stop_reason: None,
            };
        }
    };

    let results = dispatcher::execute_handlers(
        engine,
        matched,
        &input,
        request.cwd.as_path(),
        Some(request.turn_id.clone()),
        parse_completed,
    )
    .await;

    // Preserve the most specific matching allow, but treat any deny as final so
    // broader policy layers cannot accidentally overrule a more specific block.
    let decision = resolve_permission_request_decision(
        results
            .iter()
            .filter_map(|result| result.data.decision.as_ref()),
    );

    let updated_permissions = if decision == Some(PermissionRequestDecision::Allow) {
        results
            .iter()
            .flat_map(|result| result.data.updated_permissions.iter().cloned())
            .collect()
    } else {
        Vec::new()
    };
    let updated_input = if decision == Some(PermissionRequestDecision::Allow) {
        results
            .iter()
            .rev()
            .find_map(|result| result.data.updated_input.clone())
    } else {
        None
    };
    let hook_events = results
        .into_iter()
        .map(|result| common::hook_completed_for_tool_use(result.completed, &request.run_id_suffix))
        .collect::<Vec<_>>();
    let stop_reason = common::turn_stop_reason(&hook_events);
    PermissionRequestOutcome {
        hook_events,
        decision,
        updated_permissions,
        updated_input,
        stop_reason,
    }
}

/// Resolve matching hook decisions conservatively: any deny wins immediately;
/// otherwise keep the highest-precedence allow so more specific handlers
/// override broader ones.
fn resolve_permission_request_decision<'a>(
    decisions: impl IntoIterator<Item = &'a PermissionRequestDecision>,
) -> Option<PermissionRequestDecision> {
    let mut resolved_allow = None;
    for decision in decisions {
        match decision {
            PermissionRequestDecision::Allow => {
                resolved_allow = Some(PermissionRequestDecision::Allow);
            }
            PermissionRequestDecision::Deny { message } => {
                return Some(PermissionRequestDecision::Deny {
                    message: message.clone(),
                });
            }
        }
    }
    resolved_allow
}

fn build_command_input(request: &PermissionRequestRequest) -> PermissionRequestCommandInput {
    let subagent = SubagentCommandInputFields::from(request.subagent.as_ref());
    PermissionRequestCommandInput {
        session_id: request.session_id.to_string(),
        turn_id: request.turn_id.clone(),
        agent_id: subagent.agent_id,
        agent_type: subagent.agent_type,
        transcript_path: crate::schema::NullableString::from_path(request.transcript_path.clone()),
        cwd: common::command_input_cwd(request.cwd.as_ref(), request.tool_cwd.as_ref()),
        hook_event_name: "PermissionRequest".to_string(),
        model: request.model.clone(),
        permission_mode: request.permission_mode.clone(),
        tool_name: request.tool_name.clone(),
        tool_input: request.tool_input.clone(),
        permission_suggestions: Vec::new(),
    }
}

fn parse_completed(
    handler: &ConfiguredHandler,
    run_result: HandlerRunResult,
    turn_id: Option<String>,
) -> dispatcher::ParsedHandler<PermissionRequestHandlerData> {
    let mut entries = Vec::new();
    let mut status = HookRunStatus::Completed;
    let mut decision = None;
    let mut updated_permissions = Vec::new();
    let mut updated_input = None;

    match run_result.error.as_deref() {
        Some(error) => {
            status = HookRunStatus::Failed;
            entries.push(HookOutputEntry {
                kind: HookOutputEntryKind::Error,
                text: error.to_string(),
            });
        }
        None => match run_result.exit_code {
            Some(0) => {
                let trimmed_stdout = run_result.stdout.trim();
                if trimmed_stdout.is_empty() {
                } else if let Some(parsed) =
                    output_parser::parse_permission_request(&run_result.stdout)
                {
                    if let Some(system_message) = parsed.universal.system_message {
                        entries.push(HookOutputEntry {
                            kind: HookOutputEntryKind::Warning,
                            text: system_message,
                        });
                    }
                    if handler.can_apply_control_effects() {
                        if let Some(invalid_reason) = parsed.invalid_reason {
                            if let Some(output_parser::PermissionRequestDecision::Deny {
                                message,
                            }) = parsed.decision
                            {
                                // A denial stands even beside output Codex does not honour.
                                entries.push(HookOutputEntry {
                                    kind: HookOutputEntryKind::Warning,
                                    text: invalid_reason,
                                });
                                status = HookRunStatus::Blocked;
                                entries.push(HookOutputEntry {
                                    kind: HookOutputEntryKind::Feedback,
                                    text: message.clone(),
                                });
                                decision = Some(PermissionRequestDecision::Deny { message });
                            } else {
                                status = HookRunStatus::Failed;
                                entries.push(HookOutputEntry {
                                    kind: HookOutputEntryKind::Error,
                                    text: invalid_reason,
                                });
                            }
                        } else if let Some(parsed_decision) = parsed.decision {
                            match parsed_decision {
                                output_parser::PermissionRequestDecision::Allow => {
                                    // Environment authority may restrict the controller's policy, never grant it.
                                    if !matches!(
                                        handler.source_path,
                                        crate::engine::HandlerSourcePath::Environment { .. }
                                    ) {
                                        decision = Some(PermissionRequestDecision::Allow);
                                        updated_permissions = parsed.updated_permissions;
                                        updated_input = parsed.updated_input;
                                    }
                                }
                                output_parser::PermissionRequestDecision::Deny { message } => {
                                    status = HookRunStatus::Blocked;
                                    entries.push(HookOutputEntry {
                                        kind: HookOutputEntryKind::Feedback,
                                        text: message.clone(),
                                    });
                                    decision = Some(PermissionRequestDecision::Deny { message });
                                }
                            }
                        }
                        let stop = if !parsed.universal.continue_processing {
                            Some(
                                parsed
                                    .universal
                                    .stop_reason
                                    .as_deref()
                                    .and_then(common::trimmed_non_empty)
                                    .unwrap_or_else(|| EXECUTION_STOPPED.to_string()),
                            )
                        } else {
                            match &decision {
                                Some(PermissionRequestDecision::Deny { message })
                                    if parsed.interrupt =>
                                {
                                    Some(message.clone())
                                }
                                _ => None,
                            }
                        };
                        if let Some(text) = stop {
                            if status == HookRunStatus::Completed {
                                status = HookRunStatus::Stopped;
                            }
                            entries.push(HookOutputEntry {
                                kind: HookOutputEntryKind::Stop,
                                text,
                            });
                        }
                    }
                } else if output_parser::looks_like_json(&run_result.stdout) {
                    status = HookRunStatus::Failed;
                    entries.push(HookOutputEntry {
                        kind: HookOutputEntryKind::Error,
                        text: "hook returned invalid permission-request JSON output".to_string(),
                    });
                }
            }
            Some(2) => {
                // As in Claude Code, exit code 2 does not deny a permission request: the
                // approval goes on as if the hook had not decided.
                status = HookRunStatus::Failed;
                entries.push(HookOutputEntry {
                    kind: HookOutputEntryKind::Error,
                    text: format!(
                        "{}; exit code 2 does not deny a permission request, return a deny decision instead",
                        common::exit_code_error(2, &run_result.stderr)
                    ),
                });
            }
            Some(exit_code) => {
                status = HookRunStatus::Failed;
                entries.push(HookOutputEntry {
                    kind: HookOutputEntryKind::Error,
                    text: common::exit_code_error(exit_code, &run_result.stderr),
                });
            }
            None => {
                status = HookRunStatus::Failed;
                entries.push(HookOutputEntry {
                    kind: HookOutputEntryKind::Error,
                    text: "hook exited without a status code".to_string(),
                });
            }
        },
    }

    if let Some(message) = common::apply_failure_policy(handler, &mut status, &mut entries) {
        decision = Some(PermissionRequestDecision::Deny { message });
    }

    let completed = HookCompletedEvent {
        turn_id,
        run: dispatcher::completed_summary(handler, &run_result, status, entries),
    };

    dispatcher::ParsedHandler {
        completed,
        data: PermissionRequestHandlerData {
            decision,
            updated_permissions,
            updated_input,
        },
        completion_order: 0,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use codex_protocol::protocol::HookEventName;
    use codex_protocol::protocol::HookOutputEntry;
    use codex_protocol::protocol::HookOutputEntryKind;
    use codex_protocol::protocol::HookRunStatus;
    use codex_utils_absolute_path::test_support::PathBufExt;
    use codex_utils_absolute_path::test_support::test_path_buf;

    use super::PermissionRequestDecision;
    use super::resolve_permission_request_decision;
    use crate::engine::ConfiguredHandler;
    use crate::engine::HandlerRunResult;

    #[test]
    fn command_input_uses_approval_cwd_path_convention() {
        let mut request = super::PermissionRequestRequest {
            session_id: codex_protocol::ThreadId::new(),
            turn_id: "turn-1".into(),
            subagent: None,
            cwd: codex_utils_absolute_path::test_support::test_path_buf("/local"),
            tool_cwd: None,
            transcript_path: None,
            model: "test".into(),
            permission_mode: "default".into(),
            tool_name: "Bash".into(),
            matcher_aliases: Vec::new(),
            run_id_suffix: "call-cwd".into(),
            tool_input: serde_json::json!({"command": "pwd"}),
        };
        let original: serde_json::Value =
            serde_json::to_value(super::build_command_input(&request)).unwrap();
        for (uri, expected) in [
            ("file:///repo-B", "/repo-B"),
            ("file:///C:/repo-B", r"C:\repo-B"),
        ] {
            request.tool_cwd = Some(codex_utils_path_uri::PathUri::parse(uri).unwrap());
            let actual: serde_json::Value =
                serde_json::to_value(super::build_command_input(&request)).unwrap();
            let mut expected_input = original.clone();
            expected_input["cwd"] = serde_json::json!(expected);
            assert_eq!(actual, expected_input);
        }
    }

    #[test]
    fn permission_request_deny_overrides_earlier_allow() {
        let decisions = [
            PermissionRequestDecision::Allow,
            PermissionRequestDecision::Deny {
                message: "repo deny".to_string(),
            },
        ];

        assert_eq!(
            resolve_permission_request_decision(decisions.iter()),
            Some(PermissionRequestDecision::Deny {
                message: "repo deny".to_string(),
            })
        );
    }

    #[test]
    fn permission_request_returns_allow_when_no_handler_denies() {
        let decisions = [
            PermissionRequestDecision::Allow,
            PermissionRequestDecision::Allow,
        ];

        assert_eq!(
            resolve_permission_request_decision(decisions.iter()),
            Some(PermissionRequestDecision::Allow)
        );
    }

    #[test]
    fn permission_request_returns_none_when_no_handler_decides() {
        let decisions = Vec::<PermissionRequestDecision>::new();

        assert_eq!(resolve_permission_request_decision(decisions.iter()), None);
    }

    #[test]
    fn exit_code_2_does_not_deny_the_request() {
        let parsed = super::parse_completed(
            &handler(),
            run_result(Some(2), "", "not on my watch\n"),
            Some("turn-1".to_string()),
        );

        assert_eq!(parsed.data.decision, None);
        assert_eq!(parsed.completed.run.status, HookRunStatus::Failed);
        assert_eq!(
            parsed.completed.run.entries,
            vec![HookOutputEntry {
                kind: HookOutputEntryKind::Error,
                text: "hook exited with code 2: not on my watch; exit code 2 does not deny a \
                       permission request, return a deny decision instead"
                    .to_string(),
            }]
        );
    }

    #[test]
    fn an_allow_carries_its_permission_updates() {
        let parsed = super::parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow","updatedPermissions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"npm test"}],"behavior":"allow","destination":"session"}]}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(parsed.data.decision, Some(PermissionRequestDecision::Allow));
        assert_eq!(
            parsed.data.updated_permissions,
            vec![serde_json::json!({
                "type": "addRules",
                "rules": [{"toolName": "Bash", "ruleContent": "npm test"}],
                "behavior": "allow",
                "destination": "session"
            })]
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);
    }

    #[test]
    fn an_allow_carries_its_updated_input() {
        let parsed = super::parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow","updatedInput":{"command":"npm run lint"}}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(parsed.data.decision, Some(PermissionRequestDecision::Allow));
        assert_eq!(
            parsed.data.updated_input,
            Some(serde_json::json!({"command": "npm run lint"}))
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);

        // An input that is no object sets the hook's decision aside, and the user is asked.
        let malformed = super::parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow","updatedInput":"npm run lint"}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );
        assert_eq!(malformed.data.decision, None);
        assert_eq!(malformed.data.updated_input, None);
        assert_eq!(malformed.completed.run.status, HookRunStatus::Failed);
    }

    #[test]
    fn interrupt_beside_a_denial_asks_for_the_turn_to_end() {
        let parsed = super::parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"not here","interrupt":true}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data.decision,
            Some(PermissionRequestDecision::Deny {
                message: "not here".to_string(),
            })
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
        assert_eq!(
            crate::events::common::turn_stop_reason(&[parsed.completed]),
            Some("not here".to_string())
        );

        let stopped = super::parse_completed(
            &handler(),
            run_result(Some(0), r#"{"continue":false,"stopReason":"enough"}"#, ""),
            Some("turn-1".to_string()),
        );
        assert_eq!(stopped.data.decision, None);
        assert_eq!(stopped.completed.run.status, HookRunStatus::Stopped);
        assert_eq!(
            stopped.completed.run.entries,
            vec![HookOutputEntry {
                kind: HookOutputEntryKind::Stop,
                text: "enough".to_string(),
            }]
        );
    }

    #[test]
    fn a_deny_decision_still_denies_the_request() {
        let parsed = super::parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"no"}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data.decision,
            Some(PermissionRequestDecision::Deny {
                message: "no".to_string(),
            })
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
    }

    fn handler() -> ConfiguredHandler {
        ConfiguredHandler {
            builtin: false,
            plugin_trust: None,
            event_name: HookEventName::PermissionRequest,
            matcher: None,
            timeout_sec: 600,
            status_message: None,
            on_failure: Default::default(),
            include_workspace_roots: false,
            additional_context_limit: Default::default(),
            source_path: test_path_buf("/tmp/hooks.json").abs().into(),
            source: codex_protocol::protocol::HookSource::User,
            display_order: 0,
            kind: crate::engine::ConfiguredHandlerKind::Command {
                command: "echo hook".to_string(),
                r#async: false,
                posix_sh: false,
                env: std::collections::HashMap::new(),
            },
            options: Default::default(),
        }
    }

    fn run_result(exit_code: Option<i32>, stdout: &str, stderr: &str) -> HandlerRunResult {
        HandlerRunResult {
            encrypted_context: Vec::new(),
            structured_content: None,
            context_metadata: codex_protocol::models::ContentItemMetadata::harness(),
            started_at: 1,
            completed_at: 2,
            duration_ms: 1,
            exit_code,
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
            error: None,
        }
    }
}
