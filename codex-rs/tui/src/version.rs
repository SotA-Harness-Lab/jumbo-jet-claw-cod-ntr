// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: the version shown in the header is the one reported to the service

use std::sync::OnceLock;

/// The current Codex CLI version as embedded at compile time.
pub const CODEX_CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The version shown in the session header: the one this process reports to the service
/// (`[version]` of `ccn-config.toml`), or else the build's own. Version checks between the CLI
/// and the background server keep comparing [`CODEX_CLI_VERSION`].
pub(crate) fn displayed_version() -> &'static str {
    static DISPLAYED_VERSION: OnceLock<String> = OnceLock::new();
    DISPLAYED_VERSION.get_or_init(codex_http_client::reported_client_version)
}
