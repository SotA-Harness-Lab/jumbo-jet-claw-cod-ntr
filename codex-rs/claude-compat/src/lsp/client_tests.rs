// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;

use pretty_assertions::assert_eq;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::io::DuplexStream;
use tokio::io::ReadHalf;
use tokio::io::WriteHalf;

use super::*;

/// The server's end of a connection: what the client sent is read here, and what is written
/// here the client reads.
struct Server {
    reader: BufReader<ReadHalf<DuplexStream>>,
    writer: WriteHalf<DuplexStream>,
}

impl Server {
    async fn receive(&mut self) -> Value {
        read_message(&mut self.reader)
            .await
            .expect("readable")
            .expect("a message")
    }

    async fn send(&mut self, message: Value) {
        let body = serde_json::to_vec(&message).expect("json");
        self.writer
            .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
            .await
            .expect("header");
        self.writer.write_all(&body).await.expect("body");
    }
}

fn connect() -> (Connection, Server) {
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (client_reader, client_writer) = tokio::io::split(client_end);
    let (server_reader, server_writer) = tokio::io::split(server_end);
    (
        Connection::new(client_reader, client_writer, None),
        Server {
            reader: BufReader::new(server_reader),
            writer: server_writer,
        },
    )
}

#[tokio::test]
async fn a_request_gets_the_result_with_its_id() {
    let (connection, mut server) = connect();
    let serve = tokio::spawn(async move {
        let request = server.receive().await;
        assert_eq!(request["method"], "textDocument/hover");
        assert_eq!(request["params"], json!({"x": 1}));
        // A notification and an unrelated answer in between are passed over.
        server
            .send(json!({"jsonrpc": "2.0", "method": "window/logMessage", "params": {}}))
            .await;
        server
            .send(json!({"jsonrpc": "2.0", "id": 999, "result": "other"}))
            .await;
        server
            .send(json!({"jsonrpc": "2.0", "id": request["id"], "result": {"contents": "hi"}}))
            .await;
        server
    });
    let result = connection
        .request("textDocument/hover", json!({"x": 1}), None)
        .await;
    assert_eq!(result, Ok(json!({"contents": "hi"})));
    drop(serve.await.expect("server"));
}

#[tokio::test]
async fn a_server_error_keeps_its_code() {
    let (connection, mut server) = connect();
    let serve = tokio::spawn(async move {
        let request = server.receive().await;
        server
            .send(json!({
                "jsonrpc": "2.0",
                "id": request["id"],
                "error": {"code": -32801, "message": "content modified"},
            }))
            .await;
        server
    });
    let result = connection.request("m", json!({}), None).await;
    assert_eq!(
        result,
        Err(RpcError {
            code: Some(-32801),
            message: "content modified".to_string()
        })
    );
    drop(serve.await.expect("server"));
}

#[tokio::test]
async fn the_servers_own_requests_are_answered() {
    let (connection, mut server) = connect();
    server
        .send(json!({
            "jsonrpc": "2.0",
            "id": "cfg",
            "method": "workspace/configuration",
            "params": {"items": [{"section": "a"}, {"section": "b"}]},
        }))
        .await;
    assert_eq!(
        server.receive().await,
        json!({"jsonrpc": "2.0", "id": "cfg", "result": [null, null]})
    );
    server
        .send(
            json!({"jsonrpc": "2.0", "id": 7, "method": "client/registerCapability", "params": {}}),
        )
        .await;
    // Refused as Claude Code's client refuses it, although servers make it unasked.
    assert_eq!(server.receive().await["error"]["code"], json!(-32601));
    server
        .send(json!({"jsonrpc": "2.0", "id": 8, "method": "window/showDocument", "params": {}}))
        .await;
    assert_eq!(server.receive().await["error"]["code"], json!(-32601));
    assert!(connection.is_open());
}

#[tokio::test]
async fn a_request_given_up_is_cancelled_and_a_closed_connection_fails_requests() {
    let (connection, mut server) = connect();
    let result = connection
        .request("slow", json!({}), Some(Duration::from_millis(20)))
        .await;
    assert_eq!(
        result,
        Err(RpcError {
            code: None,
            message: "no answer within 20ms".to_string()
        })
    );
    let request = server.receive().await;
    let cancel = server.receive().await;
    assert_eq!(cancel["method"], "$/cancelRequest");
    assert_eq!(cancel["params"]["id"], request["id"]);

    drop(server);
    let result = connection.request("after", json!({}), None).await;
    assert_eq!(result.map_err(|err| err.code), Err(None));
    // The end of the stream is noticed by the reading task.
    tokio::time::timeout(Duration::from_secs(5), async {
        while connection.is_open() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the connection closes");
}
