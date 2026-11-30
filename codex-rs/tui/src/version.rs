// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: the header also shows the version reported to the service

use std::sync::OnceLock;

/// The current Codex CLI version as embedded at compile time.
pub const CODEX_CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The version shown in the session header: the build's own and, when this process reports
/// another to the service (`[version]` of `ccn-config.toml`), that one beside it, as
/// `0.0.0, reporting 0.172.0`. Read after the language is chosen.
pub(crate) fn displayed_version() -> &'static str {
    static DISPLAYED_VERSION: OnceLock<String> = OnceLock::new();
    DISPLAYED_VERSION.get_or_init(|| {
        let reported = codex_http_client::reported_client_version();
        if reported == CODEX_CLI_VERSION {
            reported
        } else {
            let own = CODEX_CLI_VERSION;
            tr!("{own}, reporting {reported}", own, reported)
        }
    })
}
