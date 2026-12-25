// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The version range of a plugin dependency, checked as Claude Code checks it when it loads
//! plugins: an npm range (`~2.1.0`, `^2.0`, `>=1.4 <2`, `=2.1.0`) against the version of
//! the installed dependency.

use crate::semver_range;

/// Whether `version` is inside `range`; `None` when the range cannot be read, which
/// includes a range that names a pre-release (`^2.0.0-0`). A version that is not a
/// semantic version is inside no range, and neither is a pre-release version, which npm
/// lets into a range only when the range names a pre-release.
pub fn in_range(range: &str, version: &str) -> Option<bool> {
    let Some((version, pre_release)) = parse_version(version) else {
        // Whether the range can be read does not depend on the version.
        return semver_range::satisfies((0, 0, 0), range).map(|_| false);
    };
    let satisfied = semver_range::satisfies(version, range)?;
    Some(satisfied && !pre_release)
}

/// Whether `version` is a semantic version, pre-release or not.
pub fn is_semantic(version: &str) -> bool {
    parse_version(version).is_some()
}

/// A semantic version's three numbers and whether it is a pre-release; the `v` some tags
/// put before it and build metadata are left out.
fn parse_version(version: &str) -> Option<((u64, u64, u64), bool)> {
    let version = version.trim();
    let version = version.strip_prefix('v').unwrap_or(version);
    let version = version
        .split_once('+')
        .map_or(version, |(before, _)| before);
    let (core, pre_release) = match version.split_once('-') {
        Some((core, pre_release)) => (core, !pre_release.is_empty()),
        None => (version, false),
    };
    let mut numbers = core.split('.').map(number);
    let version = (numbers.next()??, numbers.next()??, numbers.next()??);
    numbers.next().is_none().then_some((version, pre_release))
}

/// A part of a version that is digits only.
fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The version Claude Code records for a dependency resolved from a git tag is the tag's
/// version followed by `-` and 12 characters of the commit; this is the version before it.
pub fn without_commit_suffix(version: &str) -> &str {
    match version.rsplit_once('-') {
        Some((before, commit))
            if commit.len() == 12
                && commit
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
                && parse_version(before).is_some() =>
        {
            before
        }
        _ => version,
    }
}

#[cfg(test)]
#[path = "plugin_versions_tests.rs"]
mod tests;
