// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;

fn servers(value: Value) -> Vec<acp::McpServer> {
    serde_json::from_value(value).expect("MCP server fixture")
}

#[test]
fn stdio_and_http_servers_become_config_tables() {
    let overrides = config_overrides(&servers(json!([
        {
            "name": "files",
            "command": "/usr/bin/files-mcp",
            "args": ["--root", "/w"],
            "env": [{ "name": "TOKEN", "value": "abc" }],
        },
        {
            "type": "http",
            "name": "docs",
            "url": "https://example.com/mcp",
            "headers": [{ "name": "Authorization", "value": "Bearer x" }],
        },
    ])))
    .expect("supported servers");
    assert_eq!(
        overrides,
        HashMap::from([
            (
                "mcp_servers.files".to_string(),
                json!({
                    "command": "/usr/bin/files-mcp",
                    "args": ["--root", "/w"],
                    "env": { "TOKEN": "abc" },
                }),
            ),
            (
                "mcp_servers.docs".to_string(),
                json!({
                    "url": "https://example.com/mcp",
                    "http_headers": { "Authorization": "Bearer x" },
                }),
            ),
        ])
    );
}

#[test]
fn sse_servers_and_odd_names_are_refused() {
    let sse = config_overrides(&servers(json!([
        { "type": "sse", "name": "old", "url": "https://example.com/sse", "headers": [] },
    ])))
    .expect_err("SSE is refused");
    assert_eq!(sse.code, crate::jsonrpc::INVALID_PARAMS);

    let dotted = config_overrides(&servers(json!([
        { "name": "a.b", "command": "/bin/x", "args": [], "env": [] },
    ])))
    .expect_err("a dotted name is refused");
    assert_eq!(dotted.code, crate::jsonrpc::INVALID_PARAMS);
}

#[test]
fn no_servers_means_no_overrides() {
    assert_eq!(config_overrides(&[]).expect("empty"), HashMap::new());
}
