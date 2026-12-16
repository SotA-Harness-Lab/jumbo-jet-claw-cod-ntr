// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A fold's header in the rollout: applied where it is read, so the history rebuilt on a
//! resume, a fork or a rollback is the one the live session had at that point.

use super::*;

use codex_history::CodexHarnessMetadata;
use codex_history::HistoryFoldRecord;
use codex_history::ResponseItemEnvelope;
use codex_history::RolloutLine;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseItem;
use codex_protocol::protocol::ThreadHistoryMode;
use codex_protocol::protocol::ThreadRolledBackEvent;
use codex_protocol::protocol::TurnCompleteEvent;
use codex_protocol::protocol::UserMessageEvent;
use codex_thread_context_ids::ThreadContextIds;
use codex_utils_output_truncation::TruncationPolicy;
use pretty_assertions::assert_eq;

use crate::history_fold::fold_header;

const POLICY: TruncationPolicy = TruncationPolicy::Bytes(100_000);

fn message(role: &str, text: &str) -> ResponseItem {
    ResponseItem::Message {
        encrypted_content: None,
        status: None,
        id: None,
        role: role.to_string(),
        content: vec![if role == "assistant" {
            ContentItem::OutputText {
                text: text.to_string(),
                annotations: None,
                logprobs: None,
            }
        } else {
            ContentItem::InputText {
                text: text.to_string(),
            }
        }],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    }
}

fn call(call_id: &str) -> ResponseItem {
    ResponseItem::FunctionCall {
        encrypted_content: None,
        status: None,
        id: None,
        name: "Bash".to_string(),
        namespace: None,
        arguments: r#"{"command":"ls"}"#.to_string(),
        encrypted_function_args: None,
        call_id: call_id.to_string(),
        internal_chat_message_metadata_passthrough: None,
    }
}

fn output(call_id: &str, text: &str) -> ResponseItem {
    ResponseItem::FunctionCallOutput {
        id: None,
        call_id: Some(call_id.to_string()),
        name: None,
        namespace: None,
        output: FunctionCallOutputPayload::from_text(text.to_string()),
        internal_chat_message_metadata_passthrough: None,
    }
}

fn numbered(item: ResponseItem, sequence: u64) -> ResponseItemEnvelope {
    ResponseItemEnvelope {
        item,
        metadata: Some(CodexHarnessMetadata {
            history_sequence: Some(sequence),
            ..Default::default()
        }),
    }
}

fn header(number: u64, first: u64, last: u64, replaces: Vec<u64>) -> ResponseItemEnvelope {
    fold_header(
        HistoryFoldRecord {
            namespace: "000000aa".to_string(),
            number,
            first_sequence: first,
            last_sequence: last,
            replaces,
            skills: Vec::new(),
            topic: format!("fold {number}"),
            source_tokens: 100,
            summary_tokens: 10,
            call_id: None,
        },
        "listed the files; nothing failed",
    )
}

fn turn_started(turn_id: &str) -> RolloutItem {
    RolloutItem::EventMsg(EventMsg::TurnStarted(TurnStartedEvent {
        turn_attribution: None,
        turn_id: turn_id.to_string(),
        client_turn_id: None,
        root_turn_id: None,
        trace_id: None,
        started_at: None,
        model_context_window: Some(128_000),
        collaboration_mode_kind: ModeKind::Default,
    }))
}

fn turn_completed(turn_id: &str) -> RolloutItem {
    RolloutItem::EventMsg(EventMsg::TurnComplete(TurnCompleteEvent {
        root_turn_id: None,
        turn_id: turn_id.to_string(),
        client_turn_id: None,
        started_at: None,
        last_agent_message: None,
        error: None,
        completed_at: None,
        duration_ms: None,
        time_to_first_token_ms: None,
    }))
}

fn user_turn(turn_id: &str, text: &str, sequence: u64) -> Vec<RolloutItem> {
    vec![
        turn_started(turn_id),
        RolloutItem::EventMsg(EventMsg::UserMessage(UserMessageEvent {
            message: text.to_string(),
            ..Default::default()
        })),
        RolloutItem::ResponseItem(numbered(message("user", text), sequence)),
    ]
}

/// The items of the first turn: a question, two commands and their outputs, an answer.
fn first_turn_items() -> Vec<ResponseItemEnvelope> {
    vec![
        numbered(message("user", "look around"), 1),
        numbered(call("c1"), 2),
        numbered(output("c1", "a.txt b.txt"), 3),
        numbered(call("c2"), 4),
        numbered(output("c2", "ok"), 5),
        numbered(message("assistant", "two files"), 6),
    ]
}

/// Two turns; the second folds the commands of the first (`#2-#5`).
fn rollout() -> Vec<RolloutItem> {
    let mut items = vec![turn_started("t1")];
    items.push(RolloutItem::EventMsg(EventMsg::UserMessage(
        UserMessageEvent {
            message: "look around".to_string(),
            ..Default::default()
        },
    )));
    items.extend(
        first_turn_items()
            .into_iter()
            .map(RolloutItem::ResponseItem),
    );
    items.push(turn_completed("t1"));
    items.extend(user_turn("t2", "go on", 7));
    items.push(RolloutItem::ResponseItem(header(1, 2, 5, Vec::new())));
    items.push(RolloutItem::ResponseItem(numbered(
        message("assistant", "going on"),
        8,
    )));
    items.push(turn_completed("t2"));
    items
}

fn rebuild(items: &[RolloutItem]) -> Vec<ResponseItemEnvelope> {
    ContextManager::reconstruct_rollout(
        items,
        ThreadHistoryMode::Paginated,
        |ids| ContextManager::new(ids, /*retention*/ None),
        POLICY,
    )
    .history
}

fn sequences(items: &[ResponseItemEnvelope]) -> Vec<u64> {
    items
        .iter()
        .filter_map(|item| item.metadata.as_ref()?.history_sequence)
        .collect()
}

#[test]
fn a_fold_replaces_exactly_the_items_it_covers() {
    let history = rebuild(&rollout());
    assert_eq!(sequences(&history), vec![1, 2, 6, 7, 8]);
    assert_eq!(history[1], header(1, 2, 5, Vec::new()));
    // No call is left without its output, nor an output without its call.
    assert!(
        history.iter().all(|item| !matches!(
            item.item,
            ResponseItem::FunctionCall { .. } | ResponseItem::FunctionCallOutput { .. }
        )),
        "{history:?}"
    );
}

#[test]
fn the_rebuilt_history_equals_the_live_one() {
    let mut live = ContextManager::new(ThreadContextIds::for_thread(), /*retention*/ None);
    for item in first_turn_items() {
        live.replay_annotated_item(&item, POLICY);
    }
    live.replay_annotated_item(&numbered(message("user", "go on"), 7), POLICY);
    assert!(live.apply_fold(header(1, 2, 5, Vec::new())));
    live.replay_annotated_item(&numbered(message("assistant", "going on"), 8), POLICY);
    assert_eq!(live.into_annotated_items(), rebuild(&rollout()));
}

#[test]
fn a_fork_cut_before_the_fold_sees_the_items_unfolded() {
    let items = rollout();
    let fold_line = items
        .iter()
        .position(|item| matches!(item, RolloutItem::ResponseItem(envelope) if envelope.metadata.as_ref().is_some_and(|metadata| metadata.history_fold.is_some())))
        .expect("fold line");
    assert_eq!(
        sequences(&rebuild(&items[..fold_line])),
        vec![1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(sequences(&rebuild(&items[..=fold_line])), vec![1, 2, 6, 7]);
}

#[test]
fn a_rollback_of_the_turn_that_folded_restores_the_items() {
    let mut items = rollout();
    items.push(RolloutItem::EventMsg(EventMsg::ThreadRolledBack(
        ThreadRolledBackEvent { num_turns: 1 },
    )));
    assert_eq!(sequences(&rebuild(&items)), vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(rebuild(&items)[1].item, call("c1"));
}

#[test]
fn a_fold_may_cover_an_earlier_fold() {
    let mut items = rollout();
    items.extend(user_turn("t3", "and more", 9));
    items.push(RolloutItem::ResponseItem(header(2, 2, 6, vec![1])));
    let history = rebuild(&items);
    assert_eq!(sequences(&history), vec![1, 2, 7, 8, 9]);
    assert_eq!(history[1], header(2, 2, 6, vec![1]));
}

#[test]
fn the_fold_line_round_trips_and_an_older_reader_takes_it_for_a_message() {
    let line = RolloutLine {
        timestamp: "2026-12-10T00:00:00.000Z".to_string(),
        ordinal: Some(9),
        item: RolloutItem::ResponseItem(header(1, 2, 5, Vec::new())),
    };
    let json = serde_json::to_value(&line).expect("serialize");
    let decoded = codex_rollout::decode_rollout_line(json.clone()).expect("decode");
    let RolloutItem::ResponseItem(envelope) = decoded.item else {
        panic!("not a response item: {json}");
    };
    assert_eq!(envelope, header(1, 2, 5, Vec::new()));

    // A reader that knows no `history_fold` ignores the field, as this one ignores fields
    // it does not know: it reads an ordinary assistant message.
    let mut metadata = json["metadata"].clone();
    metadata["a_field_of_a_later_version"] = serde_json::json!({ "x": 1 });
    let read: CodexHarnessMetadata = serde_json::from_value(metadata).expect("unknown field");
    assert_eq!(read.history_sequence, Some(2));
    assert_eq!(json["payload"]["role"], "assistant");
}

fn reasoning(text: &str) -> ResponseItem {
    ResponseItem::Reasoning {
        id: None,
        summary: Vec::new(),
        content: None,
        encrypted_content: Some(text.to_string()),
        internal_chat_message_metadata_passthrough: None,
    }
}

fn fold_by_call(call_id: &str) -> ResponseItemEnvelope {
    let mut envelope = header(1, 2, 5, Vec::new());
    if let Some(fold) = envelope
        .metadata
        .as_mut()
        .and_then(|metadata| metadata.history_fold.as_mut())
    {
        fold.call_id = Some(call_id.to_string());
    }
    envelope
}

/// The first turn, a second one whose response is reasoning and a `fold_history` call, then
/// the fold, the call's output and the answer, as the rollout records them.
fn folded_by_a_call(more_of_the_response: Option<ResponseItem>) -> Vec<RolloutItem> {
    let mut items = vec![turn_started("t1")];
    items.extend(
        first_turn_items()
            .into_iter()
            .map(RolloutItem::ResponseItem),
    );
    items.push(turn_completed("t1"));
    items.extend(user_turn("t2", "fold it", 7));
    items.push(RolloutItem::ResponseItem(numbered(reasoning("why"), 8)));
    items.push(RolloutItem::ResponseItem(numbered(call("fold"), 9)));
    let mut next = 10;
    if let Some(item) = more_of_the_response {
        items.push(RolloutItem::ResponseItem(numbered(item, next)));
        next += 1;
    }
    items.push(RolloutItem::ResponseItem(fold_by_call("fold")));
    items.push(RolloutItem::ResponseItem(numbered(
        output("fold", "Folded 000000aa/2-5 as 000000aa/F1"),
        next,
    )));
    items.push(RolloutItem::ResponseItem(numbered(
        message("assistant", "folded"),
        next + 1,
    )));
    items.push(turn_completed("t2"));
    items
}

#[test]
fn a_fold_takes_its_call_out_with_the_reasoning_that_led_to_it() {
    let history = rebuild(&folded_by_a_call(None));
    assert_eq!(sequences(&history), vec![1, 2, 6, 7, 11], "{history:?}");
}

#[test]
fn reasoning_that_led_to_other_calls_too_stays() {
    let history = rebuild(&folded_by_a_call(Some(call("other"))));
    assert_eq!(
        sequences(&history),
        vec![1, 2, 6, 7, 8, 10, 12],
        "{history:?}"
    );
}

#[test]
fn usage_that_arrives_after_a_fold_covers_the_items_its_request_held() {
    let mut live = ContextManager::new(ThreadContextIds::for_thread(), /*retention*/ None);
    for item in first_turn_items() {
        live.replay_annotated_item(&item, POLICY);
    }
    live.replay_annotated_item(&numbered(message("user", "go on"), 7), POLICY);
    // The request holds #1-#7. While its response streams, a code-mode cell folds #2-#5 and
    // its output is recorded; then the response's usage arrives.
    let input_sequence = live.input_sequence();
    assert_eq!(input_sequence, 7);
    assert!(live.apply_fold(header(1, 2, 5, Vec::new())));
    let cell_output = output("c9", "cell output");
    live.replay_annotated_item(&numbered(cell_output.clone(), 8), POLICY);
    live.update_token_info(
        &codex_protocol::protocol::TokenUsage {
            total_tokens: 1_000,
            ..Default::default()
        },
        /*model_context_window*/ None,
        /*includes_reasoning*/ true,
        input_sequence,
    );
    // The usage covers #1-#7, now four items; the cell's output, which came after the request,
    // is still estimated.
    assert_eq!(
        live.get_total_token_usage(),
        1_000 + crate::context_manager::estimate_item_token_count(&cell_output)
    );
}
