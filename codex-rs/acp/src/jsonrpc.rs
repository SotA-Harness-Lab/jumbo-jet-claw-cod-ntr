// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! JSON-RPC 2.0 framing for ACP's stdio transport: one message per line, UTF-8, no embedded
//! newlines. Request ids are kept as the JSON values the peer sent, so a response echoes them
//! exactly.

use serde::Deserialize;
use serde::Serialize;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

pub(crate) const PARSE_ERROR: i64 = -32700;
pub(crate) const INVALID_REQUEST: i64 = -32600;
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
pub(crate) const INVALID_PARAMS: i64 = -32602;
pub(crate) const INTERNAL_ERROR: i64 = -32603;
/// ACP: the agent needs the user to sign in first.
pub(crate) const AUTH_REQUIRED: i64 = -32000;
/// ACP: a session or another resource the request names does not exist.
pub(crate) const RESOURCE_NOT_FOUND: i64 = -32002;

/// The `error` member of a JSON-RPC response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub(crate) fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub(crate) fn method_not_found(method: &str) -> Self {
        Self::new(METHOD_NOT_FOUND, format!("Method not found: {method}"))
    }

    pub(crate) fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(INVALID_PARAMS, message)
    }

    pub(crate) fn internal(message: impl Into<String>) -> Self {
        Self::new(INTERNAL_ERROR, message)
    }

    pub(crate) fn auth_required(message: impl Into<String>) -> Self {
        Self::new(AUTH_REQUIRED, message)
    }

    pub(crate) fn resource_not_found(message: impl Into<String>) -> Self {
        Self::new(RESOURCE_NOT_FOUND, message)
    }
}

/// A message read from the peer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Incoming {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
        params: Value,
    },
    Response {
        id: Value,
        result: Result<Value, RpcError>,
    },
}

/// A message that could not be read, with the id to answer under (`null` when it is unknown).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rejected {
    pub id: Value,
    pub error: RpcError,
}

/// Parses one line. A JSON array is read as a batch, so the result holds one entry per message.
pub(crate) fn parse_line(line: &str) -> Vec<Result<Incoming, Rejected>> {
    let value = match serde_json::from_str::<Value>(line) {
        Ok(value) => value,
        Err(err) => {
            return vec![Err(Rejected {
                id: Value::Null,
                error: RpcError::new(PARSE_ERROR, format!("Parse error: {err}")),
            })];
        }
    };
    match value {
        Value::Array(messages) if !messages.is_empty() => {
            messages.into_iter().map(parse_message).collect()
        }
        other => vec![parse_message(other)],
    }
}

fn parse_message(value: Value) -> Result<Incoming, Rejected> {
    let Value::Object(mut message) = value else {
        return Err(invalid_request(Value::Null, "a message must be an object"));
    };
    let id = message.remove("id");
    let reply_id = id.clone().unwrap_or(Value::Null);
    if let Some(id) = &id
        && !matches!(id, Value::Null | Value::Number(_) | Value::String(_))
    {
        return Err(invalid_request(
            Value::Null,
            "id must be a number, a string or null",
        ));
    }
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(invalid_request(reply_id, "jsonrpc must be \"2.0\""));
    }
    match message.remove("method") {
        Some(Value::String(method)) => {
            let params = message.remove("params").unwrap_or(Value::Null);
            Ok(match id {
                Some(id) => Incoming::Request { id, method, params },
                None => Incoming::Notification { method, params },
            })
        }
        Some(_) => Err(invalid_request(reply_id, "method must be a string")),
        None => parse_response(id, message),
    }
}

fn parse_response(
    id: Option<Value>,
    mut message: Map<String, Value>,
) -> Result<Incoming, Rejected> {
    let Some(id) = id else {
        return Err(invalid_request(
            Value::Null,
            "a message needs a method or an id",
        ));
    };
    if let Some(error) = message.remove("error").filter(|error| !error.is_null()) {
        let error = serde_json::from_value::<RpcError>(error)
            .unwrap_or_else(|err| RpcError::internal(format!("malformed error object: {err}")));
        return Ok(Incoming::Response {
            id,
            result: Err(error),
        });
    }
    match message.remove("result") {
        Some(result) => Ok(Incoming::Response {
            id,
            result: Ok(result),
        }),
        None => Err(invalid_request(id, "a response needs a result or an error")),
    }
}

fn invalid_request(id: Value, message: &str) -> Rejected {
    Rejected {
        id,
        error: RpcError::new(INVALID_REQUEST, format!("Invalid request: {message}")),
    }
}

/// Encodes a request to the peer. The line carries no newline.
pub(crate) fn encode_request(id: i64, method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

pub(crate) fn encode_notification(method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string()
}

pub(crate) fn encode_response(id: &Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

pub(crate) fn encode_error(id: &Value, error: &RpcError) -> String {
    let mut body = Map::new();
    body.insert("code".to_string(), Value::from(error.code));
    body.insert("message".to_string(), Value::from(error.message.clone()));
    if let Some(data) = &error.data {
        body.insert("data".to_string(), data.clone());
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": body }).to_string()
}

#[cfg(test)]
#[path = "jsonrpc_tests.rs"]
mod tests;
