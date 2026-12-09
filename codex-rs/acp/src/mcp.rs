// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! MCP servers a client passes with a session, as configuration overrides of the thread:
//! each becomes the `mcp_servers.<name>` table the settings file would hold.

use crate::jsonrpc::RpcError;
use agent_client_protocol_schema::v1 as acp;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;

/// Server names end up as one segment of a dotted configuration key.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn pairs<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> Value {
    Value::Object(
        entries
            .map(|(name, value)| (name.to_string(), Value::String(value.to_string())))
            .collect::<Map<String, Value>>(),
    )
}

/// Configuration overrides for the servers of `session/new`, `session/load` or
/// `session/resume`. Stdio and HTTP servers are supported; SSE is refused, as the
/// capabilities of `initialize` say.
pub(crate) fn config_overrides(
    servers: &[acp::McpServer],
) -> Result<HashMap<String, Value>, RpcError> {
    let mut overrides = HashMap::new();
    for server in servers {
        let (name, table) = match server {
            acp::McpServer::Stdio(stdio) => (
                stdio.name.as_str(),
                json!({
                    "command": stdio.command.to_string_lossy(),
                    "args": stdio.args,
                    "env": pairs(
                        stdio
                            .env
                            .iter()
                            .map(|variable| (variable.name.as_str(), variable.value.as_str())),
                    ),
                }),
            ),
            acp::McpServer::Http(http) => (
                http.name.as_str(),
                json!({
                    "url": http.url,
                    "http_headers": pairs(
                        http.headers
                            .iter()
                            .map(|header| (header.name.as_str(), header.value.as_str())),
                    ),
                }),
            ),
            _ => {
                return Err(RpcError::invalid_params(
                    "only stdio and HTTP MCP servers are supported",
                ));
            }
        };
        if !valid_name(name) {
            return Err(RpcError::invalid_params(format!(
                "MCP server name `{name}` may only contain letters, digits, `_` and `-`"
            )));
        }
        overrides.insert(format!("mcp_servers.{name}"), table);
    }
    Ok(overrides)
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
