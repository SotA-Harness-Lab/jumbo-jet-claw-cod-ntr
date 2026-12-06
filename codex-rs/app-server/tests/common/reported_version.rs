// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::io;
use std::path::Path;

use codex_claude_compat::MOD_CONFIG_FILE;

/// The version a test home reports to the service.
pub const TEST_REPORTED_VERSION: &str = "0.0.0";

/// Records the version to report in `ccn-config.toml` of `codex_home`, so that a start from a
/// terminal (a test driving the program through a PTY) neither asks whether to look the latest
/// release up nor waits for it. Keeps what the file already holds.
pub fn write_reported_version(codex_home: &Path) -> io::Result<()> {
    let path = codex_home.join(MOD_CONFIG_FILE);
    let existing = match std::fs::read_to_string(&path) {
        Ok(existing) => existing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if existing.lines().any(|line| line.trim() == "[version]") {
        return Ok(());
    }
    std::fs::create_dir_all(codex_home)?;
    let separator = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    std::fs::write(
        path,
        format!("{existing}{separator}[version]\noverride = \"{TEST_REPORTED_VERSION}\"\n"),
    )
}
