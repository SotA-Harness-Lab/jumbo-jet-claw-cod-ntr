// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: honour the if condition of Claude Code's hooks; let a hook
// allow a call or ask about it; let a hook end the turn after the call; read a hook's defer

use std::path::PathBuf;

use codex_protocol::ThreadId;
use codex_protocol::protocol::HookCompletedEvent;
use codex_protocol::protocol::HookEventName;
use codex_protocol::protocol::HookOutputEntry;
use codex_protocol::protocol::HookOutputEntryKind;
use codex_protocol::protocol::HookRunStatus;
use codex_protocol::protocol::HookRunSummary;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathUri;
use serde_json::Value;

use super::common;
use crate::engine::ClaudeHooksEngine;
use crate::engine::ConfiguredHandler;
use crate::engine::HandlerRunResult;
use crate::engine::dispatcher;
use crate::engine::judge_runner;
use crate::engine::output_parser;
use crate::output_spill::AdditionalContext;
use crate::schema::PreToolUseCommandInput;
use crate::schema::SubagentCommandInputFields;

/// The reason a hook that ended the turn with `continue: false` gives when it names none.
const EXECUTION_STOPPED: &str =
    codex_prompt_texts::text!("hooks/events/pre_tool_use/execution_stopped.md");

#[derive(Debug, Clone)]
pub struct PreToolUseRequest {
    pub session_id: ThreadId,
    pub turn_id: String,
    pub subagent: Option<common::SubagentHookContext>,
    pub cwd: AbsolutePathBuf,
    /// Local tool cwd for hook stdin. Remote commands leave this unset to retain
    /// the host cwd. The hook process still runs in `cwd`.
    pub tool_cwd: Option<PathUri>,
    pub tool_target_is_remote: Option<bool>,
    pub transcript_path: Option<PathBuf>,
    pub model: String,
    pub permission_mode: String,
    pub tool_name: String,
    pub matcher_aliases: Vec<String>,
    pub tool_use_id: String,
    pub parent_tool_use_id: Option<String>,
    pub tool_input: Value,
    pub review_only: bool,
}

#[derive(Debug)]
pub struct PreToolUseOutcome {
    pub hook_events: Vec<HookCompletedEvent>,
    pub should_block: bool,
    pub block_reason: Option<String>,
    pub additional_contexts: Vec<crate::HookContext>,
    pub updated_input: Option<Value>,
    /// What the hooks decided about asking the user, when none blocked: ask wins over
    /// allow, as in Claude Code.
    pub permission: Option<PreToolUsePermission>,
    /// Set when a hook asked for the turn to end once the call is done (`continue: false`,
    /// or a `prompt` hook whose condition was not met): the message for the user and model.
    pub stop_reason: Option<String>,
}

/// A `PreToolUse` hook's `permissionDecision` short of a denial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreToolUsePermission {
    /// `allow` (or the legacy `decision: "approve"`): the call runs without asking.
    Allow,
    /// `ask`: the user is asked about the call, with the hook's reason.
    Ask { reason: Option<String> },
    /// `defer`: the hook leaves the call to whoever runs the program. Nothing holds a call
    /// for a later run here, so the call goes through the permission flow as it would
    /// without the hook, as in an interactive session of Claude Code; an `allow` or `ask`
    /// of another hook does not stand beside it.
    Defer,
}

/// The decision that stands when several hooks gave one for a call no hook denied: Claude
/// Code's order, `defer` before `ask` before `allow`, and the first hook's among equals.
fn strongest_permission(permissions: &[PreToolUsePermission]) -> Option<PreToolUsePermission> {
    permissions
        .iter()
        .find(|permission| matches!(permission, PreToolUsePermission::Defer))
        .or_else(|| {
            permissions
                .iter()
                .find(|permission| matches!(permission, PreToolUsePermission::Ask { .. }))
        })
        .or_else(|| permissions.first())
        .cloned()
}

#[derive(Debug, Default, PartialEq, Eq)]
struct PreToolUseHandlerData {
    should_block: bool,
    block_reason: Option<String>,
    additional_contexts_for_model: Vec<AdditionalContext>,
    updated_input: Option<Value>,
    permission: Option<PreToolUsePermission>,
}

/// The handlers for the call: those whose matcher meets the tool and whose `if` condition,
/// when they have one, covers the call.
fn select_handlers(
    handlers: &[ConfiguredHandler],
    request: &PreToolUseRequest,
) -> Vec<ConfiguredHandler> {
    let matcher_inputs = common::matcher_inputs(&request.tool_name, &request.matcher_aliases);
    dispatcher::select_handlers_for_tool(
        handlers,
        HookEventName::PreToolUse,
        &matcher_inputs,
        &request.tool_input,
        request.cwd.as_path(),
    )
    .into_iter()
    .filter(|handler| !request.review_only || handler.can_apply_control_effects())
    .collect()
}

pub(crate) fn preview(
    handlers: &[ConfiguredHandler],
    request: &PreToolUseRequest,
) -> Vec<HookRunSummary> {
    select_handlers(handlers, request)
        .into_iter()
        .map(|handler| {
            common::hook_run_for_tool_use(
                dispatcher::running_summary(&handler),
                &request.tool_use_id,
            )
        })
        .collect()
}

pub(crate) async fn run(
    engine: &ClaudeHooksEngine,
    request: PreToolUseRequest,
) -> PreToolUseOutcome {
    let matched = select_handlers(&engine.handlers, &request);
    if matched.is_empty() {
        return PreToolUseOutcome {
            hook_events: Vec::new(),
            should_block: false,
            block_reason: None,
            additional_contexts: Vec::new(),
            updated_input: None,
            permission: None,
            stop_reason: None,
        };
    }

    let input = match command_input(&request) {
        Ok(input) => input,
        Err(error) => {
            let hook_events = common::serialization_failure_hook_events_for_tool_use(
                matched,
                Some(request.turn_id.clone()),
                format!("failed to serialize pre tool use hook input: {error}"),
                &request.tool_use_id,
            );
            return serialization_failure_outcome(hook_events);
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

    let should_block = results.iter().any(|result| result.data.should_block);
    let block_reason = results
        .iter()
        .find_map(|result| result.data.block_reason.clone());
    let additional_contexts = common::flatten_additional_contexts(
        results
            .iter()
            .map(|result| result.data.additional_contexts_for_model.as_slice()),
    );
    let additional_contexts = engine
        .command_runtime
        .output_spiller()
        .maybe_spill_additional_contexts(additional_contexts)
        .await;
    let updated_input = if should_block {
        None
    } else {
        latest_updated_input(&results)
    };
    let permission = if should_block {
        None
    } else {
        let permissions = results
            .iter()
            .filter_map(|result| result.data.permission.clone())
            .collect::<Vec<_>>();
        strongest_permission(&permissions)
    };

    let hook_events = results
        .into_iter()
        .map(|result| common::hook_completed_for_tool_use(result.completed, &request.tool_use_id))
        .collect::<Vec<_>>();
    let stop_reason = common::turn_stop_reason(&hook_events);
    PreToolUseOutcome {
        hook_events,
        should_block,
        block_reason,
        additional_contexts,
        updated_input,
        permission,
        stop_reason,
    }
}

/// Chooses the rewrite from the hook that actually finished last.
///
/// Hook results stay in configured order for stable reporting, but the
/// `PreToolUse` contract resolves competing rewrites by completion order.
fn latest_updated_input(
    results: &[dispatcher::ParsedHandler<PreToolUseHandlerData>],
) -> Option<Value> {
    results
        .iter()
        .filter_map(|result| {
            result
                .data
                .updated_input
                .clone()
                .map(|updated_input| (result.completion_order, updated_input))
        })
        .max_by_key(|(completion_order, _)| *completion_order)
        .map(|(_, updated_input)| updated_input)
}

/// Serializes command stdin for a selected `PreToolUse` hook.
///
/// Handler selection may include internal matcher aliases, but hook stdin keeps
/// the canonical `tool_name` so audit logs and downstream policy decisions stay
/// stable. Shell-like tools pass `{ "command": ... }` as `tool_input`; MCP
/// tools pass their resolved JSON arguments. Local commands can expose their
/// execution cwd here, independently of the directory used to launch hooks.
/// Remote commands retain the host cwd; remote cwd reporting is deferred.
fn command_input(request: &PreToolUseRequest) -> Result<Value, serde_json::Error> {
    let subagent = SubagentCommandInputFields::from(request.subagent.as_ref());
    serde_json::to_value(PreToolUseCommandInput {
        session_id: request.session_id.to_string(),
        turn_id: request.turn_id.clone(),
        agent_id: subagent.agent_id,
        agent_type: subagent.agent_type,
        transcript_path: crate::schema::NullableString::from_path(request.transcript_path.clone()),
        workspace_roots: None,
        cwd: common::command_input_cwd(request.cwd.as_ref(), request.tool_cwd.as_ref()),
        tool_target_is_remote: request.tool_target_is_remote,
        hook_event_name: "PreToolUse".to_string(),
        model: request.model.clone(),
        permission_mode: request.permission_mode.clone(),
        tool_name: request.tool_name.clone(),
        tool_input: request.tool_input.clone(),
        tool_use_id: request.tool_use_id.clone(),
        parent_tool_use_id: request.parent_tool_use_id.clone(),
        workspace_cwd: request
            .parent_tool_use_id
            .as_ref()
            .map(|_| request.cwd.display().to_string()),
        review_only: request.review_only,
    })
}

fn parse_completed(
    handler: &ConfiguredHandler,
    run_result: HandlerRunResult,
    turn_id: Option<String>,
) -> dispatcher::ParsedHandler<PreToolUseHandlerData> {
    let mut entries = Vec::new();
    let mut status = HookRunStatus::Completed;
    let mut should_block = false;
    let mut block_reason = None;
    let mut additional_contexts_for_model = Vec::new();
    let mut updated_input = None;
    let mut permission = None;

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
                } else if let Some(parsed) = output_parser::parse_pre_tool_use(&run_result.stdout) {
                    if let Some(system_message) = parsed.universal.system_message {
                        entries.push(HookOutputEntry {
                            kind: HookOutputEntryKind::Warning,
                            text: system_message,
                        });
                    }
                    if (!handler.can_apply_control_effects() || parsed.invalid_reason.is_none())
                        && let Some(additional_context) = parsed.additional_context
                    {
                        common::append_additional_context(
                            &mut entries,
                            &mut additional_contexts_for_model,
                            handler,
                            additional_context,
                            &run_result.context_metadata,
                        );
                    }
                    if handler.can_apply_control_effects() {
                        if let Some(reason) = parsed.block_reason {
                            // A block stands even beside output Codex does not honour.
                            if let Some(invalid_reason) = parsed.invalid_reason {
                                entries.push(HookOutputEntry {
                                    kind: HookOutputEntryKind::Warning,
                                    text: invalid_reason,
                                });
                            }
                            status = HookRunStatus::Blocked;
                            should_block = true;
                            block_reason = Some(reason.clone());
                            entries.push(HookOutputEntry {
                                kind: HookOutputEntryKind::Feedback,
                                text: reason,
                            });
                        } else if let Some(invalid_reason) = parsed.invalid_reason {
                            status = HookRunStatus::Failed;
                            entries.push(HookOutputEntry {
                                kind: HookOutputEntryKind::Error,
                                text: invalid_reason,
                            });
                        } else {
                            updated_input = parsed.updated_input;
                            permission = parsed.permission;
                        }
                        if !parsed.universal.continue_processing {
                            // The call goes as decided above; the turn ends after it.
                            if status == HookRunStatus::Completed {
                                status = HookRunStatus::Stopped;
                            }
                            entries.push(HookOutputEntry {
                                kind: HookOutputEntryKind::Stop,
                                text: parsed
                                    .universal
                                    .stop_reason
                                    .as_deref()
                                    .and_then(common::trimmed_non_empty)
                                    .unwrap_or_else(|| EXECUTION_STOPPED.to_string()),
                            });
                        }
                    }
                } else if output_parser::looks_like_json(&run_result.stdout) {
                    status = HookRunStatus::Failed;
                    entries.push(HookOutputEntry {
                        kind: HookOutputEntryKind::Error,
                        text: "hook returned invalid pre-tool-use JSON output".to_string(),
                    });
                }
            }
            Some(2) if handler.can_apply_control_effects() => {
                // Exit code 2 blocks whatever stderr holds, as in Claude Code.
                let reason = common::trimmed_non_empty(&run_result.stderr)
                    .unwrap_or_else(|| "No stderr output".to_string());
                status = HookRunStatus::Blocked;
                should_block = true;
                block_reason = Some(reason.clone());
                entries.push(HookOutputEntry {
                    kind: HookOutputEntryKind::Feedback,
                    text: reason,
                });
                if let Some(stop) = judge_runner::turn_stop_reason(handler, &run_result) {
                    entries.push(HookOutputEntry {
                        kind: HookOutputEntryKind::Stop,
                        text: stop,
                    });
                }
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

    if let Some(reason) = common::apply_failure_policy(handler, &mut status, &mut entries) {
        should_block = true;
        block_reason = Some(reason);
    }

    let completed = HookCompletedEvent {
        turn_id,
        run: dispatcher::completed_summary(handler, &run_result, status, entries),
    };

    dispatcher::ParsedHandler {
        completed,
        data: PreToolUseHandlerData {
            should_block,
            block_reason,
            additional_contexts_for_model,
            updated_input,
            permission,
        },
        completion_order: 0,
    }
}

fn serialization_failure_outcome(hook_events: Vec<HookCompletedEvent>) -> PreToolUseOutcome {
    let block_reason = common::failure_block_reason(&hook_events);
    PreToolUseOutcome {
        hook_events,
        should_block: block_reason.is_some(),
        block_reason,
        additional_contexts: Vec::new(),
        updated_input: None,
        permission: None,
        stop_reason: None,
    }
}

#[cfg(test)]
mod tests {
    use codex_protocol::ThreadId;
    use codex_protocol::protocol::HookEventName;
    use codex_protocol::protocol::HookOutputEntry;
    use codex_protocol::protocol::HookOutputEntryKind;
    use codex_protocol::protocol::HookRunStatus;
    use codex_utils_absolute_path::test_support::PathBufExt;
    use codex_utils_absolute_path::test_support::test_path_buf;
    use pretty_assertions::assert_eq;

    use super::PreToolUseHandlerData;
    use super::PreToolUsePermission;
    use super::command_input;
    use super::latest_updated_input;
    use super::parse_completed;
    use super::preview;
    use crate::engine::ConfiguredHandler;
    use crate::engine::HandlerRunResult;
    use crate::events::common;
    use crate::output_spill::AdditionalContext;
    use crate::output_spill::AdditionalContextLimit;

    #[test]
    fn command_input_uses_request_tool_name() {
        let mut request = request_for_tool_use("call-apply-patch");
        request.tool_name = "apply_patch".to_string();

        let input = command_input(&request).expect("serialize command input");

        assert_eq!(input["tool_name"], "apply_patch");
    }

    #[test]
    fn command_input_marks_recorded_reviews_and_omits_live_marker() {
        let mut request = request_for_tool_use("call-review");
        let mut expected = command_input(&request).expect("serialize live command input");
        assert_eq!(expected.get("review_only"), None);

        request.review_only = true;
        expected["review_only"] = serde_json::json!(true);
        assert_eq!(
            command_input(&request).expect("serialize review command input"),
            expected,
        );
    }

    #[test]
    fn command_input_uses_tool_cwd_with_its_own_path_convention() {
        for (uri, expected) in [
            ("file:///repo-B", "/repo-B"),
            ("file:///C:/repo-B", r"C:\repo-B"),
        ] {
            let mut request = request_for_tool_use("call-cwd");
            let original = command_input(&request).unwrap();
            request.tool_cwd = Some(codex_utils_path_uri::PathUri::parse(uri).unwrap());
            let actual = command_input(&request).unwrap();
            let mut expected_input = original;
            expected_input["cwd"] = serde_json::json!(expected);
            assert_eq!(actual, expected_input);
        }
    }

    #[test]
    fn permission_decision_deny_blocks_processing() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"do not run that"}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: true,
                block_reason: Some("do not run that".to_string()),
                additional_contexts_for_model: Vec::new(),
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
        assert_eq!(
            parsed.completed.run.entries,
            vec![HookOutputEntry {
                kind: HookOutputEntryKind::Feedback,
                text: "do not run that".to_string(),
            }]
        );
    }

    #[test]
    fn continue_false_lets_the_call_go_and_asks_for_the_turn_to_end() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"continue":false,"stopReason":"build is red","hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: false,
                block_reason: None,
                additional_contexts_for_model: Vec::new(),
                updated_input: None,
                permission: Some(PreToolUsePermission::Allow),
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Stopped);
        assert_eq!(
            parsed.completed.run.entries,
            vec![HookOutputEntry {
                kind: HookOutputEntryKind::Stop,
                text: "build is red".to_string(),
            }]
        );
        assert_eq!(
            common::turn_stop_reason(&[parsed.completed]),
            Some("build is red".to_string())
        );

        let denied = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"continue":false,"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"no"}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );
        assert_eq!(denied.completed.run.status, HookRunStatus::Blocked);
        assert_eq!(
            denied.completed.run.entries,
            vec![
                HookOutputEntry {
                    kind: HookOutputEntryKind::Feedback,
                    text: "no".to_string(),
                },
                HookOutputEntry {
                    kind: HookOutputEntryKind::Stop,
                    text: "Execution stopped by hook".to_string(),
                },
            ]
        );
    }

    #[test]
    fn a_prompt_hook_condition_not_met_ends_the_turn_unless_continue_on_block() {
        let not_met = || {
            run_result(
                Some(2),
                "",
                "Prompt hook condition was not met: touches the lockfile",
            )
        };
        let mut prompt = handler();
        prompt.kind = crate::engine::ConfiguredHandlerKind::Judge {
            prompt: "Is it safe?".to_string(),
            agentic: false,
            model: None,
        };
        let parsed = parse_completed(&prompt, not_met(), Some("turn-1".to_string()));
        assert_eq!(
            parsed.data.block_reason,
            Some("Prompt hook condition was not met: touches the lockfile".to_string())
        );
        assert_eq!(
            common::turn_stop_reason(&[parsed.completed]),
            Some("touches the lockfile".to_string())
        );

        prompt.options.continue_on_block = true;
        let parsed = parse_completed(&prompt, not_met(), Some("turn-1".to_string()));
        assert!(parsed.data.should_block);
        assert_eq!(common::turn_stop_reason(&[parsed.completed]), None);
    }

    #[test]
    fn permission_decision_allow_can_update_input() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","updatedInput":{"command":"echo rewritten"}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: false,
                block_reason: None,
                additional_contexts_for_model: Vec::new(),
                updated_input: Some(serde_json::json!({ "command": "echo rewritten" })),
                permission: Some(PreToolUsePermission::Allow),
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);
        assert_eq!(parsed.completed.run.entries, vec![]);
    }

    #[test]
    fn last_completed_updated_input_wins() {
        let mut later_configured = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","updatedInput":{"command":"echo configured later"}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );
        later_configured.completion_order = 0;
        let mut earlier_configured = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","updatedInput":{"command":"echo finished later"}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );
        earlier_configured.completion_order = 1;

        assert_eq!(
            latest_updated_input(&[later_configured, earlier_configured]),
            Some(serde_json::json!({ "command": "echo finished later" }))
        );
    }

    #[test]
    fn deprecated_block_decision_blocks_processing() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"decision":"block","reason":"do not run that"}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: true,
                block_reason: Some("do not run that".to_string()),
                additional_contexts_for_model: Vec::new(),
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
        assert_eq!(
            parsed.completed.run.entries,
            vec![HookOutputEntry {
                kind: HookOutputEntryKind::Feedback,
                text: "do not run that".to_string(),
            }]
        );
    }

    #[test]
    fn deprecated_block_decision_with_additional_context_blocks_processing() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"decision":"block","reason":"do not run that","hookSpecificOutput":{"hookEventName":"PreToolUse","additionalContext":"remember this"}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: true,
                block_reason: Some("do not run that".to_string()),
                additional_contexts_for_model: vec![AdditionalContext {
                    context: crate::HookContext::harness("remember this".to_string()),
                    limit: Default::default(),
                }],
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
        assert_eq!(
            parsed.completed.run.entries,
            vec![
                HookOutputEntry {
                    kind: HookOutputEntryKind::Context,
                    text: "remember this".to_string(),
                },
                HookOutputEntry {
                    kind: HookOutputEntryKind::Feedback,
                    text: "do not run that".to_string(),
                },
            ]
        );
    }

    #[test]
    fn permission_decision_allow_without_updated_input_allows_the_call() {
        let stdout = r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","additionalContext":"preserved"}}"#;
        let parsed = parse_completed(
            &handler(),
            run_result(Some(0), stdout, ""),
            Some("turn-1".to_string()),
        );

        assert_eq!(parsed.data.permission, Some(PreToolUsePermission::Allow));
        assert_eq!(parsed.data.updated_input, None);
        assert!(!parsed.data.should_block);
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);
    }

    #[test]
    fn permission_decision_ask_asks_with_the_reason() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"please confirm","updatedInput":{"command":"echo checked"}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data.permission,
            Some(PreToolUsePermission::Ask {
                reason: Some("please confirm".to_string())
            })
        );
        assert_eq!(
            parsed.data.updated_input,
            Some(serde_json::json!({ "command": "echo checked" }))
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);
    }

    #[test]
    fn permission_decision_defer_is_read_and_its_updated_input_ignored() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"defer","permissionDecisionReason":"the host answers","updatedInput":{"command":"echo changed"}}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(parsed.data.permission, Some(PreToolUsePermission::Defer));
        assert_eq!(parsed.data.updated_input, None);
        assert!(!parsed.data.should_block);
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);
    }

    #[test]
    fn a_defer_stands_before_an_ask_and_an_ask_before_an_allow() {
        let ask = PreToolUsePermission::Ask {
            reason: Some("please confirm".to_string()),
        };
        assert_eq!(
            super::strongest_permission(&[
                PreToolUsePermission::Allow,
                ask.clone(),
                PreToolUsePermission::Defer,
            ]),
            Some(PreToolUsePermission::Defer)
        );
        assert_eq!(
            super::strongest_permission(&[PreToolUsePermission::Allow, ask.clone()]),
            Some(ask)
        );
        assert_eq!(
            super::strongest_permission(&[PreToolUsePermission::Allow]),
            Some(PreToolUsePermission::Allow)
        );
        assert_eq!(super::strongest_permission(&[]), None);
    }

    #[test]
    fn deprecated_approve_decision_allows_the_call() {
        let parsed = parse_completed(
            &handler(),
            run_result(Some(0), r#"{"decision":"approve"}"#, ""),
            Some("turn-1".to_string()),
        );

        assert_eq!(parsed.data.permission, Some(PreToolUsePermission::Allow));
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);
    }

    #[test]
    fn a_denial_without_a_reason_blocks_with_claude_code_s_default() {
        for stdout in [
            r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny"}}"#,
            r#"{"decision":"block"}"#,
        ] {
            let parsed = parse_completed(
                &handler(),
                run_result(Some(0), stdout, ""),
                Some("turn-1".to_string()),
            );
            assert!(parsed.data.should_block, "{stdout}");
            assert_eq!(
                parsed.data.block_reason.as_deref(),
                Some("Blocked by hook"),
                "{stdout}"
            );
        }
    }

    #[test]
    fn fields_codex_does_not_know_are_left_out() {
        let parsed = parse_completed(
            &handler(),
            run_result(
                Some(0),
                r#"{"suppressOutput":true,"futureField":1,"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"no","somethingNew":true}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert!(parsed.data.should_block);
        assert_eq!(parsed.data.block_reason.as_deref(), Some("no"));
    }

    #[test]
    fn additional_context_is_recorded() {
        let mut handler = handler();
        handler.additional_context_limit = AdditionalContextLimit::from_config(Some(13));
        let parsed = parse_completed(
            &handler,
            run_result(
                Some(0),
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"do not run that","additionalContext":"nope"}}"#,
                "",
            ),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: true,
                block_reason: Some("do not run that".to_string()),
                additional_contexts_for_model: vec![AdditionalContext {
                    context: crate::HookContext::harness("nope".to_string()),
                    limit: AdditionalContextLimit::from_config(Some(13)),
                }],
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
        assert_eq!(
            parsed.completed.run.entries,
            vec![
                HookOutputEntry {
                    kind: HookOutputEntryKind::Context,
                    text: "nope".to_string(),
                },
                HookOutputEntry {
                    kind: HookOutputEntryKind::Feedback,
                    text: "do not run that".to_string(),
                },
            ]
        );
    }

    #[test]
    fn plain_stdout_is_ignored() {
        let parsed = parse_completed(
            &handler(),
            run_result(Some(0), "hook ran successfully\n", ""),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: false,
                block_reason: None,
                additional_contexts_for_model: Vec::new(),
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Completed);
        assert_eq!(parsed.completed.run.entries, vec![]);
    }

    #[test]
    fn invalid_json_like_stdout_fails_instead_of_becoming_noop() {
        let parsed = parse_completed(
            &handler(),
            run_result(Some(0), "{\"decision\":\n", ""),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: false,
                block_reason: None,
                additional_contexts_for_model: Vec::new(),
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Failed);
        assert_eq!(
            parsed.completed.run.entries,
            vec![HookOutputEntry {
                kind: HookOutputEntryKind::Error,
                text: "hook returned invalid pre-tool-use JSON output".to_string(),
            }]
        );
    }

    #[test]
    fn exit_code_two_blocks_processing() {
        let parsed = parse_completed(
            &handler(),
            run_result(Some(2), "", "blocked by policy\n"),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: true,
                block_reason: Some("blocked by policy".to_string()),
                additional_contexts_for_model: Vec::new(),
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
        assert_eq!(
            parsed.completed.run.entries,
            vec![HookOutputEntry {
                kind: HookOutputEntryKind::Feedback,
                text: "blocked by policy".to_string(),
            }]
        );
    }

    #[test]
    fn exit_code_two_blocks_without_stderr() {
        let parsed = parse_completed(
            &handler(),
            run_result(Some(2), "", "  \n"),
            Some("turn-1".to_string()),
        );

        assert_eq!(
            parsed.data,
            PreToolUseHandlerData {
                should_block: true,
                block_reason: Some("No stderr output".to_string()),
                additional_contexts_for_model: Vec::new(),
                updated_input: None,
                permission: None,
            }
        );
        assert_eq!(parsed.completed.run.status, HookRunStatus::Blocked);
    }

    #[test]
    fn preview_and_completed_run_ids_include_tool_use_id() {
        let request = request_for_tool_use("tool-call-123");
        let runs = preview(&[handler()], &request);

        assert_eq!(runs.len(), 1);
        assert_eq!(
            runs[0].id,
            format!(
                "pre-tool-use:0:{}:tool-call-123",
                test_path_buf("/tmp/hooks.json").display()
            )
        );

        let parsed = parse_completed(
            &handler(),
            run_result(Some(0), "", ""),
            Some("turn-1".to_string()),
        );
        let completed = common::hook_completed_for_tool_use(parsed.completed, &request.tool_use_id);

        assert_eq!(completed.run.id, runs[0].id);
    }

    #[test]
    fn serialization_failure_run_ids_include_tool_use_id() {
        let request = request_for_tool_use("tool-call-123");
        let runs = preview(&[handler()], &request);

        let completed = common::serialization_failure_hook_events_for_tool_use(
            vec![handler()],
            Some(request.turn_id.clone()),
            "serialize failed".into(),
            &request.tool_use_id,
        );

        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].run.id, runs[0].id);

        let mut handler = handler();
        handler.on_failure = codex_config::HookFailurePolicy::Block;
        let completed = common::serialization_failure_hook_events_for_tool_use(
            vec![handler],
            Some(request.turn_id.clone()),
            "serialize failed".into(),
            &request.tool_use_id,
        );
        let outcome = super::serialization_failure_outcome(completed);
        assert!(outcome.should_block);
        assert_eq!(
            outcome.block_reason,
            Some(
                "PreToolUse hook failed. This hook is configured to block continuation on failure."
                    .to_string()
            )
        );
        assert_eq!(outcome.hook_events[0].run.status, HookRunStatus::Blocked);
    }

    fn handler() -> ConfiguredHandler {
        handler_with_async(/*async*/ false)
    }

    fn handler_with_async(r#async: bool) -> ConfiguredHandler {
        ConfiguredHandler {
            builtin: false,
            plugin_trust: None,
            event_name: HookEventName::PreToolUse,
            matcher: Some(crate::engine::HookMatcher::new("^Bash$").expect("valid matcher")),
            timeout_sec: 5,
            status_message: None,
            on_failure: Default::default(),
            include_workspace_roots: false,
            additional_context_limit: Default::default(),
            source_path: test_path_buf("/tmp/hooks.json").abs().into(),
            source: codex_protocol::protocol::HookSource::User,
            display_order: 0,
            kind: crate::engine::ConfiguredHandlerKind::Command {
                command: "echo hook".to_string(),
                r#async,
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

    fn request_for_tool_use(tool_use_id: &str) -> super::PreToolUseRequest {
        super::PreToolUseRequest {
            session_id: ThreadId::new(),
            turn_id: "turn-1".to_string(),
            subagent: None,
            cwd: test_path_buf("/tmp").abs(),
            tool_cwd: None,
            tool_target_is_remote: None,
            transcript_path: None,
            model: "gpt-test".to_string(),
            permission_mode: "default".to_string(),
            tool_name: "Bash".to_string(),
            matcher_aliases: Vec::new(),
            tool_use_id: tool_use_id.to_string(),
            parent_tool_use_id: None,
            tool_input: serde_json::json!({ "command": "echo hello" }),
            review_only: false,
        }
    }
}
