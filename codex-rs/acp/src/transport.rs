// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The stdio side of the agent: a reader that turns lines into [`Incoming`] messages and a
//! writer that owns stdout. Everything written to stdout goes through [`Outbound`], in the
//! order it was queued, so a prompt's updates always precede its response.

use crate::jsonrpc;
use crate::jsonrpc::Incoming;
use crate::jsonrpc::RpcError;
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;
use tokio::io::AsyncBufRead;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tracing::error;
use tracing::warn;

/// Queue of lines for the peer. Cloning shares the queue and the request id counter.
#[derive(Clone)]
pub(crate) struct Outbound {
    lines: mpsc::UnboundedSender<String>,
    next_request_id: Arc<AtomicI64>,
}

impl Outbound {
    pub(crate) fn channel() -> (Self, mpsc::UnboundedReceiver<String>) {
        let (lines, rx) = mpsc::unbounded_channel();
        (
            Self {
                lines,
                next_request_id: Arc::new(AtomicI64::new(1)),
            },
            rx,
        )
    }

    fn send(&self, line: String) {
        // The writer is gone only while the process shuts down.
        let _ = self.lines.send(line);
    }

    pub(crate) fn notify<T: Serialize>(&self, method: &str, params: &T) {
        match serde_json::to_value(params) {
            Ok(params) => self.send(jsonrpc::encode_notification(method, params)),
            Err(err) => error!("failed to encode `{method}` notification: {err}"),
        }
    }

    pub(crate) fn respond<T: Serialize>(&self, id: &Value, result: &T) {
        match serde_json::to_value(result) {
            Ok(result) => self.send(jsonrpc::encode_response(id, result)),
            Err(err) => self.respond_error(
                id,
                &RpcError::internal(format!("failed to encode the response: {err}")),
            ),
        }
    }

    pub(crate) fn respond_error(&self, id: &Value, error: &RpcError) {
        self.send(jsonrpc::encode_error(id, error));
    }

    /// Sends a request to the peer and returns the id its response will carry.
    pub(crate) fn request<T: Serialize>(&self, method: &str, params: &T) -> Option<i64> {
        let params = match serde_json::to_value(params) {
            Ok(params) => params,
            Err(err) => {
                error!("failed to encode `{method}` request: {err}");
                return None;
            }
        };
        let id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        self.send(jsonrpc::encode_request(id, method, params));
        Some(id)
    }
}

/// Writes queued lines until every [`Outbound`] is dropped, flushing after each one.
pub(crate) async fn write_lines<W>(
    mut lines: mpsc::UnboundedReceiver<String>,
    mut writer: W,
) -> std::io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    while let Some(line) = lines.recv().await {
        writer.write_all(line.as_bytes()).await?;
        writer.write_all(b"\n").await?;
        writer.flush().await?;
    }
    writer.flush().await
}

/// Reads lines until end of input. A line that is not a JSON-RPC message is answered with the
/// matching error and reading goes on. Dropping `incoming` at the end tells the agent to exit.
pub(crate) async fn read_lines<R>(
    reader: R,
    incoming: mpsc::UnboundedSender<Incoming>,
    outbound: Outbound,
) where
    R: AsyncBufRead + Unpin,
{
    let mut lines = reader.lines();
    loop {
        let line = match lines.next_line().await {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(err) => {
                warn!("failed to read from stdin: {err}");
                break;
            }
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        for message in jsonrpc::parse_line(line) {
            match message {
                Ok(message) => {
                    if incoming.send(message).is_err() {
                        return;
                    }
                }
                Err(rejected) => outbound.respond_error(&rejected.id, &rejected.error),
            }
        }
    }
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
