// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP`: how many times in a row a `Stop` or
//! `SubagentStop` hook may keep a turn from ending, and how many times in a row
//! `asyncRewake` hooks may wake the session, before the program stops honouring them.

use std::ffi::OsStr;

/// The variable that sets the cap.
pub const STOP_HOOK_BLOCK_CAP_ENV: &str = "CLAUDE_CODE_STOP_HOOK_BLOCK_CAP";

/// The cap where the variable is not set, or holds no whole number.
pub const DEFAULT_STOP_HOOK_BLOCK_CAP: u32 = 8;

/// The cap a value of the variable stands for: `None` for `0`, which turns the cap off, the
/// number for a whole number, and the default for anything else.
pub fn parse_stop_hook_block_cap(value: Option<&str>) -> Option<u32> {
    match value.map(str::trim).map(str::parse::<u32>) {
        Some(Ok(0)) => None,
        Some(Ok(cap)) => Some(cap),
        Some(Err(_)) | None => Some(DEFAULT_STOP_HOOK_BLOCK_CAP),
    }
}

/// The cap this process's environment sets; `None` where it is turned off.
pub fn stop_hook_block_cap() -> Option<u32> {
    parse_stop_hook_block_cap(std::env::var(STOP_HOOK_BLOCK_CAP_ENV).ok().as_deref())
}

/// The cap a set of environment variables sets, as a session's hook runtime holds them.
pub(crate) fn stop_hook_block_cap_in<K, V>(environment: &[(K, V)]) -> Option<u32>
where
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    let value = environment
        .iter()
        .rev()
        .find(|(name, _)| name.as_ref() == OsStr::new(STOP_HOOK_BLOCK_CAP_ENV))
        .and_then(|(_, value)| value.as_ref().to_str());
    parse_stop_hook_block_cap(value)
}

#[cfg(test)]
#[path = "block_cap_tests.rs"]
mod tests;
