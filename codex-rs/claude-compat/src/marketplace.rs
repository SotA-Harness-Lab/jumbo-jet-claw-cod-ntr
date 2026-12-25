// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A plugin's entry in the marketplace it was installed from, and the manifest it makes.
//!
//! Claude Code records the marketplaces it knows in `~/.claude/plugins/known_marketplaces.json`,
//! each with the directory (or file) it was fetched to, whose `.claude-plugin/marketplace.json`
//! lists the marketplace's plugins. A plugin's entry there counts as Claude Code counts it:
//!
//! - a plugin without a `.claude-plugin/plugin.json` takes the entry as its manifest, whatever
//!   the entry's `strict`;
//! - with one, an entry whose `strict` is `true` (the default) adds its `commands`, `agents`,
//!   `skills`, `outputStyles` and `themes` to the manifest's, and each event of its `hooks`
//!   replaces that event's matchers; an entry whose `strict` is `false` and that gives any of
//!   these is a conflict, and the plugin is not loaded. The entry's other fields do not apply.

use std::path::Path;

use serde_json::Map;
use serde_json::Value;

use crate::plugin_manifest::CLAUDE_PLUGIN_MANIFEST;
use crate::plugin_manifest::EntryHooks;
use crate::plugin_manifest::ManifestOverride;
use crate::settings::read_settings;

/// Claude Code's record of the marketplaces it knows, relative to `~/.claude`.
pub const KNOWN_MARKETPLACES_FILE: &str = "plugins/known_marketplaces.json";
/// A marketplace's catalog, relative to the directory it was fetched to.
const MARKETPLACE_FILE: &str = ".claude-plugin/marketplace.json";
/// Manifests Codex reads before Claude Code's: a plugin with one is Codex's, and its entry is
/// not used.
const CODEX_MANIFEST: &str = ".codex-plugin/plugin.json";

/// The component fields an entry can add to a `plugin.json`, each with the plugin's own
/// directory for it, which stays when the manifest names none.
const COMPONENT_FIELDS: &[(&str, Option<&str>)] = &[
    ("commands", Some("commands")),
    ("agents", Some("agents")),
    ("skills", Some("skills")),
    ("outputStyles", Some("output-styles")),
    ("themes", None),
];
/// Entry fields that are the marketplace's and not part of the manifest.
const MARKETPLACE_ONLY_FIELDS: &[&str] = &["id", "source", "strict"];

/// What a plugin's marketplace entry makes of its manifest.
#[derive(Clone, Debug, PartialEq)]
pub enum EntryManifest {
    /// The plugin's own `plugin.json` stands as it is.
    Unchanged,
    /// The manifest is the one the entry makes.
    Override(ManifestOverride),
    /// The entry and the `plugin.json` both give components: the plugin is not loaded.
    Conflict(String),
}

/// The entry of `plugin_id` (`<plugin>@<marketplace>`) in its marketplace, as Claude Code's
/// records under `claude_home` find it.
pub fn marketplace_entry(claude_home: &Path, plugin_id: &str) -> Option<Map<String, Value>> {
    let (name, marketplace) = plugin_id.rsplit_once('@')?;
    let known = read_settings(&claude_home.join(KNOWN_MARKETPLACES_FILE))
        .ok()
        .flatten()?;
    let location = known
        .get(marketplace)?
        .get("installLocation")?
        .as_str()
        .filter(|location| !location.is_empty())?;
    let location = Path::new(location);
    // A marketplace fetched as a directory keeps its catalog inside; one fetched from a URL
    // or a file is the catalog itself.
    let catalog = match read_settings(&location.join(MARKETPLACE_FILE)) {
        Ok(Some(catalog)) => catalog,
        _ if location.is_file() => read_settings(location).ok().flatten()?,
        _ => return None,
    };
    catalog
        .get("plugins")?
        .as_array()?
        .iter()
        .filter_map(Value::as_object)
        .find(|entry| entry.get("name").and_then(Value::as_str) == Some(name))
        .cloned()
}

/// What `entry` makes of the manifest of the plugin installed at `root`.
pub fn entry_manifest(root: &Path, entry: &Map<String, Value>) -> EntryManifest {
    if root.join(CODEX_MANIFEST).is_file() {
        return EntryManifest::Unchanged;
    }
    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let hooks = entry.get("hooks").filter(|hooks| !hooks.is_null());
    let manifest_path = root.join(CLAUDE_PLUGIN_MANIFEST);
    if !manifest_path.is_file() {
        let mut manifest = entry.clone();
        for field in MARKETPLACE_ONLY_FIELDS.iter().chain(&["hooks"]) {
            manifest.remove(*field);
        }
        let base = Map::new();
        for (field, default_dir) in COMPONENT_FIELDS {
            if let Some(added) = entry.get(*field) {
                manifest.insert(
                    (*field).to_string(),
                    combined(root, &base, field, *default_dir, added),
                );
            }
        }
        return EntryManifest::Override(ManifestOverride {
            manifest: Value::Object(manifest).to_string(),
            hooks: entry_hooks(hooks, EntryHooks::ReplaceAll),
        });
    }

    let gives_components = hooks.is_some()
        || COMPONENT_FIELDS
            .iter()
            .any(|(field, _)| entry.get(*field).is_some_and(|value| !value.is_null()));
    if !gives_components {
        return EntryManifest::Unchanged;
    }
    if entry.get("strict").and_then(Value::as_bool) == Some(false) {
        return EntryManifest::Conflict(format!(
            "Plugin {name} has conflicting manifests: both plugin.json and marketplace entry \
             specify components. Set strict: true in marketplace entry or remove component \
             specs from one location."
        ));
    }
    let Some(Value::Object(base)) = read_settings(&manifest_path).ok().flatten() else {
        return EntryManifest::Unchanged;
    };
    let mut manifest = base.clone();
    for (field, default_dir) in COMPONENT_FIELDS {
        if let Some(added) = entry.get(*field).filter(|value| !value.is_null()) {
            manifest.insert(
                (*field).to_string(),
                combined(root, &base, field, *default_dir, added),
            );
        }
    }
    EntryManifest::Override(ManifestOverride {
        manifest: Value::Object(manifest).to_string(),
        hooks: entry_hooks(hooks, EntryHooks::ReplaceEvents),
    })
}

/// The entry's hooks, when they are an inline map of events: Claude Code reads no hooks file
/// named in a marketplace entry.
fn entry_hooks(hooks: Option<&Value>, kind: fn(Value) -> EntryHooks) -> Option<EntryHooks> {
    match hooks? {
        Value::Object(events) if !events.is_empty() => Some(kind(Value::Object(events.clone()))),
        Value::Object(_) => None,
        other => {
            tracing::warn!(
                "ignoring the hooks of a marketplace entry: a path or a list of paths ({other}) \
                 is not yet supported in a marketplace entry"
            );
            None
        }
    }
}

/// The manifest's value for `field` with the entry's added: the manifest's own entries (or,
/// when it names none, the plugin's own directory for the field when there is one), then the
/// entry's. A `commands` map on either side makes a map.
fn combined(
    root: &Path,
    base: &Map<String, Value>,
    field: &str,
    default_dir: Option<&str>,
    added: &Value,
) -> Value {
    let own = match base.get(field) {
        Some(value) if !value.is_null() => Some(value.clone()),
        _ => default_dir
            .filter(|dir| root.join(dir).is_dir())
            .map(|dir| Value::String(format!("./{dir}"))),
    };
    let is_map = |value: &Value| matches!(value, Value::Object(_));
    if own.as_ref().is_some_and(is_map) || is_map(added) {
        let mut map = Map::new();
        for value in own.iter().chain([added]) {
            add_to_map(&mut map, value);
        }
        return Value::Object(map);
    }
    let mut paths = Vec::new();
    for value in own.iter().chain([added]) {
        match value {
            Value::Array(entries) => paths.extend(entries.iter().cloned()),
            Value::String(_) => paths.push(value.clone()),
            _ => {}
        }
    }
    Value::Array(paths)
}

/// Adds the commands `value` gives to a `commands` map: a map's entries as they are, a path
/// as an entry with that `source`, named after the file for a Markdown file.
fn add_to_map(map: &mut Map<String, Value>, value: &Value) {
    match value {
        Value::Object(entries) => {
            for (name, entry) in entries {
                map.insert(name.clone(), entry.clone());
            }
        }
        Value::Array(entries) => {
            for entry in entries {
                add_to_map(map, entry);
            }
        }
        Value::String(path) => {
            let file = Path::new(path);
            let name = match file.extension() {
                Some(extension) if extension == "md" => file
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.clone()),
                _ => path.clone(),
            };
            map.entry(name)
                .or_insert_with(|| serde_json::json!({ "source": path }));
        }
        _ => {}
    }
}

/// The plugin ids a manifest's `dependencies` name (see [`manifest_dependency_ranges`]).
pub fn manifest_dependencies(manifest: &Value, plugin_id: &str) -> Vec<String> {
    manifest_dependency_ranges(manifest, plugin_id)
        .into_iter()
        .map(|(id, _)| id)
        .collect()
}

/// The plugin ids a manifest's `dependencies` name, each qualified with the declaring plugin's
/// marketplace when it names none, and each with the version range it asks for, as Claude
/// Code reads them: `"name"`, `"name@marketplace"` (a trailing `@^<version>` is the range)
/// or an object with `name`, an optional `marketplace` and an optional `version`, whose
/// other fields are ignored. `optionalDependencies` are not among them: a plugin loads
/// whether or not those are installed and enabled.
pub fn manifest_dependency_ranges(
    manifest: &Value,
    plugin_id: &str,
) -> Vec<(String, Option<String>)> {
    let own_marketplace = plugin_id
        .rsplit_once('@')
        .map(|(_, marketplace)| marketplace);
    let Some(entries) = manifest.get("dependencies").and_then(Value::as_array) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let (name, marketplace, range) = match entry {
                Value::String(text) => {
                    let (text, range) = match text.rfind("@^") {
                        Some(index) => (&text[..index], Some(&text[index + 1..])),
                        None => (text.as_str(), None),
                    };
                    match text.split_once('@') {
                        Some((name, marketplace)) => (name, Some(marketplace), range),
                        None => (text, None, range),
                    }
                }
                Value::Object(fields) => (
                    fields.get("name")?.as_str()?,
                    fields.get("marketplace").and_then(Value::as_str),
                    fields.get("version").and_then(Value::as_str),
                ),
                _ => return None,
            };
            let range = range
                .map(str::trim)
                .filter(|range| !range.is_empty())
                .map(str::to_string);
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            let id = match marketplace.or(own_marketplace) {
                Some(marketplace) if !marketplace.is_empty() => format!("{name}@{marketplace}"),
                _ => name.to_string(),
            };
            Some((id, range))
        })
        .collect()
}

#[cfg(test)]
#[path = "marketplace_tests.rs"]
mod tests;
