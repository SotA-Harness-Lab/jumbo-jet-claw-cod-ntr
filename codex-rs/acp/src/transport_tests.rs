// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;
use serde_json::json;

fn drain(rx: &mut mpsc::UnboundedReceiver<String>) -> Vec<Value> {
    let mut lines = Vec::new();
    while let Ok(line) = rx.try_recv() {
        lines.push(serde_json::from_str(&line).expect("every queued line is JSON"));
    }
    lines
}

#[test]
fn outbound_keeps_order_and_numbers_requests() {
    let (outbound, mut rx) = Outbound::channel();
    outbound.notify("session/update", &json!({ "sessionId": "s" }));
    let first = outbound.request("session/request_permission", &json!({}));
    #[expect(
        clippy::redundant_clone,
        reason = "a clone shares the original's request numbers"
    )]
    let second = outbound
        .clone()
        .request("session/request_permission", &json!({}));
    outbound.respond(&json!(5), &json!({ "stopReason": "end_turn" }));
    outbound.respond_error(&json!(6), &RpcError::method_not_found("x/y"));

    assert_eq!((first, second), (Some(1), Some(2)));
    assert_eq!(
        drain(&mut rx),
        vec![
            json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s" } }),
            json!({ "jsonrpc": "2.0", "id": 1, "method": "session/request_permission", "params": {} }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "session/request_permission", "params": {} }),
            json!({ "jsonrpc": "2.0", "id": 5, "result": { "stopReason": "end_turn" } }),
            json!({
                "jsonrpc": "2.0",
                "id": 6,
                "error": { "code": -32601, "message": "Method not found: x/y" },
            }),
        ]
    );
}

#[tokio::test]
async fn writer_emits_one_line_per_message() {
    let (outbound, rx) = Outbound::channel();
    outbound.notify("a", &json!({ "text": "line one\nline two" }));
    outbound.notify("b", &json!({}));
    drop(outbound);

    let mut written = Vec::new();
    write_lines(rx, &mut written).await.expect("write");
    let text = String::from_utf8(written).expect("utf-8");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(text.ends_with('\n'));
    for line in lines {
        serde_json::from_str::<Value>(line).expect("each line is one JSON message");
    }
}

#[tokio::test]
async fn reader_forwards_messages_and_answers_garbage() {
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n",
        "\n",
        "garbage\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"session/cancel\",\"params\":{\"sessionId\":\"s\"}}\n",
    );
    let (outbound, mut out_rx) = Outbound::channel();
    let (incoming_tx, mut incoming_rx) = mpsc::unbounded_channel();
    read_lines(input.as_bytes(), incoming_tx, outbound).await;

    let mut messages = Vec::new();
    while let Some(message) = incoming_rx.recv().await {
        messages.push(message);
    }
    assert_eq!(
        messages,
        vec![
            Incoming::Request {
                id: json!(1),
                method: "initialize".to_string(),
                params: json!({}),
            },
            Incoming::Notification {
                method: "session/cancel".to_string(),
                params: json!({ "sessionId": "s" }),
            },
        ]
    );
    let replies = drain(&mut out_rx);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["id"], Value::Null);
    assert_eq!(replies[0]["error"]["code"], json!(-32700));
}
