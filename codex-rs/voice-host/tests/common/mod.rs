// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code; removed the Bazel branches

//! Launches the helper built for the current test run.

use anyhow::Result;
use codex_utils_cargo_bin::cargo_bin;
use tokio::process::Command;

pub(crate) fn voice_host_command() -> Result<Command> {
    Ok(Command::new(cargo_bin("codex-voice-host")?))
}
