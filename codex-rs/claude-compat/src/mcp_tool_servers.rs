// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The server each MCP tool name the model sees belongs to. `mcp__<server>__<tool>` cannot be
//! split by its text when a server's name has `__` in it, and newer versions of Claude Code
//! (2.1.299) let `mcp__<server>` and `mcp__<server>__*` reach only the server named: the
//! rules look the server up here, and fall back to the first `__` for a tool not seen.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::PoisonError;

static SERVERS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

/// Records that the tool the model knows as `tool_name` (`mcp__...`) is `server`'s.
pub fn register_mcp_tool_server(tool_name: &str, server: &str) {
    let mut servers = SERVERS.lock().unwrap_or_else(PoisonError::into_inner);
    if servers.get(tool_name).map(String::as_str) != Some(server) {
        servers.insert(tool_name.to_string(), server.to_string());
    }
}

/// The server `tool_name` was registered for, when its name is the one the tool's name holds
/// after `mcp__` and before a `__`.
pub(crate) fn registered_server(tool_name: &str) -> Option<String> {
    let server = SERVERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(tool_name)
        .cloned()?;
    tool_name
        .strip_prefix("mcp__")?
        .strip_prefix(server.as_str())?
        .starts_with("__")
        .then_some(server)
}

#[cfg(test)]
mod tests {
    use super::register_mcp_tool_server;
    use super::registered_server;

    #[test]
    fn a_registered_tool_names_its_server() {
        register_mcp_tool_server("mcp__a__b__t", "a__b");
        assert_eq!(registered_server("mcp__a__b__t"), Some("a__b".to_string()));
        assert_eq!(registered_server("mcp__x__t"), None);
    }
}
