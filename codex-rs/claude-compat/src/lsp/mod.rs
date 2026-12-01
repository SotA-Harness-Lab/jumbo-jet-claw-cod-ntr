// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Language servers of Claude Code plugins: reading their declarations (`.lsp.json`,
//! `lspServers` of `plugin.json`), starting them and talking to them.
//!
//! Codex has no language server support of its own, so unlike the rest of this crate the
//! servers are run here: a server is a child process of this program, started when a file
//! it handles is first asked about, spoken to over its standard input and output (JSON-RPC
//! with `Content-Length` framing) and ended with the session that started it. Like an MCP
//! server it runs outside the sandbox, with the user's environment.
//!
//! What uses them is the `LSP` tool (`tools::lsp` for its text, `core/src/tools/claude/lsp.rs`
//! for the call). What a server reports about the files it was sent (its diagnostics) is
//! kept for the model, which is told after its next tool call.

mod client;
mod config;
mod diagnostics;
mod gitignore;
mod manager;

pub use client::RpcError;
pub use config::LspServerConfig;
pub use config::plugin_lsp_servers;
pub use diagnostics::DiagnosticsReport;
pub use gitignore::git_ignored_paths;
pub use manager::LspManager;
pub use manager::MAX_FILE_BYTES;
pub use manager::RequestError;

/// The `file://` URI of an absolute path, as the servers are given it.
pub fn file_uri(path: &std::path::Path) -> String {
    manager::file_uri(path)
}
