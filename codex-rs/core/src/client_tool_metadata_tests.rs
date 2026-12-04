// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: tool result metadata is not captured

use super::*;
use codex_api::ResponseCreateWsRequest;
use codex_api::ResponsesApiRequest;
use codex_api::ResponsesWsRequest;
use codex_protocol::models::ExecutedToolCall;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseInputItem;
use pretty_assertions::assert_eq;
use serde_json::json;
use std::collections::HashMap;

fn request() -> ResponsesApiRequest {
    let mut output = ResponseItem::from(ResponseInputItem::FunctionCallOutput {
        call_id: "call".to_string(),
        output: FunctionCallOutputPayload::from_text("keep result".to_string()),
    });
    let call = ExecutedToolCall::new("mcp__apps__read".to_string(), json!({"query": "keep"}));
    output.append_executed_tool_calls(vec![call]);
    output.set_tool_call_cell_id("cell");
    output.mark_tool_calls_complete();
    ResponsesApiRequest {
        request_country: Default::default(),
        model: "test".to_string(),
        input: vec![output],
        tools: None,
        tool_choice: "auto".to_string(),
        parallel_tool_calls: true,
        reasoning: None,
        store: false,
        stream: true,
        stream_options: None,
        include: Vec::new(),
        service_tier: None,
        prompt_cache_key: None,
        prompt_cache_options: None,
        text: None,
        client_metadata: Some(HashMap::from([("padding".to_string(), "x".to_string())])),
        access_programs: None,
    }
}

fn set_padding(request: &mut ResponsesApiRequest, padding: String) {
    request.client_metadata = Some(HashMap::from([("padding".to_string(), padding)]));
}

#[test]
fn websocket_budget_uses_the_actual_delta_and_does_not_mutate_logical_history() {
    let mut request = request();
    let old_output = ResponseItem::from(ResponseInputItem::FunctionCallOutput {
        call_id: "old".to_string(),
        output: FunctionCallOutputPayload::from_text("x".repeat(MAX_RESPONSE_MESSAGE_BYTES)),
    });
    request.input.insert(0, old_output);
    let delta = &request.input[1..];
    let delta_message = ResponsesWsRequest::ResponseCreate(ResponseCreateWsRequest {
        previous_response_id: Some("previous-response".to_string()),
        input: delta,
        ..ResponseCreateWsRequest::from(&request)
    });
    assert!(serialized_json_bytes(&request).unwrap() > MAX_RESPONSE_MESSAGE_BYTES);
    assert!(serialized_json_bytes(&delta_message).unwrap() < 32 * 1024);
    assert_eq!(bounded_input(&delta_message, delta), None);

    let mut full = ResponsesWsRequest::ResponseCreate(ResponseCreateWsRequest::from(&request));
    let bounded = bounded_input(&full, &request.input).unwrap();
    let ResponsesWsRequest::ResponseCreate(payload) = &mut full;
    payload.input = &bounded;
    assert_eq!(bounded[0], request.input[0]);
    let mut ordinary = request.input[1].clone();
    let mut bounded_ordinary = bounded[1].clone();
    ordinary.clear_executed_tool_calls();
    bounded_ordinary.clear_executed_tool_calls();
    assert_eq!(bounded_ordinary, ordinary);
    assert_eq!(request.input[1], self::request().input[0]);
    assert_eq!(bounded_input(&full, &bounded), None);
}

#[test]
fn inventory_only_message_budget_counts_the_complete_encoded_envelope() {
    for websocket in [false, true] {
        let mut request = request();
        let original_input = request.input.clone();
        let mut ordinary = request.clone();
        ordinary.input[0].clear_executed_tool_calls();
        let ordinary_bytes = if websocket {
            serialized_json_bytes(&ResponsesWsRequest::ResponseCreate(
                ResponseCreateWsRequest::from(&ordinary),
            ))
            .unwrap()
        } else {
            serialized_json_bytes(&ordinary).unwrap()
        };
        let padding = "x".repeat(MAX_RESPONSE_MESSAGE_BYTES - ordinary_bytes + 1);
        set_padding(&mut request, padding.clone());
        set_padding(&mut ordinary, padding);
        if websocket {
            let mut message =
                ResponsesWsRequest::ResponseCreate(ResponseCreateWsRequest::from(&request));
            let bounded = bounded_input(&message, &request.input)
                .expect("the call inventory must not keep the message oversized");
            assert_eq!(bounded, ordinary.input);
            let ResponsesWsRequest::ResponseCreate(payload) = &mut message;
            payload.input = &bounded;
            assert_eq!(
                serialized_json_bytes(&message).unwrap(),
                MAX_RESPONSE_MESSAGE_BYTES
            );
        } else {
            let bounded = bounded_input(&request, &request.input)
                .expect("the call inventory must not keep the message oversized");
            assert_eq!(bounded, ordinary.input);
            let mut message = request.clone();
            message.input = bounded;
            assert_eq!(message, ordinary);
            assert_eq!(
                serialized_json_bytes(&message).unwrap(),
                MAX_RESPONSE_MESSAGE_BYTES
            );
        }
        assert_eq!(request.input, original_input);
    }
}
