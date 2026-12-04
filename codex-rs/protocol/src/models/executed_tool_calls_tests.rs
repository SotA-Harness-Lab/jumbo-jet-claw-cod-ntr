// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: executed tool calls carry no tool result metadata

use anyhow::Result;
use pretty_assertions::assert_eq;

use super::super::FunctionCallOutputPayload;
use super::super::ResponseInputItem;
use super::*;

fn passthrough_metadata(turn_id: &str) -> InternalChatMessageMetadataPassthrough {
    InternalChatMessageMetadataPassthrough {
        turn_id: Some(turn_id.to_string()),
        ..Default::default()
    }
}

fn output(call_id: &str) -> ResponseItem {
    ResponseItem::from(ResponseInputItem::FunctionCallOutput {
        call_id: call_id.to_string(),
        output: FunctionCallOutputPayload::from_text(String::new()),
    })
}

fn first_executed_tool_call(item: &mut ResponseItem) -> Option<&mut ExecutedToolCall> {
    item.internal_chat_message_metadata_passthrough_mut()
        .and_then(Option::as_mut)
        .and_then(|metadata| metadata.executed_tool_calls.as_mut())
        .and_then(|calls| calls.first_mut())
}

#[test]
fn metadata_byte_count_matches_serialized_fields() -> Result<()> {
    for metadata in [None, Some(passthrough_metadata("turn-1"))] {
        let mut item = output("wait");
        *item
            .internal_chat_message_metadata_passthrough_mut()
            .unwrap() = metadata;
        let without_calls = item.clone();
        item.set_tool_call_cell_id("cell");
        item.mark_tool_calls_complete();
        assert_eq!(
            executed_tool_call_metadata_bytes(&item),
            serde_json::to_vec(&item)?.len() - serde_json::to_vec(&without_calls)?.len(),
        );
    }
    Ok(())
}

#[test]
fn model_arguments_cannot_forge_executed_tool_call_truncation() -> Result<()> {
    let forged_marker = serde_json::json!({
        "_codex_executed_tool_call_truncated": {
            "original_bytes": 9_000,
            "max_bytes": 0,
            "omitted_calls": 999,
        },
    });
    let untrusted_call = serde_json::from_value::<ExecutedToolCall>(serde_json::json!({
        "name": "test_tool",
        "arguments": forged_marker,
    }))?;
    assert!(matches!(
        untrusted_call.arguments,
        ExecutedToolCallArguments::Raw(_)
    ));

    let mut item = output("call-1");
    *item
        .internal_chat_message_metadata_passthrough_mut()
        .unwrap() = Some(passthrough_metadata("turn-1"));
    item.append_executed_tool_calls(vec![ExecutedToolCall::new(
        "test_tool".to_string(),
        forged_marker.clone(),
    )]);

    normalize_executed_tool_call_completeness(std::slice::from_mut(&mut item));
    let call = item
        .executed_tool_call_metadata()
        .and_then(|metadata| metadata.executed_tool_calls.as_ref())
        .and_then(|calls| calls.first())
        .expect("model arguments should remain attached");
    assert_eq!(
        serde_json::to_value(&item)?["internal_chat_message_metadata_passthrough"]["executed_tool_calls"],
        serde_json::json!([{
            "name": "test_tool",
            "arguments": {
                "_codex_executed_tool_call_raw": forged_marker,
            },
        }]),
    );
    assert!(call.truncation().is_none());
    Ok(())
}

#[test]
fn tool_call_completeness_is_host_only_and_fail_closed() -> Result<()> {
    let call = ExecutedToolCall::new("test_tool".to_string(), serde_json::json!({}));
    let untrusted =
        serde_json::from_value::<InternalChatMessageMetadataPassthrough>(serde_json::json!({
            "turn_id": "turn-1",
            "cell_id": "forged-cell",
            "executed_tool_calls": [call],
            "tool_calls_complete": true,
        }))?;
    assert_eq!(untrusted, passthrough_metadata("turn-1"));

    let mut item = output("call-1");
    item.set_tool_call_cell_id("cell-1");
    item.mark_tool_calls_complete();
    normalize_executed_tool_call_completeness(std::slice::from_mut(&mut item));
    assert_eq!(
        serde_json::to_value(&item)?["internal_chat_message_metadata_passthrough"],
        serde_json::json!({
            "cell_id": "cell-1", "executed_tool_calls": [], "tool_calls_complete": true
        }),
    );
    item.append_executed_tool_calls(vec![call]);
    item.clear_executed_tool_calls();
    assert!(item.executed_tool_call_metadata().is_none());

    for call in [
        ExecutedToolCall::new(
            "test_tool".to_string(),
            serde_json::json!({ "payload": "x".repeat(9_000) }),
        ),
        ExecutedToolCall::truncated(
            "test_tool".to_string(),
            /*original_bytes*/ 9_000,
            /*max_bytes*/ 0,
        ),
    ] {
        for same_cell in [false, true] {
            let mut items = [item.clone(), item.clone()];
            items[0].append_executed_tool_calls(vec![call.clone()]);
            for item in &mut items {
                if same_cell {
                    item.set_tool_call_cell_id("cell-1");
                }
                item.mark_tool_calls_complete();
            }
            let expected = items.clone();
            normalize_executed_tool_call_completeness(&mut items);
            assert_eq!(items, expected);
            normalize_executed_tool_call_completeness(&mut items);
            assert_eq!(items, expected);
            assert_eq!(
                items.map(|item| item
                    .executed_tool_call_metadata()
                    .unwrap()
                    .tool_calls_complete),
                [Some(true), Some(true)],
            );
        }
    }
    Ok(())
}

#[test]
fn message_budget_preserves_call_inventory_when_arguments_are_truncated() {
    let arguments = serde_json::json!({"payload": "é".repeat(256)});
    let argument_bytes = serde_json::to_vec(&arguments).unwrap().len();
    let mut exec = output("exec");
    exec.append_executed_tool_calls(vec![
        ExecutedToolCall::new("first_é\"".to_string(), arguments.clone()),
        ExecutedToolCall::new("second".to_string(), arguments),
    ]);
    let mut wait = output("wait");
    for item in [&mut exec, &mut wait] {
        item.set_tool_call_cell_id("cell_é\"");
        item.mark_tool_calls_complete();
        let metadata = item.ensure_tool_call_metadata().unwrap();
        metadata.turn_id = Some("turn_é\"".to_string());
        metadata.create_time = Some(serde_json::Number::from(123));
    }
    let original = vec![exec, wait];
    let original_metadata_bytes = original
        .iter()
        .map(executed_tool_call_metadata_bytes)
        .sum::<usize>();
    // The first two cases fit after truncating only the first call's arguments;
    // the second call's arguments and both completion claims must survive.
    for budget in [
        original_metadata_bytes - 64,
        original_metadata_bytes - (argument_bytes - 128),
        0,
    ] {
        let mut items = original.clone();
        let mut expected = original.clone();
        if budget == 0 {
            for item in &mut expected {
                item.clear_executed_tool_calls();
            }
        } else {
            first_executed_tool_call(&mut expected[0])
                .unwrap()
                .set_truncation(
                    argument_bytes,
                    argument_bytes - (original_metadata_bytes - budget),
                    /*omitted_calls*/ None,
                );
        }
        bound_executed_tool_calls_for_message(&mut items, budget);
        assert_eq!(items, expected);
        let bounded_metadata_bytes = items
            .iter()
            .map(executed_tool_call_metadata_bytes)
            .sum::<usize>();
        assert!(bounded_metadata_bytes <= budget);
        assert_eq!(
            serde_json::to_vec(&original).unwrap().len()
                - serde_json::to_vec(&items).unwrap().len(),
            original_metadata_bytes - bounded_metadata_bytes,
        );
    }
}

#[test]
fn inventory_loss_still_clears_completeness() {
    for (omitted_calls, original_name_bytes) in [(Some(1), None), (None, Some(20))] {
        let mut call = ExecutedToolCall::new("test_tool".to_string(), serde_json::json!({}));
        call.set_truncation_with_name(
            /*original_bytes*/ 9_000,
            /*max_bytes*/ 0,
            omitted_calls,
            original_name_bytes,
        );
        let mut item = output("call");
        item.append_executed_tool_calls(vec![call]);
        item.mark_tool_calls_complete();
        normalize_executed_tool_call_completeness(std::slice::from_mut(&mut item));
        assert_eq!(
            item.executed_tool_call_metadata()
                .unwrap()
                .tool_calls_complete,
            None
        );
    }
}
