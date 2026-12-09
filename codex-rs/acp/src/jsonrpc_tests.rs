// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;
use serde_json::json;

fn one(line: &str) -> Result<Incoming, Rejected> {
    let mut parsed = parse_line(line);
    assert_eq!(parsed.len(), 1);
    parsed.remove(0)
}

#[test]
fn request_keeps_its_id_and_params() {
    assert_eq!(
        one(r#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":1}}"#),
        Ok(Incoming::Request {
            id: json!(7),
            method: "initialize".to_string(),
            params: json!({ "protocolVersion": 1 }),
        })
    );
    assert_eq!(
        one(r#"{"jsonrpc":"2.0","id":"a-1","method":"session/list"}"#),
        Ok(Incoming::Request {
            id: json!("a-1"),
            method: "session/list".to_string(),
            params: Value::Null,
        })
    );
}

#[test]
fn message_without_id_is_a_notification() {
    assert_eq!(
        one(r#"{"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":"s"}}"#),
        Ok(Incoming::Notification {
            method: "session/cancel".to_string(),
            params: json!({ "sessionId": "s" }),
        })
    );
}

#[test]
fn response_carries_result_or_error() {
    assert_eq!(
        one(r#"{"jsonrpc":"2.0","id":3,"result":{"outcome":{"outcome":"cancelled"}}}"#),
        Ok(Incoming::Response {
            id: json!(3),
            result: Ok(json!({ "outcome": { "outcome": "cancelled" } })),
        })
    );
    assert_eq!(
        one(r#"{"jsonrpc":"2.0","id":3,"error":{"code":-32601,"message":"nope"}}"#),
        Ok(Incoming::Response {
            id: json!(3),
            result: Err(RpcError::new(METHOD_NOT_FOUND, "nope")),
        })
    );
    // A null result is a result.
    assert_eq!(
        one(r#"{"jsonrpc":"2.0","id":3,"result":null}"#),
        Ok(Incoming::Response {
            id: json!(3),
            result: Ok(Value::Null),
        })
    );
}

#[test]
fn malformed_lines_are_rejected_with_the_right_code() {
    let rejected = one("{not json").expect_err("parse error");
    assert_eq!(rejected.id, Value::Null);
    assert_eq!(rejected.error.code, PARSE_ERROR);

    let rejected = one(r#"{"id":1,"method":"initialize"}"#).expect_err("missing jsonrpc");
    assert_eq!(rejected.id, json!(1));
    assert_eq!(rejected.error.code, INVALID_REQUEST);

    let rejected = one(r#"{"jsonrpc":"2.0","id":1}"#).expect_err("neither request nor response");
    assert_eq!(rejected.id, json!(1));
    assert_eq!(rejected.error.code, INVALID_REQUEST);

    let rejected = one("42").expect_err("not an object");
    assert_eq!(rejected.error.code, INVALID_REQUEST);
}

#[test]
fn batch_yields_one_entry_per_message() {
    let parsed = parse_line(
        r#"[{"jsonrpc":"2.0","method":"a"},{"jsonrpc":"2.0","id":1,"method":"b"},{"id":2}]"#,
    );
    assert_eq!(parsed.len(), 3);
    assert!(matches!(parsed[0], Ok(Incoming::Notification { .. })));
    assert!(matches!(parsed[1], Ok(Incoming::Request { .. })));
    assert!(parsed[2].is_err());
}

#[test]
fn encoded_messages_are_single_lines_of_json_rpc() {
    let lines = [
        encode_request(1, "session/request_permission", json!({ "text": "a\nb" })),
        encode_notification("session/update", json!({ "sessionId": "s" })),
        encode_response(&json!("x"), json!({ "stopReason": "end_turn" })),
        encode_error(
            &json!(4),
            &RpcError::auth_required("Authentication required"),
        ),
    ];
    for line in &lines {
        assert!(!line.contains('\n'), "{line}");
        let value: Value = serde_json::from_str(line).expect("valid JSON");
        assert_eq!(value["jsonrpc"], json!("2.0"));
    }
    assert_eq!(
        serde_json::from_str::<Value>(&lines[0]).expect("valid JSON"),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "session/request_permission",
            "params": { "text": "a\nb" },
        })
    );
    assert_eq!(
        serde_json::from_str::<Value>(&lines[3]).expect("valid JSON"),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "error": { "code": -32000, "message": "Authentication required" },
        })
    );
}

#[test]
fn encoded_request_round_trips_through_the_parser() {
    let line = encode_request(9, "session/request_permission", json!({ "sessionId": "s" }));
    assert_eq!(
        one(&line),
        Ok(Incoming::Request {
            id: json!(9),
            method: "session/request_permission".to_string(),
            params: json!({ "sessionId": "s" }),
        })
    );
}
