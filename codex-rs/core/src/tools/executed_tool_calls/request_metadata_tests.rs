// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: tool result metadata is not captured

use std::collections::BTreeMap;

use codex_history::RolloutItem;
use codex_hooks::HooksConfig;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseInputItem;
use codex_protocol::protocol::SessionMeta;
use codex_protocol::protocol::SessionMetaLine;
use codex_protocol::protocol::ThreadHistoryMode;
use codex_thread_context_ids_test_support::thread_context_ids;
use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;
use crate::environment_selection::TurnEnvironmentState;
use crate::tools::registry::ToolRegistry;
use crate::tools::router::ToolRouter;

impl ExecutedToolCalls {
    fn attach_pending_to_prompt(
        &self,
        items: &mut [ResponseItem],
        retry_cache: &mut ExecutedToolCallCache,
    ) -> bool {
        let mut state = self.lock_state();
        let Some(state) = state.as_mut() else {
            return false;
        };
        Self::attach_pending_to_prompt_with_state(state, items, retry_cache, RequestKind::Sampling)
    }
}

fn new_recorder(history: InitialHistory) -> ExecutedToolCalls {
    let mut features = Features::default();
    features.enable(Feature::ExecutedToolCallMetadata);
    ExecutedToolCalls::new(&features, &history)
}

async fn recording_context(tool_mode: ToolMode) -> (Arc<Session>, Arc<StepContext>) {
    let (session, turn) = crate::session::tests::make_session_and_context().await;
    let step = StepContext::for_test(Arc::new(turn)).with_tool_router_for_test(Arc::new(
        ToolRouter::from_parts(
            ToolRegistry::empty_for_test(),
            Vec::new(),
            tool_mode,
            BTreeMap::new(),
            /*exec_definitions*/ None,
            /*tool_namespaces_info*/ None,
            &[],
        ),
    ));
    (Arc::new(session), step)
}

fn output(call_id: &str) -> ResponseItem {
    ResponseItem::from(ResponseInputItem::FunctionCallOutput {
        call_id: call_id.to_string(),
        output: FunctionCallOutputPayload::from_text(String::new()),
    })
}

fn exec_output(call_id: &str) -> ResponseItem {
    ResponseItem::from(ResponseInputItem::CustomToolCallOutput {
        call_id: call_id.to_string(),
        name: None,
        output: FunctionCallOutputPayload::from_text(String::new()),
    })
}

fn exec_input(call_id: &str) -> ResponseItem {
    serde_json::from_value(json!({
        "type": "custom_tool_call", "call_id": call_id, "name": "exec", "input": "",
    }))
    .expect("exec input must deserialize")
}

fn wait_input(call_id: &str, cell: &CellId) -> ResponseItem {
    serde_json::from_value(json!({
        "type": "function_call", "call_id": call_id, "name": "wait",
        "arguments": json!({"cell_id": cell.as_str()}).to_string(),
    }))
    .expect("wait input must deserialize")
}

#[test_case::test_case("exec_command", "^Bash$", false, true; "shell")]
#[test_case::test_case("apply_patch", "^Bash$", false, false; "patch does not match shell")]
#[test_case::test_case("exec_command", "^Write$", false, true; "indirect alias")]
#[test_case::test_case("apply_patch", "^Edit$", false, true; "direct alias")]
#[test_case::test_case("exec_command", "^Bash$", true, false; "async cannot block")]
#[test_case::test_case("write_stdin", ".*", false, false; "no pre hook for stdin")]
#[tokio::test]
async fn nested_arguments_follow_matching_blockers_before_completion(
    name: &str,
    matcher: &str,
    async_hook: bool,
    omit: bool,
) {
    let (session, mut step) = recording_context(ToolMode::CodeMode).await;
    session
        .services
        .hooks
        .store(Arc::new(session.hooks().reconfigured(HooksConfig {
            feature_enabled: true,
            ..HooksConfig::default()
        })));
    let TurnEnvironmentState::Ready(environment) =
        &mut Arc::make_mut(&mut step).environments.environments[0]
    else {
        panic!("fixture environment must be ready");
    };
    environment.config_mut().environment_hooks = serde_json::from_value(json!({
        "PreToolUse": [{"matcher": matcher, "hooks": [{
            "type": "command", "command": "echo", "async": async_hook
        }]}]
    }))
    .unwrap();
    let recorder = new_recorder(InitialHistory::New);
    let cell = CellId::new("pending-cell".to_string());
    recorder.start_cell(&cell, "exec");
    let call = ToolCall {
        tool_name: codex_tools::ToolName::plain(name),
        call_id: "nested".into(),
        payload: if name == "apply_patch" {
            ToolPayload::Custom {
                input: "private-patch".to_string(),
            }
        } else {
            ToolPayload::Function {
                arguments: json!({"cmd": "private-command", "ignored": "private-extra"})
                    .to_string(),
            }
        },
        encrypted_function_args: None,
        native_call: None,
    };
    let (recorded, bytes) = recorded_call(&call);
    let expected = if omit {
        ExecutedToolCall::truncated(recorded.name, bytes, /*max_bytes*/ 0)
    } else {
        recorded
    };
    recorder.record_tool_call(
        &session,
        &call,
        &ToolCallSource::CodeMode {
            cell_id: cell.to_string(),
            runtime_tool_call_id: "1".to_string(),
        },
        &step,
    );
    let mut pending = [exec_input("exec"), exec_output("exec")];
    recorder.attach_to_prompt(&mut pending, &mut HashMap::new());
    assert_eq!(
        pending[1]
            .executed_tool_call_metadata()
            .unwrap()
            .executed_tool_calls,
        Some(vec![expected])
    );
}

fn record_nested_call(
    recorder: &ExecutedToolCalls,
    cell: &CellId,
    call_id: &str,
) -> ExecutedToolCall {
    let call = ExecutedToolCall::new("nested_tool".to_string(), json!({}));
    recorder.record_nested_tool_call(
        cell.clone(),
        call_id.into(),
        call.clone(),
        /*original_bytes*/ 2,
    );
    call
}

fn record_truncated_call(
    recorder: &ExecutedToolCalls,
    cell: &CellId,
    call_id: &str,
) -> ExecutedToolCall {
    let call = ExecutedToolCall::truncated(
        call_id.to_string(),
        /*original_bytes*/ 9_000,
        /*max_bytes*/ 8_192,
    );
    recorder.record_nested_tool_call(
        cell.clone(),
        call_id.into(),
        call.clone(),
        /*original_bytes*/ 9_000,
    );
    call
}

fn tool_calls_complete(item: &ResponseItem) -> Option<bool> {
    item.executed_tool_call_metadata()
        .and_then(|metadata| metadata.tool_calls_complete)
}

#[test]
fn selected_exec_result_uses_only_the_retained_wrapper_inventory() {
    let recorder = new_recorder(InitialHistory::New);
    let cell = CellId::new("cell".to_string());
    recorder.start_cell(&cell, "exec");
    recorder.record_nested_tool_call(
        cell.clone(),
        "inner".into(),
        ExecutedToolCall::new("normalized-alias__lookup".to_owned(), json!({})),
        /*original_bytes*/ 2,
    );
    recorder.finish_cell_recording(&cell);
    let exec = exec_output("exec");
    let tools = ["normalized_alias__lookup".to_owned()];
    assert!(!recorder.exec_output_matches(&exec, &tools));
    let mut prompt = vec![exec_input("exec"), exec.clone()];
    recorder.attach_to_prompt(&mut prompt, &mut HashMap::new());

    assert!(recorder.exec_output_matches(&exec, &tools));
    assert!(recorder.exec_output_matches(&exec, &["normalized-alias__lookup".to_owned()]));
    assert!(!recorder.exec_output_matches(&exec, &["another_tool".to_owned()]));
    assert!(!recorder.exec_output_matches(&exec_output("inner"), &tools));
    assert!(!recorder.exec_output_matches(&output("exec"), &tools));

    recorder.attach_to_prompt(&mut [], &mut HashMap::new());
    assert!(!recorder.exec_output_matches(&exec, &tools));
}

#[test]
fn compaction_attaches_pending_and_retained_code_mode_metadata() {
    for previously_sampled in [false, true] {
        let recorder = new_recorder(InitialHistory::New);
        let cell = CellId::new("compacting-cell".to_string());
        recorder.start_cell(&cell, "exec");
        let call = record_nested_call(&recorder, &cell, "nested");
        recorder.finish_cell_recording(&cell);
        let history = vec![exec_input("exec"), exec_output("exec")];
        if previously_sampled {
            let mut sampled = history.clone();
            recorder.attach_to_prompt(&mut sampled, &mut HashMap::new());
            assert_eq!(tool_calls_complete(&sampled[1]), Some(true));
        }
        let mut expected = history.clone();
        expected[1].append_executed_tool_calls(vec![call]);
        expected[1].set_tool_call_cell_id("exec");
        expected[1].mark_tool_calls_complete();

        let mut compact = history.clone();
        recorder.attach_to_compaction_prompt(&mut compact);
        assert_eq!(compact, expected);
        let mut retry = history.clone();
        recorder.attach_to_compaction_prompt(&mut retry);
        assert_eq!(retry, expected);
        // A failed compaction must leave the same observations available to sampling.
        let mut sampled = history;
        recorder.attach_to_prompt(&mut sampled, &mut HashMap::new());
        assert_eq!(sampled, expected);
    }
}

#[test]
fn failed_compaction_preserves_observations_absent_from_trimmed_retries() {
    let recorder = new_recorder(InitialHistory::New);
    recorder
        .retained_direct_metadata_bytes
        .store(MAX_RETAINED_DIRECT_METADATA_BYTES, Ordering::Relaxed);
    let mut direct = output("direct");
    let direct_call = ExecutedToolCall::new("direct_tool".to_string(), json!({}));
    recorder.attach_direct_call_to_output(
        &mut direct,
        Some((direct_call, recorder.reserve_direct_call().unwrap())),
        &thread_context_ids(),
    );
    assert!(direct.executed_tool_call_metadata().is_none());
    let mut history = vec![direct.clone()];
    for origin in ["old", "recent"] {
        let cell = CellId::new(origin.to_string());
        recorder.start_cell(&cell, origin);
        record_nested_call(&recorder, &cell, "nested");
        recorder.finish_cell_recording(&cell);
        history.extend([exec_input(origin), exec_output(origin)]);
    }
    let mut full_attempt = history.clone();
    recorder.attach_to_compaction_prompt(&mut full_attempt);
    assert_eq!(tool_calls_complete(&full_attempt[0]), Some(true));
    assert_eq!(tool_calls_complete(&full_attempt[2]), Some(true));

    let mut trimmed_attempt = history[3..].to_vec();
    recorder.attach_to_compaction_prompt(&mut trimmed_attempt);
    assert_eq!(tool_calls_complete(&trimmed_attempt[1]), Some(true));
    // Failed retries do not install the trimmed history or lose older observations.
    let mut expected = full_attempt;
    expected[3..].clone_from_slice(&trimmed_attempt);
    let mut resumed = history.clone();
    recorder.attach_to_prompt(&mut resumed, &mut HashMap::new());
    assert_eq!(resumed, expected);

    // Normal sampling in the smaller window can prune the old observation.
    recorder.attach_to_prompt(&mut history[3..], &mut HashMap::new());
    let mut old = vec![direct.clone(), exec_input("old"), exec_output("old")];
    recorder.attach_to_prompt(&mut old, &mut HashMap::new());
    assert_eq!(old, vec![direct, exec_input("old"), exec_output("old")]);
}

#[test]
fn compaction_keeps_direct_outputs_in_code_mode_binding_validation() {
    let recorder = new_recorder(InitialHistory::New);
    let cell = CellId::new("cell".to_string());
    recorder.start_cell(&cell, "exec");
    let call = record_nested_call(&recorder, &cell, "nested");
    recorder.finish_cell_recording(&cell);
    let mut direct = output("exec");
    recorder.attach_direct_call_to_output(
        &mut direct,
        Some((call.clone(), recorder.reserve_direct_call().unwrap())),
        &thread_context_ids(),
    );
    let mut compact = vec![exec_input("exec"), exec_output("exec"), direct.clone()];
    recorder.attach_to_compaction_prompt(&mut compact);
    let mut expected = exec_output("exec");
    expected.append_executed_tool_calls(vec![call]);
    expected.set_tool_call_cell_id("exec");
    assert_eq!(compact, vec![exec_input("exec"), expected, direct]);
}

#[test]
fn direct_retained_metadata_budget_sheds_calls_across_refresh() {
    let recorder = new_recorder(InitialHistory::New);
    let call = ExecutedToolCall::new("test_tool".to_string(), json!({"argument": "kept"}));
    let mut first = output("first");
    recorder.attach_direct_call_to_output(
        &mut first,
        Some((call.clone(), recorder.reserve_direct_call().unwrap())),
        &thread_context_ids(),
    );
    let mut expected_first = output("first");
    expected_first.set_id(first.id().cloned());
    expected_first.append_executed_tool_calls(vec![call.clone()]);
    expected_first.mark_tool_calls_complete();
    assert_eq!(first, expected_first);
    let call_bytes = executed_tool_call_metadata_bytes(&first);
    assert!(call_bytes > 0);
    assert_eq!(
        recorder
            .retained_direct_metadata_bytes
            .load(Ordering::Relaxed),
        call_bytes,
    );

    recorder.retained_direct_metadata_bytes.store(
        MAX_RETAINED_DIRECT_METADATA_BYTES - call_bytes,
        Ordering::Relaxed,
    );
    let mut second = output("second");
    let result_before =
        serde_json::to_value(&second).expect("serializable output")["output"].clone();
    recorder.clone().attach_direct_call_to_output(
        &mut second,
        Some((call.clone(), recorder.reserve_direct_call().unwrap())),
        &thread_context_ids(),
    );
    let mut expected_second = output("second");
    expected_second.set_id(second.id().cloned());
    expected_second.append_executed_tool_calls(vec![call.clone()]);
    expected_second.mark_tool_calls_complete();
    assert_eq!(second, expected_second);
    let serialized = serde_json::to_value(&second).expect("serializable output");
    assert_eq!(serialized["output"], result_before);
    assert_eq!(
        recorder
            .retained_direct_metadata_bytes
            .load(Ordering::Relaxed),
        MAX_RETAINED_DIRECT_METADATA_BYTES,
    );

    let mut features = Features::default();
    recorder.refresh(&features);
    features.enable(Feature::ExecutedToolCallMetadata);
    recorder.refresh(&features);
    let mut third = output("third");
    recorder.attach_direct_call_to_output(
        &mut third,
        Some((call, recorder.reserve_direct_call().unwrap())),
        &thread_context_ids(),
    );
    assert!(third.executed_tool_call_metadata().is_none());
    assert_eq!(
        recorder
            .retained_direct_metadata_bytes
            .load(Ordering::Relaxed),
        MAX_RETAINED_DIRECT_METADATA_BYTES,
    );
}

#[tokio::test]
async fn stale_runtime_refresh_preserves_recording_state() {
    let (session, _turn) = crate::session::tests::make_session_and_context().await;
    let calls = session.services.executed_tool_calls.clone();
    assert!(calls.lock_state().is_none());
    let stale_owner = session.get_config().await;
    let mut stale_config = stale_owner.as_ref().clone();
    stale_config
        .features
        .enable(Feature::ExecutedToolCallMetadata)
        .expect("enable executed tool call metadata");
    assert_eq!(
        session
            .refresh_mcp_config(Arc::clone(&stale_owner), stale_owner.as_ref().clone())
            .await,
        crate::ConfigRefreshOutcome::Published
    );

    assert_eq!(
        session
            .refresh_runtime_config(stale_owner, stale_config)
            .await,
        crate::ConfigRefreshOutcome::Stale
    );
    assert!(calls.lock_state().is_none());
}

#[tokio::test]
async fn recorder_refreshes_without_changing_execution_features_or_claiming_missing_history() {
    let (session, turn) = crate::session::tests::make_session_and_context().await;
    let step = StepContext::for_test(Arc::new(turn));
    // The broker holds a clone before rollout enablement reaches the session.
    let calls = session.services.executed_tool_calls.clone();
    assert!(calls.lock_state().is_none());
    let mut next_config = (*session.get_config().await).clone();
    let mut retry_cache = HashMap::new();
    let mut prior_generation = None;
    for (index, enabled) in [false, true, false, true].into_iter().enumerate() {
        let current_config = session.get_config().await;
        next_config
            .features
            .set_enabled(Feature::ExecutedToolCallMetadata, enabled)
            .expect("test feature must be configurable");
        let _ = session
            .refresh_runtime_config(current_config, next_config.clone())
            .await;
        assert_eq!(calls.lock_state().is_some(), enabled);
        // A legacy file reload has no new rollout snapshot and must keep this setting.
        session.reload_user_config_layer().await;
        assert_eq!(calls.lock_state().is_some(), enabled);
        // An already-running turn and future turns keep their execution feature policy.
        assert!(!ExecutedToolCalls::is_enabled(&step.turn.config.features));
        assert!(!ExecutedToolCalls::is_enabled(
            &session.get_config().await.features
        ));

        let call = ToolCall {
            tool_name: codex_tools::ToolName::plain("test_tool"),
            call_id: format!("call-{index}").into(),
            payload: ToolPayload::Function {
                arguments: r#"{"value":7}"#.to_string(),
            },
            encrypted_function_args: None,
            native_call: None,
        };
        let prepared = calls.prepare_direct_call(&call, &ToolCallSource::Direct, &step);
        let expected = ExecutedToolCall::new("test_tool".to_string(), json!({"value": 7}));
        assert_eq!(
            prepared.as_ref().map(|(call, _)| call),
            enabled.then_some(&expected)
        );
        if enabled {
            if let Some(stale) = prior_generation.take() {
                let mut stale_output = output("stale");
                calls.attach_direct_call_to_output(
                    &mut stale_output,
                    Some(stale),
                    &session.context_ids,
                );
                assert!(stale_output.executed_tool_call_metadata().is_none());
            }
            prior_generation = calls.prepare_direct_call(&call, &ToolCallSource::Direct, &step);
        }
        let mut direct_output = output(&call.call_id);
        calls.attach_direct_call_to_output(&mut direct_output, prepared, &session.context_ids);
        assert_eq!(
            direct_output
                .executed_tool_call_metadata()
                .and_then(|metadata| metadata.executed_tool_calls.as_ref()),
            enabled.then_some(&vec![expected]),
        );
        assert_eq!(tool_calls_complete(&direct_output), enabled.then_some(true));

        if enabled {
            // Reapplying an enabled config must preserve already-recorded calls.
            let prepared = calls.prepare_direct_call(&call, &ToolCallSource::Direct, &step);
            let current_config = session.get_config().await;
            assert_eq!(
                session
                    .refresh_runtime_config(current_config, next_config.clone())
                    .await,
                crate::ConfigRefreshOutcome::Published
            );
            let mut replay = output(&call.call_id);
            // Replay the same history item across the configuration refresh.
            replay.set_id(direct_output.id().cloned());
            calls.attach_direct_call_to_output(&mut replay, prepared, &session.context_ids);
            assert_eq!(
                replay.executed_tool_call_metadata(),
                direct_output.executed_tool_call_metadata()
            );
        }

        let cell = CellId::new(format!("cell-{index}"));
        let origin = format!("exec-{index}");
        calls.start_cell(&cell, &origin);
        let nested = record_nested_call(&calls, &cell, "nested");
        if enabled {
            // Reapplying an enabled config must preserve pending calls.
            let current_config = session.get_config().await;
            assert_eq!(
                session
                    .refresh_runtime_config(current_config, next_config.clone())
                    .await,
                crate::ConfigRefreshOutcome::Published
            );
        }
        calls.finish_cell_recording(&cell);
        let mut prompt = vec![exec_input(&origin), exec_output(&origin)];
        calls.attach_to_prompt(&mut prompt, &mut retry_cache);
        assert_eq!(tool_calls_complete(&prompt[1]), None);
        assert_eq!(
            prompt[1]
                .executed_tool_call_metadata()
                .and_then(|metadata| metadata.executed_tool_calls.as_ref()),
            enabled.then_some(&vec![nested]),
        );
    }
}

#[tokio::test]
async fn executed_tool_call_recorder_bounds_pending_calls_and_preserves_overflow() {
    let (session, step) = recording_context(ToolMode::CodeMode).await;
    let recorder = new_recorder(InitialHistory::Forked(Vec::new()));

    for index in 0..MAX_PENDING_EXECUTED_TOOL_CALLS + 2 {
        recorder.record_tool_call(
            &session,
            &ToolCall {
                tool_name: codex_tools::ToolName::plain(crate::tools::code_mode::PUBLIC_TOOL_NAME),
                call_id: format!("failed-wrapper-{index}").into(),
                payload: ToolPayload::Custom {
                    input: "".to_string(),
                },
                encrypted_function_args: None,
                native_call: None,
            },
            &ToolCallSource::Direct,
            &step,
        );
    }

    let cell_id = CellId::new("bounded-cell".to_string());
    recorder.start_cell(&cell_id, "bounded-output");
    for index in 0..MAX_PENDING_EXECUTED_TOOL_CALLS + 2 {
        recorder.record_nested_tool_call(
            cell_id.clone(),
            format!("nested-{index}").into(),
            ExecutedToolCall::new("nested_tool".to_string(), json!({})),
            /*original_bytes*/ 2,
        );
    }

    for index in 0..MAX_PENDING_EXECUTED_TOOL_CALLS + 2 {
        recorder.register_cell(
            &CellId::new(format!("cell-{index}")),
            &format!("output-{index}"),
        );
    }

    {
        let state = recorder.lock_state();
        let state = state.as_ref().unwrap();
        assert_eq!(
            state.pending_nested_calls,
            MAX_PENDING_EXECUTED_TOOL_CALLS + 1
        );
        assert_eq!(
            state.pending_wrapper_origins.len(),
            MAX_PENDING_EXECUTED_TOOL_CALLS
        );
        assert_eq!(state.cells.len(), MAX_PENDING_EXECUTED_TOOL_CALLS);
        assert_eq!(state.output_cells.len(), MAX_PENDING_EXECUTED_TOOL_CALLS);
    }

    let mut items = [exec_input("bounded-output"), exec_output("bounded-output")];
    let mut retry_cache = HashMap::new();
    recorder.finish_cell_recording(&cell_id);
    recorder.attach_pending_to_prompt(&mut items, &mut retry_cache);

    assert_eq!(
        items[1]
            .executed_tool_call_metadata()
            .and_then(|metadata| metadata.tool_calls_complete),
        None,
    );
    let calls = items[1]
        .executed_tool_call_metadata()
        .and_then(|metadata| metadata.executed_tool_calls.as_ref())
        .expect("bounded nested calls must attach to their own output");
    assert_eq!(calls.len(), MAX_PENDING_EXECUTED_TOOL_CALLS + 1);
    assert_eq!(
        serde_json::to_value(calls.last().expect("overflow marker must be retained"))
            .expect("nested overflow marker must serialize"),
        json!({
            "name": "nested_tool",
            "arguments": {
                "_codex_executed_tool_call_truncated": {
                    "original_bytes": 2,
                    "max_bytes": 0,
                },
            },
        }),
    );
    let expected_calls = calls.clone();

    {
        let state = recorder.lock_state();
        let state = state.as_ref().unwrap();
        assert!(state.pending_wrapper_origins.is_empty());
        assert_eq!(state.pending_nested_calls, 0);
        assert!(!state.cells.contains_key(&cell_id));
        assert!(state.cells.len() <= MAX_PENDING_EXECUTED_TOOL_CALLS);
        assert_eq!(retry_cache.len(), 1);
    }

    let mut replayed_items = [exec_output("bounded-output")];
    let mut replay_retry_cache = HashMap::new();
    assert!(recorder.attach_pending_to_prompt(&mut replayed_items, &mut replay_retry_cache));
    assert_eq!(
        replayed_items[0]
            .executed_tool_call_metadata()
            .and_then(|metadata| metadata.executed_tool_calls.as_ref()),
        Some(&expected_calls),
    );

    let mut compacted_retry_cache = HashMap::new();
    assert!(!recorder.attach_pending_to_prompt(&mut [], &mut compacted_retry_cache));
    recorder.finish_cell_recording(&cell_id);
    let state = recorder.lock_state();
    let state = state.as_ref().unwrap();
    assert!(state.retained_calls.is_empty());
    assert!(!state.cells.contains_key(&cell_id));
}

#[test]
fn tool_call_completeness_requires_finished_lossless_recording() {
    for scenario in ["unfinished", "unobserved", "late_call"] {
        let recorder = new_recorder(InitialHistory::Forked(Vec::new()));
        let cell_id = CellId::new(scenario.to_string());
        if scenario == "unobserved" {
            recorder.register_cell(&cell_id, "output");
        } else {
            recorder.start_cell(&cell_id, "output");
        }
        if scenario == "late_call" {
            recorder.finish_cell_recording(&cell_id);
        }
        if scenario != "unfinished" {
            recorder.record_nested_tool_call(
                cell_id.clone(),
                "nested-call".into(),
                ExecutedToolCall::new("nested_tool".to_string(), json!({})),
                /*original_bytes*/ 2,
            );
        }
        if scenario != "unfinished" {
            recorder.finish_cell_recording(&cell_id);
        }

        let mut items = [exec_input("output"), exec_output("output")];
        recorder.attach_pending_to_prompt(&mut items, &mut HashMap::new());
        assert_eq!(
            items[1]
                .executed_tool_call_metadata()
                .and_then(|metadata| metadata.tool_calls_complete),
            None,
            "{scenario} must not claim complete recording",
        );
    }
}

#[test]
fn finished_empty_tool_inventory_survives_request_retries() {
    let recorder = new_recorder(InitialHistory::New);
    let cell_id = CellId::new("empty-cell".to_string());
    recorder.start_cell(&cell_id, "output");
    recorder.finish_cell_recording(&cell_id);
    let mut retry_cache = HashMap::new();
    for _ in 0..2 {
        let mut items = [exec_input("output"), exec_output("output")];
        assert!(recorder.attach_pending_to_prompt(&mut items, &mut retry_cache));
        assert!(!has_direct_call_metadata(&items[1]));
        assert_eq!(
            serde_json::to_value(items[1].executed_tool_call_metadata()).unwrap(),
            json!({
                "executed_tool_calls": [],
                "tool_calls_complete": true,
                "cell_id": "output",
            }),
        );
    }
}

#[test]
fn empty_inventory_revalidates_history_on_retry() {
    for scenario in ["wrong_input", "duplicate_output", "late_call"] {
        let recorder = new_recorder(InitialHistory::New);
        let cell = CellId::new("empty-cell".to_string());
        recorder.start_cell(&cell, "exec");
        recorder.finish_cell_recording(&cell);
        let mut retry_cache = HashMap::new();
        let mut prompt = vec![exec_input("exec"), exec_output("exec")];
        recorder.attach_to_prompt(&mut prompt, &mut retry_cache);
        assert_eq!(tool_calls_complete(&prompt[1]), Some(true));
        match scenario {
            "wrong_input" => prompt[0] = wait_input("exec", &cell),
            "duplicate_output" => prompt.push(prompt[1].clone()),
            "late_call" => {
                record_nested_call(&recorder, &cell, "late");
            }
            _ => unreachable!(),
        }
        recorder.attach_to_prompt(&mut prompt, &mut retry_cache);
        assert_eq!(tool_calls_complete(&prompt[1]), None, "{scenario}");
    }
}

#[test]
fn empty_inventory_wait_requires_a_fresh_session() {
    for (fresh, pending_pressure) in [(true, false), (false, false), (true, true), (false, true)] {
        let history = if fresh {
            InitialHistory::New
        } else {
            InitialHistory::Forked(Vec::new())
        };
        let recorder = new_recorder(history);
        let cell = CellId::new("empty-cell".to_string());
        recorder.start_cell(&cell, "exec");
        let mut prompt = vec![exec_input("exec"), exec_output("exec")];
        let mut retry_cache = HashMap::new();
        recorder.attach_to_prompt(&mut prompt, &mut retry_cache);
        assert!(prompt[1].executed_tool_call_metadata().is_none());
        if pending_pressure {
            // Model a finished empty cell whose original output mapping was consumed.
            // Register another cell under pending-call pressure before its next wait.
            recorder.finish_cell_recording(&cell);
            let busy_cell = CellId::new("busy-cell".to_string());
            recorder.start_cell(&busy_cell, "busy-exec");
            for index in 0..MAX_PENDING_EXECUTED_TOOL_CALLS {
                record_nested_call(&recorder, &busy_cell, &format!("busy-{index}"));
            }
            {
                let state = recorder.lock_state();
                let state = state.as_ref().unwrap();
                assert_eq!(state.pending_nested_calls, MAX_PENDING_EXECUTED_TOOL_CALLS);
                assert!(state.cells.len() < MAX_PENDING_EXECUTED_TOOL_CALLS);
                assert!(!state.output_cells.values().any(|id| id == &cell));
                let empty = state.cells.get(&cell).unwrap();
                assert!(matches!(empty.completion, CellCompletion::Complete));
                assert!(empty.pending_calls.is_empty());
            }
            recorder.register_cell(&busy_cell, "busy-wait");
            recorder.finish_cell_recording(&busy_cell);
            let mut busy_prompt = vec![
                exec_input("busy-exec"),
                exec_output("busy-exec"),
                wait_input("busy-wait", &busy_cell),
                output("busy-wait"),
            ];
            recorder.attach_to_prompt(&mut busy_prompt, &mut HashMap::new());
        }
        recorder.register_cell(&cell, "wait");
        recorder.finish_cell_recording(&cell);
        prompt.extend([wait_input("wait", &cell), output("wait")]);
        recorder.attach_to_prompt(&mut prompt, &mut retry_cache);
        assert!(!has_direct_call_metadata(&prompt[3]));
        assert_eq!(
            tool_calls_complete(&prompt[3]),
            fresh.then_some(true),
            "fresh={fresh}, pending_pressure={pending_pressure}",
        );
        if fresh {
            assert_eq!(
                serde_json::to_value(prompt[3].executed_tool_call_metadata()).unwrap(),
                json!({"cell_id": "exec", "executed_tool_calls": [], "tool_calls_complete": true}),
            );
        }
    }
}

#[tokio::test]
async fn tool_call_completeness_survives_waits_without_changing_deltas() {
    let (session, step) = recording_context(ToolMode::CodeModeOnly).await;
    for truncated in [false, true] {
        let recorder = new_recorder(InitialHistory::New);
        let cell_id = CellId::new("multi-wait".to_string());
        recorder.start_cell(&cell_id, "exec");
        let mut history = Vec::new();
        let mut expected = Vec::new();
        let mut retry_cache = HashMap::new();
        for (index, call_id) in ["exec", "wait-1", "wait-2", "wait-3"]
            .into_iter()
            .enumerate()
        {
            if index > 0 {
                recorder.record_tool_call(
                    &session,
                    &ToolCall {
                        tool_name: codex_tools::ToolName::plain(
                            crate::tools::code_mode::WAIT_TOOL_NAME,
                        ),
                        call_id: call_id.into(),
                        payload: ToolPayload::Function {
                            arguments: json!({"cell_id": cell_id.as_str()}).to_string(),
                        },
                        encrypted_function_args: None,
                        native_call: None,
                    },
                    &ToolCallSource::Direct,
                    &step,
                );
                recorder.register_cell(&cell_id, call_id);
            }
            let input = if index == 0 {
                exec_input(call_id)
            } else {
                wait_input(call_id, &cell_id)
            };
            let mut expected_output = if index == 0 {
                exec_output(call_id)
            } else {
                output(call_id)
            };
            history.push(input.clone());
            history.push(expected_output.clone());
            expected.push(input);
            if index < 2 {
                // Identical calls are distinct submissions; truncation stays sticky across waits.
                let original_bytes = if truncated && index == 1 { 9_000 } else { 2 };
                let call = if truncated && index == 1 {
                    ExecutedToolCall::truncated(
                        "nested_tool".to_string(),
                        original_bytes,
                        /*max_bytes*/ 8_192,
                    )
                } else {
                    ExecutedToolCall::new("nested_tool".to_string(), json!({}))
                };
                recorder.record_nested_tool_call(
                    cell_id.clone(),
                    format!("nested-{index}").into(),
                    call.clone(),
                    original_bytes,
                );
                expected_output.append_executed_tool_calls(vec![call]);
            } else if index == 3 {
                recorder.finish_cell_recording(&cell_id);
            }
            if index < 2 || index == 3 {
                expected_output.set_tool_call_cell_id("exec");
            }
            if index == 3 {
                expected_output.mark_tool_calls_complete();
            }
            expected.push(expected_output);
            for _ in 0..2 {
                let mut prompt = history.clone();
                assert!(recorder.attach_pending_to_prompt(&mut prompt, &mut retry_cache));
                assert_eq!(prompt, expected);
            }
        }
        let independent = CellId::new("independent-runtime".to_string());
        recorder.start_cell(&independent, "independent-exec");
        record_nested_call(&recorder, &independent, "independent-call");
        recorder.finish_cell_recording(&independent);
        history.extend([
            exec_input("independent-exec"),
            exec_output("independent-exec"),
        ]);
        // Damaged deltas revoke their terminal sibling, not an independent cell.
        history[2] = wait_input("wait-1", &independent);
        history[0] = wait_input("exec", &independent);
        recorder.attach_pending_to_prompt(&mut history, &mut retry_cache);
        assert_eq!(tool_calls_complete(&history[7]), None);
        assert_eq!(tool_calls_complete(&history[9]), Some(true));

        let state = recorder.lock_state();
        let state = state.as_ref().unwrap();
        assert!(state.cells.is_empty());
        assert_eq!(state.pending_nested_calls, 0);
    }
}

#[test]
fn paginated_history_allows_fresh_origins_but_rejects_known_ids() {
    for origin in ["fresh-exec", "old-exec"] {
        let history = InitialHistory::Forked(vec![
            RolloutItem::SessionMeta(Box::new(SessionMetaLine {
                meta: SessionMeta {
                    history_mode: ThreadHistoryMode::Paginated,
                    ..SessionMeta::default()
                },
                git: None,
            })),
            RolloutItem::ResponseItem(exec_input("old-exec").into()),
            RolloutItem::ResponseItem(exec_output("old-exec").into()),
        ]);
        let recorder = new_recorder(history);
        let cell = CellId::new("1".to_string());
        recorder.start_cell(&cell, origin);
        let call = record_nested_call(&recorder, &cell, "nested");
        recorder.finish_cell_recording(&cell);

        // The old call is only in inherited history, so duplicate prompt IDs cannot reject it.
        let mut prompt = [exec_input(origin), exec_output(origin)];
        recorder.attach_to_prompt(&mut prompt, &mut HashMap::new());
        assert_eq!(
            tool_calls_complete(&prompt[1]),
            (origin == "fresh-exec").then_some(true),
        );
        assert_eq!(
            prompt[1]
                .executed_tool_call_metadata()
                .unwrap()
                .executed_tool_calls,
            Some(vec![call]),
        );

        // Compaction may drop the input after the output has already been authenticated.
        let mut retry = [exec_output(origin)];
        recorder.attach_to_prompt(&mut retry, &mut HashMap::new());
        assert_eq!(retry[0], prompt[1]);
    }
}

#[test]
fn forked_wait_keeps_calls_without_completion() {
    let recorder = new_recorder(InitialHistory::Forked(vec![RolloutItem::ResponseItem(
        exec_input("old-exec").into(),
    )]));
    let cell = CellId::new("1".to_string());
    recorder.start_cell(&cell, "new-exec");
    let call = record_nested_call(&recorder, &cell, "nested");
    recorder.register_cell(&cell, "wait");
    recorder.finish_cell_recording(&cell);

    let mut prompt = [wait_input("wait", &cell), output("wait")];
    recorder.attach_to_prompt(&mut prompt, &mut HashMap::new());
    let mut expected = output("wait");
    expected.append_executed_tool_calls(vec![call]);
    expected.set_tool_call_cell_id("new-exec");
    assert_eq!(prompt[1], expected);

    let mut compacted = [output("wait")];
    recorder.attach_to_prompt(&mut compacted, &mut HashMap::new());
    assert_eq!(compacted[0], expected);
}

#[test]
fn wrapper_mismatch_cannot_become_complete_on_a_later_wait() {
    for scenario in [
        "missing_exec",
        "wrong_output",
        "wrong_wait_cell",
        "changed_exec",
    ] {
        let recorder = new_recorder(InitialHistory::New);
        let cell = CellId::new("runtime".to_string());
        recorder.start_cell(&cell, "exec");
        let call = record_nested_call(&recorder, &cell, "nested");
        let mut prompt = match scenario {
            "missing_exec" => vec![exec_output("exec")],
            "changed_exec" => vec![exec_input("exec"), exec_output("exec")],
            "wrong_wait_cell" => {
                recorder.register_cell(&cell, "first-wait");
                vec![
                    wait_input("first-wait", &CellId::new("other-runtime".to_string())),
                    output("first-wait"),
                ]
            }
            // An exec custom call cannot authenticate a function output with the same ID.
            _ => vec![exec_input("exec"), output("exec")],
        };
        recorder.attach_to_prompt(&mut prompt, &mut HashMap::new());
        assert_eq!(
            prompt
                .last()
                .unwrap()
                .executed_tool_call_metadata()
                .unwrap()
                .executed_tool_calls,
            Some(vec![call]),
        );
        if scenario == "changed_exec" {
            // Invalidate already-retained evidence while its cell is still active.
            prompt[0] = wait_input("exec", &cell);
            recorder.attach_to_prompt(&mut prompt, &mut HashMap::new());
        }

        recorder.register_cell(&cell, "last-wait");
        recorder.finish_cell_recording(&cell);
        let mut last = [wait_input("last-wait", &cell), output("last-wait")];
        recorder.attach_to_prompt(&mut last, &mut HashMap::new());
        assert_eq!(tool_calls_complete(&last[1]), None);
    }
}

#[test]
fn completeness_rejects_reused_origin() {
    let recorder = new_recorder(InitialHistory::New);
    let first = CellId::new("first-runtime".to_string());
    recorder.start_cell(&first, "reused-exec");
    record_nested_call(&recorder, &first, "nested-first");
    recorder.finish_cell_recording(&first);
    let mut original = [exec_input("reused-exec"), exec_output("reused-exec")];
    recorder.attach_pending_to_prompt(&mut original, &mut HashMap::new());
    assert_eq!(tool_calls_complete(&original[1]), Some(true));
    recorder.attach_pending_to_prompt(&mut [], &mut HashMap::new());

    let second = CellId::new("second-runtime".to_string());
    recorder.start_cell(&second, "reused-exec");
    record_nested_call(&recorder, &second, "nested-second");
    recorder.finish_cell_recording(&second);
    let mut prompt = [exec_input("reused-exec"), exec_output("reused-exec")];
    recorder.attach_to_prompt(&mut prompt, &mut HashMap::new());
    assert_eq!(tool_calls_complete(&prompt[1]), None);
}

#[test]
fn malformed_search_id_cannot_prove_a_later_exec_complete() {
    let recorder = new_recorder(InitialHistory::New);
    let malformed_search = serde_json::from_value(json!({
        "type": "tool_search_call", "call_id": "reused", "execution": "client",
        "arguments": {"query": 42},
    }))
    .expect("tool search response item");
    recorder.observe_non_dispatched_call(&malformed_search);

    let cell = CellId::new("later-runtime".to_string());
    recorder.start_cell(&cell, "reused");
    record_nested_call(&recorder, &cell, "nested");
    recorder.finish_cell_recording(&cell);
    let mut prompt = [exec_input("reused"), exec_output("reused")];
    recorder.attach_to_prompt(&mut prompt, &mut HashMap::new());
    assert_eq!(tool_calls_complete(&prompt[1]), None);
    assert!(prompt[1].executed_tool_call_metadata().is_some());
}

#[tokio::test]
async fn completeness_rejects_direct_id_collision_and_late_calls() {
    let (session, step) = recording_context(ToolMode::Direct).await;
    let recorder = new_recorder(InitialHistory::New);
    let cell = CellId::new("collision-runtime".to_string());
    recorder.start_cell(&cell, "exec-collision");
    recorder.record_tool_call(
        &session,
        &ToolCall {
            tool_name: codex_tools::ToolName::plain("direct_tool"),
            call_id: "exec-collision".into(),
            payload: ToolPayload::Function {
                arguments: "{}".to_string(),
            },
            encrypted_function_args: None,
            native_call: None,
        },
        &ToolCallSource::Direct,
        &step,
    );
    record_nested_call(&recorder, &cell, "nested");
    recorder.finish_cell_recording(&cell);
    let mut collision = [exec_input("exec-collision"), exec_output("exec-collision")];
    recorder.attach_to_prompt(&mut collision, &mut HashMap::new());
    assert_eq!(tool_calls_complete(&collision[1]), None);

    let recorder = new_recorder(InitialHistory::New);
    let cell = CellId::new("late-runtime".to_string());
    recorder.start_cell(&cell, "exec-late");
    record_nested_call(&recorder, &cell, "nested-first");
    recorder.finish_cell_recording(&cell);
    let mut first = [exec_input("exec-late"), exec_output("exec-late")];
    recorder.attach_to_prompt(&mut first, &mut HashMap::new());
    assert_eq!(tool_calls_complete(&first[1]), Some(true));
    record_nested_call(&recorder, &cell, "nested-late");
    let mut late = [exec_input("exec-late"), exec_output("exec-late")];
    recorder.attach_to_prompt(&mut late, &mut HashMap::new());
    assert_eq!(tool_calls_complete(&late[1]), None);
}

#[test]
fn large_wrapped_arguments_preserve_later_wait_completeness() {
    let recorder = new_recorder(InitialHistory::New);
    let cell = CellId::new("active-cell".to_string());
    recorder.start_cell(&cell, "exec");
    let arguments = json!({
        "_codex_executed_tool_call_truncated": true,
        "padding": "x".repeat(40 * 1024),
    });
    let (call, original_bytes) = recorded_call(&ToolCall {
        tool_name: codex_tools::ToolName::plain("nested_tool"),
        call_id: "nested".into(),
        payload: ToolPayload::Function {
            arguments: arguments.to_string(),
        },
        encrypted_function_args: None,
        native_call: None,
    });
    recorder.record_nested_tool_call(cell.clone(), "nested".into(), call, original_bytes);
    let mut initial = [exec_input("exec"), exec_output("exec")];
    recorder.attach_to_prompt(&mut initial, &mut HashMap::new());
    assert_eq!(
        initial[1]
            .executed_tool_call_metadata()
            .unwrap()
            .executed_tool_calls
            .as_ref()
            .unwrap(),
        &vec![ExecutedToolCall::new("nested_tool".to_string(), arguments)],
    );
    recorder.register_cell(&cell, "wait");
    recorder.finish_cell_recording(&cell);
    let mut wait = [wait_input("wait", &cell), output("wait")];
    recorder.attach_to_prompt(&mut wait, &mut HashMap::new());
    assert_eq!(tool_calls_complete(&wait[1]), Some(true));
}

#[test]
fn duplicate_pending_ids_do_not_consume_extra_capacity() {
    let recorder = new_recorder(InitialHistory::New);
    let cell = CellId::new("duplicate-cell".to_string());
    recorder.start_cell(&cell, "old-exec");
    for _ in 0..MAX_PENDING_EXECUTED_TOOL_CALLS {
        record_nested_call(&recorder, &cell, "duplicate");
    }
    {
        let state = recorder.lock_state();
        let state = state.as_ref().unwrap();
        assert_eq!(state.pending_nested_calls, 1);
        assert_eq!(state.cells[&cell].pending_calls.len(), 1);
    }
    recorder.start_cell(&cell, "new-exec");
    assert_eq!(
        recorder.lock_state().as_ref().unwrap().pending_nested_calls,
        0
    );
    record_nested_call(&recorder, &cell, "new");
    assert_eq!(
        recorder.lock_state().as_ref().unwrap().pending_nested_calls,
        1
    );
}

#[test]
fn reused_cell_does_not_attach_old_pending_calls_to_new_exec() {
    for previously_attached in [false, true] {
        let recorder = new_recorder(InitialHistory::New);
        let cell = CellId::new("reused-cell".to_string());
        recorder.start_cell(&cell, "old-exec");
        let old_call = record_truncated_call(&recorder, &cell, "old");
        let mut history = vec![exec_input("old-exec"), exec_output("old-exec")];
        let mut retry_cache = HashMap::new();
        if previously_attached {
            recorder.attach_pending_to_prompt(&mut history.clone(), &mut retry_cache);
        }

        recorder.start_cell(&cell, "new-exec");
        let new_call = record_nested_call(&recorder, &cell, "new");
        history.extend([exec_input("new-exec"), exec_output("new-exec")]);
        let mut expected = history.clone();
        if previously_attached {
            expected[1].append_executed_tool_calls(vec![old_call]);
            expected[1].set_tool_call_cell_id("old-exec");
        }
        expected[3].append_executed_tool_calls(vec![new_call]);
        expected[3].set_tool_call_cell_id("new-exec");
        recorder.attach_pending_to_prompt(&mut history, &mut retry_cache);
        assert_eq!(history, expected);
    }
}

#[test]
fn mapping_pressure_preserves_existing_cells_and_late_partial_records() {
    let recorder = new_recorder(InitialHistory::New);
    let late = CellId::new("late".to_string());
    recorder.register_cell(&late, "late-output");
    recorder.finish_cell_recording(&late);
    let late_call = record_nested_call(&recorder, &late, "late-call");

    let active = CellId::new("active".to_string());
    recorder.start_cell(&active, "active-output");
    let active_call = record_nested_call(&recorder, &active, "active-call");
    let finished = CellId::new("finished".to_string());
    recorder.start_cell(&finished, "finished-output");
    let finished_call = record_nested_call(&recorder, &finished, "finished-call");
    recorder.finish_cell_recording(&finished);
    let orphan = CellId::new("orphan".to_string());
    for index in 3..MAX_PENDING_EXECUTED_TOOL_CALLS {
        recorder.register_cell(&orphan, &format!("orphan-output-{index}"));
    }
    recorder.finish_cell_recording(&orphan);
    recorder.register_cell(&active, "active-pressure-output");

    // Callbacks can arrive after their orphan output mappings were reclaimed.
    for index in 0..MAX_PENDING_EXECUTED_TOOL_CALLS {
        record_nested_call(&recorder, &orphan, &format!("orphan-late-{index}"));
    }
    let fresh = CellId::new("fresh".to_string());
    recorder.start_cell(&fresh, "fresh-output");
    let fresh_call = record_nested_call(&recorder, &fresh, "fresh-call");
    recorder.finish_cell_recording(&fresh);

    let mut items = [
        exec_input("late-output"),
        exec_output("late-output"),
        exec_input("active-output"),
        exec_output("active-output"),
        exec_input("finished-output"),
        exec_output("finished-output"),
        exec_input("fresh-output"),
        exec_output("fresh-output"),
    ];
    let mut expected = items.clone();
    for (index, origin, call, complete) in [
        (1, None, late_call, false),
        (3, Some("active-output"), active_call, false),
        (5, Some("finished-output"), finished_call, true),
        (7, Some("fresh-output"), fresh_call, true),
    ] {
        expected[index].append_executed_tool_calls(vec![call]);
        if let Some(origin) = origin {
            expected[index].set_tool_call_cell_id(origin);
        }
        if complete {
            expected[index].mark_tool_calls_complete();
        }
    }
    recorder.attach_to_prompt(&mut items, &mut HashMap::new());
    assert_eq!(items, expected);
    assert_eq!(
        recorder.lock_state().as_ref().unwrap().pending_nested_calls,
        0
    );
}

#[test]
fn finished_cells_without_more_waits_do_not_block_new_calls() {
    let recorder = new_recorder(InitialHistory::Forked(Vec::new()));
    let call = ExecutedToolCall::new("nested_tool".to_string(), json!({}));
    for index in 0..MAX_PENDING_EXECUTED_TOOL_CALLS {
        let cell = CellId::new(format!("cell-{index}"));
        recorder.start_cell(&cell, cell.as_str());
        recorder.record_nested_tool_call(
            cell.clone(),
            format!("nested-{index}").into(),
            call.clone(),
            /*original_bytes*/ 2,
        );
        recorder.attach_pending_to_prompt(
            &mut [exec_input(cell.as_str()), exec_output(cell.as_str())],
            &mut HashMap::new(),
        );
        recorder.finish_cell_recording(&cell);
    }
    let fresh = CellId::new("fresh".to_string());
    recorder.start_cell(&fresh, "fresh-output");
    recorder.record_nested_tool_call(
        fresh.clone(),
        "fresh-call".into(),
        call.clone(),
        /*original_bytes*/ 2,
    );
    recorder.finish_cell_recording(&fresh);
    let mut expected = exec_output("fresh-output");
    expected.append_executed_tool_calls(vec![call]);
    expected.set_tool_call_cell_id("fresh-output");
    expected.mark_tool_calls_complete();
    let mut items = [exec_input("fresh-output"), exec_output("fresh-output")];
    assert!(recorder.attach_pending_to_prompt(&mut items, &mut HashMap::new()));
    assert_eq!(items, [exec_input("fresh-output"), expected]);
}

#[test]
fn wire_inventory_loss_keeps_later_wait_incomplete() {
    for (scenario, expect_complete) in [("arguments", true), ("name", false), ("removed", false)] {
        let recorder = new_recorder(InitialHistory::New);
        let cell = CellId::new("runtime-a".to_string());
        let unrelated = CellId::new("runtime-b".to_string());
        recorder.start_cell(&cell, "exec-a");
        record_nested_call(&recorder, &cell, "nested-a");
        recorder.start_cell(&unrelated, "exec-b");
        record_nested_call(&recorder, &unrelated, "nested-b");
        let mut original = [exec_input("exec-a"), exec_output("exec-a")];
        assert!(recorder.attach_pending_to_prompt(&mut original, &mut HashMap::new()));
        let mut bounded = original.clone();
        match scenario {
            "removed" => bounded[1].clear_executed_tool_calls(),
            "arguments" | "name" => {
                let ResponseItem::CustomToolCallOutput {
                    internal_chat_message_metadata_passthrough: Some(metadata),
                    ..
                } = &mut bounded[1]
                else {
                    panic!("expected exec output metadata");
                };
                let call = &mut metadata.executed_tool_calls.as_mut().expect("calls")[0];
                if scenario == "arguments" {
                    *call = ExecutedToolCall::truncated(
                        "nested_tool".to_string(),
                        /*original_bytes*/ 2,
                        /*max_bytes*/ 0,
                    );
                } else {
                    call.name = "another_tool".to_string();
                }
            }
            _ => unreachable!(),
        }
        recorder.invalidate_wire_inventory_loss(&original, &bounded);
        recorder.register_cell(&cell, "wait-a");
        recorder.finish_cell_recording(&cell);
        let mut terminal = [wait_input("wait-a", &cell), output("wait-a")];
        recorder.attach_pending_to_prompt(&mut terminal, &mut HashMap::new());
        assert_eq!(
            tool_calls_complete(&terminal[1]),
            expect_complete.then_some(true),
            "{scenario}"
        );

        // A different cell must not lose its completion marker.
        recorder.finish_cell_recording(&unrelated);
        let mut other = [exec_input("exec-b"), exec_output("exec-b")];
        assert!(recorder.attach_pending_to_prompt(&mut other, &mut HashMap::new()));
        assert_eq!(tool_calls_complete(&other[1]), Some(true), "{scenario}");
    }
}
