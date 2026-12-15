// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The `hooks` of a skill's or a subagent's frontmatter: a map of events in the shape of a
//! settings file's `hooks`, which Claude Code registers when the skill is invoked or for as
//! long as the subagent runs.

use std::path::Path;

use crate::markdown::parse_document;
use crate::markdown::parse_frontmatter;
use crate::plugin_vars::plugin_root_of;

/// The `hooks` map of the frontmatter of `contents` (a skill's `SKILL.md`, a command, a
/// subagent's file), as JSON. `None` when the file has no frontmatter, or its `hooks` is
/// missing, empty or not a map.
pub fn frontmatter_hooks(contents: &str) -> Option<serde_json::Value> {
    let frontmatter = parse_frontmatter(parse_document(contents).frontmatter?)?;
    let hooks = serde_json::to_value(frontmatter.get("hooks")?).ok()?;
    hooks
        .as_object()
        .is_some_and(|events| !events.is_empty())
        .then_some(hooks)
}

/// The `hooks` of the subagent file at `path` holding `contents`; `None` for an agent of a
/// Claude Code plugin, whose `hooks` Claude Code ignores.
pub fn subagent_frontmatter_hooks(contents: &str, path: &Path) -> Option<serde_json::Value> {
    if plugin_root_of(path).is_some() {
        return None;
    }
    frontmatter_hooks(contents)
}

#[cfg(test)]
#[path = "frontmatter_hooks_tests.rs"]
mod tests;
