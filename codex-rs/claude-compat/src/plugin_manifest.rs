// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The manifest of a Claude Code plugin as Claude Code reads it, which is not always the
//! `.claude-plugin/plugin.json` on disk: a plugin without one takes its marketplace entry as
//! its manifest, and a marketplace entry can add components to the one it has (see
//! [`crate::marketplace`]). Such a manifest is held in memory for the plugin's root, never
//! written into the plugin, and every reader of a Claude Code plugin's manifest reads it through
//! [`read_manifest_file`] and [`manifest_file_exists`].

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::RwLock;

use serde_json::Value;

/// Where a Claude Code plugin keeps its manifest, relative to its root.
pub const CLAUDE_PLUGIN_MANIFEST: &str = ".claude-plugin/plugin.json";

/// The hooks a marketplace entry gives, and how they combine with the plugin's own.
#[derive(Clone, Debug, PartialEq)]
pub enum EntryHooks {
    /// The entry is the plugin's manifest: its hooks are all the plugin's hooks, and
    /// `hooks/hooks.json` is not read.
    ReplaceAll(Value),
    /// The entry adds to a `plugin.json`: each event it names replaces that event's matchers
    /// of the plugin's own hooks.
    ReplaceEvents(Value),
}

/// The manifest a plugin's marketplace entry makes.
#[derive(Clone, Debug, PartialEq)]
pub struct ManifestOverride {
    /// The manifest, as the text of a `plugin.json`, without the entry's `hooks`.
    pub manifest: String,
    /// The entry's inline hooks, if it has any.
    pub hooks: Option<EntryHooks>,
}

static OVERRIDES: LazyLock<RwLock<HashMap<PathBuf, Arc<ManifestOverride>>>> =
    LazyLock::new(RwLock::default);

/// Makes `manifest` the manifest of the plugin at `plugin_root` for this process.
pub fn set_manifest_override(plugin_root: &Path, manifest: ManifestOverride) {
    let manifest = Arc::new(manifest);
    let mut overrides = OVERRIDES
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for key in root_keys(plugin_root) {
        overrides.insert(key, Arc::clone(&manifest));
    }
}

/// Leaves the plugin at `plugin_root` with its own `plugin.json`.
pub fn clear_manifest_override(plugin_root: &Path) {
    let mut overrides = OVERRIDES
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for key in root_keys(plugin_root) {
        overrides.remove(&key);
    }
}

/// The manifest the marketplace entry of the plugin at `plugin_root` makes, if it makes one.
pub fn manifest_override(plugin_root: &Path) -> Option<Arc<ManifestOverride>> {
    let overrides = OVERRIDES
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if overrides.is_empty() {
        return None;
    }
    if let Some(manifest) = overrides.get(plugin_root) {
        return Some(Arc::clone(manifest));
    }
    let canonical = std::fs::canonicalize(plugin_root).ok()?;
    overrides.get(&canonical).map(Arc::clone)
}

/// The manifest held for `manifest_path` when it is a plugin's `.claude-plugin/plugin.json`.
fn override_for_file(manifest_path: &Path) -> Option<Arc<ManifestOverride>> {
    if !manifest_path.ends_with(CLAUDE_PLUGIN_MANIFEST) {
        return None;
    }
    manifest_override(manifest_path.parent()?.parent()?)
}

/// The text of the manifest file at `manifest_path`: the manifest held for it, else the file.
pub fn read_manifest_file(manifest_path: &Path) -> io::Result<String> {
    match override_for_file(manifest_path) {
        Some(manifest) => Ok(manifest.manifest.clone()),
        None => std::fs::read_to_string(manifest_path),
    }
}

/// Whether the manifest file at `manifest_path` exists, as a file or held in memory.
pub fn manifest_file_exists(manifest_path: &Path) -> bool {
    override_for_file(manifest_path).is_some() || manifest_path.is_file()
}

/// The Claude Code manifest of the plugin at `plugin_root`, parsed; `None` when it has none
/// or it cannot be read.
pub fn read_claude_manifest(plugin_root: &Path) -> Option<Value> {
    let path = plugin_root.join(CLAUDE_PLUGIN_MANIFEST);
    if let Some(manifest) = override_for_file(&path) {
        return serde_json::from_str(&manifest.manifest).ok();
    }
    crate::settings::read_settings(&path).ok().flatten()
}

/// The root as given and, when it differs, with its links resolved.
fn root_keys(plugin_root: &Path) -> Vec<PathBuf> {
    let mut keys = vec![plugin_root.to_path_buf()];
    if let Ok(canonical) = std::fs::canonicalize(plugin_root)
        && canonical != plugin_root
    {
        keys.push(canonical);
    }
    keys
}
