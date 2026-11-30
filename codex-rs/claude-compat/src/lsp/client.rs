// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A JSON-RPC connection to one language server over a pair of byte streams (the server's
//! standard input and output), with the `Content-Length` framing of the Language Server
//! Protocol.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// The largest message read from a server; a larger one ends the connection.
const MAX_MESSAGE_BYTES: usize = 256 * 1024 * 1024;
/// JSON-RPC's code for a method the receiver does not have.
const METHOD_NOT_FOUND: i64 = -32601;
/// Requests a server makes that are answered with success and nothing else, since servers
/// make them whether or not the client announced the capability, and some stop working when
/// they are refused.
const ACKNOWLEDGED_REQUESTS: &[&str] = &[
    "client/registerCapability",
    "client/unregisterCapability",
    "window/workDoneProgress/create",
];

/// Why a request got no result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcError {
    /// The server's error code, `None` when the failure is the connection's.
    pub code: Option<i64>,
    pub message: String,
}

impl RpcError {
    fn connection(message: impl Into<String>) -> Self {
        Self {
            code: None,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

type Writer = Box<dyn AsyncWrite + Send + Unpin>;
/// What is done with a notification of the server: its method and parameters.
pub(crate) type NotificationHandler = Arc<dyn Fn(&str, &Value) + Send + Sync>;
type Pending = HashMap<i64, oneshot::Sender<Result<Value, RpcError>>>;

struct Shared {
    writer: tokio::sync::Mutex<Writer>,
    pending: Mutex<Pending>,
    closed: AtomicBool,
}

impl Shared {
    fn pending(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[expect(
        clippy::await_holding_invalid_type,
        reason = "a message's header and body are written as one, so the writer stays locked"
    )]
    async fn send(&self, message: &Value) -> io::Result<()> {
        let body = serde_json::to_vec(message)?;
        let mut writer = self.writer.lock().await;
        writer
            .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
            .await?;
        writer.write_all(&body).await?;
        writer.flush().await
    }

    /// Ends the connection: every request still waiting fails.
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        for (_, waiting) in self.pending().drain() {
            let _ = waiting.send(Err(RpcError::connection(
                "the server closed the connection",
            )));
        }
    }
}

/// One end of a connection to a language server.
pub(crate) struct Connection {
    shared: Arc<Shared>,
    next_id: AtomicI64,
    reader: JoinHandle<()>,
}

impl Connection {
    /// Starts reading the server's messages from `reader`; what is sent goes to `writer`.
    pub(crate) fn new(
        reader: impl AsyncRead + Send + Unpin + 'static,
        writer: impl AsyncWrite + Send + Unpin + 'static,
        on_notification: Option<NotificationHandler>,
    ) -> Self {
        let shared = Arc::new(Shared {
            writer: tokio::sync::Mutex::new(Box::new(writer)),
            pending: Mutex::new(HashMap::new()),
            closed: AtomicBool::new(false),
        });
        let reader = tokio::spawn(read_loop(
            BufReader::new(reader),
            Arc::clone(&shared),
            on_notification,
        ));
        Self {
            shared,
            next_id: AtomicI64::new(1),
            reader,
        }
    }

    /// Whether the server can still be spoken to.
    pub(crate) fn is_open(&self) -> bool {
        !self.shared.closed.load(Ordering::SeqCst)
    }

    /// Sends a request and waits for its result, at most `timeout`. A request given up
    /// (timed out, or its future dropped) is cancelled at the server.
    pub(crate) async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<Value, RpcError> {
        if !self.is_open() {
            return Err(RpcError::connection("the server is not running"));
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = oneshot::channel();
        self.shared.pending().insert(id, sender);
        let mut waiting = Waiting {
            shared: &self.shared,
            id,
            answered: false,
        };
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if let Err(err) = self.shared.send(&message).await {
            return Err(RpcError::connection(format!(
                "failed to write to the server: {err}"
            )));
        }
        let answer = match timeout {
            Some(timeout) => match tokio::time::timeout(timeout, receiver).await {
                Ok(answer) => answer,
                Err(_) => {
                    return Err(RpcError::connection(format!(
                        "no answer within {}ms",
                        timeout.as_millis()
                    )));
                }
            },
            None => receiver.await,
        };
        waiting.answered = true;
        answer.unwrap_or_else(|_| Err(RpcError::connection("the server closed the connection")))
    }

    pub(crate) async fn notify(&self, method: &str, params: Value) -> Result<(), RpcError> {
        if !self.is_open() {
            return Err(RpcError::connection("the server is not running"));
        }
        self.shared
            .send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await
            .map_err(|err| RpcError::connection(format!("failed to write to the server: {err}")))
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.reader.abort();
        self.shared.close();
    }
}

/// A request waiting for its answer; dropped before the answer came, it is forgotten here
/// and cancelled at the server.
struct Waiting<'a> {
    shared: &'a Arc<Shared>,
    id: i64,
    answered: bool,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if self.answered || self.shared.pending().remove(&self.id).is_none() {
            return;
        }
        if self.shared.closed.load(Ordering::SeqCst) {
            return;
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let shared = Arc::clone(self.shared);
            let id = self.id;
            runtime.spawn(async move {
                let cancel =
                    json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": id}});
                let _ = shared.send(&cancel).await;
            });
        }
    }
}

async fn read_loop(
    mut reader: BufReader<impl AsyncRead + Unpin>,
    shared: Arc<Shared>,
    on_notification: Option<NotificationHandler>,
) {
    loop {
        let message = match read_message(&mut reader).await {
            Ok(Some(message)) => message,
            Ok(None) => break,
            Err(err) => {
                tracing::debug!("language server connection ended: {err}");
                break;
            }
        };
        let id = message.get("id").filter(|id| !id.is_null()).cloned();
        match (message.get("method").and_then(Value::as_str), id) {
            (Some(method), Some(id)) => {
                let answer = answer_request(method, message.get("params"), id);
                if shared.send(&answer).await.is_err() {
                    break;
                }
            }
            // A notification: logs, progress, diagnostics.
            (Some(method), None) => {
                if let Some(handle) = &on_notification {
                    handle(method, message.get("params").unwrap_or(&Value::Null));
                }
            }
            (None, Some(id)) => {
                let Some(waiting) = id.as_i64().and_then(|id| shared.pending().remove(&id)) else {
                    continue;
                };
                let result = match message.get("error") {
                    Some(error) => Err(RpcError {
                        code: error.get("code").and_then(Value::as_i64),
                        message: error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown error")
                            .to_string(),
                    }),
                    None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
                };
                let _ = waiting.send(result);
            }
            (None, None) => {}
        }
    }
    shared.close();
}

/// The answer to a request the server makes. `workspace/configuration` gets no settings
/// (`null` for each item asked about), as Claude Code answers it.
fn answer_request(method: &str, params: Option<&Value>, id: Value) -> Value {
    if method == "workspace/configuration" {
        let items = params
            .and_then(|params| params.get("items"))
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        return json!({"jsonrpc": "2.0", "id": id, "result": vec![Value::Null; items]});
    }
    if ACKNOWLEDGED_REQUESTS.contains(&method) {
        return json!({"jsonrpc": "2.0", "id": id, "result": null});
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": METHOD_NOT_FOUND, "message": format!("Unhandled method {method}")},
    })
}

/// Reads one message; `None` at the end of the stream.
async fn read_message(reader: &mut BufReader<impl AsyncRead + Unpin>) -> io::Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await? == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let length = length
        .filter(|length| *length <= MAX_MESSAGE_BYTES)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length"))?;
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
