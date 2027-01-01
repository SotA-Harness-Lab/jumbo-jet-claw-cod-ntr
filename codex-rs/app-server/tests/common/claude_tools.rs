// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::io;
use std::path::Path;

use codex_claude_compat::MOD_CONFIG_FILE;

/// Offers the model Claude Code's tool set in a server started on `codex_home`
/// (`[claude] tools = true` in `ccn-config.toml`). Keeps what the file already holds. The
/// server offers it only while `CCN_CLAUDE_COMPAT` is not `0`: a test that calls this starts
/// with `core_test_support::skip_if_claude_compat_off!()`.
pub fn write_claude_tools_on(codex_home: &Path) -> io::Result<()> {
    let path = codex_home.join(MOD_CONFIG_FILE);
    let existing = match std::fs::read_to_string(&path) {
        Ok(existing) => existing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if existing.lines().any(|line| line.trim() == "[claude]") {
        return Err(io::Error::other(format!(
            "{} already has a `[claude]` section",
            path.display()
        )));
    }
    std::fs::create_dir_all(codex_home)?;
    let separator = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    std::fs::write(
        path,
        format!("{existing}{separator}[claude]\ntools = true\n"),
    )
}
