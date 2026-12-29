// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The plugins the user installed and enabled in Claude Code, and which of them Codex uses.
//!
//! Claude Code records installed plugins in `~/.claude/plugins/installed_plugins.json` and turns
//! them on and off with `enabledPlugins` in its settings files. A plugin is loaded only when the
//! merged `enabledPlugins` maps its `<plugin>@<marketplace>` id to `true`; an id that is absent or
//! `false` is not. The plugin is read from the `installPath` of the first installation recorded
//! for it, as Claude Code does at startup.
//!
//! Codex's own plugin loader reads Claude Code's plugin format; this module only decides which
//! plugins to hand it. Every one is handed over, whatever it contains, except a plugin that relies
//! on a mechanism of Claude Code's that Codex does not have (see [`incompatibility`]), which
//! could misbehave in Codex; the user can still turn such a plugin on in `ccn-config.toml`.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Value;

use crate::marketplace::EntryManifest;
use crate::marketplace::entry_manifest;
use crate::marketplace::manifest_dependency_ranges;
use crate::marketplace::marketplace_entry;
use crate::mod_config::MOD_CONFIG_FILE;
use crate::plugin_manifest::clear_manifest_override;
use crate::plugin_manifest::read_claude_manifest;
use crate::plugin_manifest::read_manifest_file;
use crate::plugin_manifest::set_manifest_override;
use crate::plugin_versions::in_range;
use crate::plugin_versions::is_semantic;
use crate::plugin_versions::without_commit_suffix;
use crate::settings::read_settings;
use crate::settings::settings_paths;

/// Claude Code's record of installed plugins, relative to `~/.claude`.
pub const INSTALLED_PLUGINS_FILE: &str = "plugins/installed_plugins.json";

/// The marketplace of the plugins built into Claude Code, which have no install path.
const BUILTIN_MARKETPLACE: &str = "builtin";

/// Where a Claude Code plugin keeps its manifest.
const CLAUDE_MANIFEST: &str = ".claude-plugin/plugin.json";
/// Manifests Codex reads before Claude Code's, in the plugin's own directory.
const CODEX_MANIFESTS: &[&str] = &[".codex-plugin/plugin.json"];

/// Claude Code settings that configure only Claude Code's own interface, which Codex does not
/// have. A plugin file that sets one in Claude Code's settings makes the plugin incompatible.
const UI_SETTINGS: &[&str] = &[
    "statusLine",
    "statusLineEnabled",
    "outputStyle",
    "spinnerVerbs",
    "spinnerTipsEnabled",
    "spinnerTipsOverride",
    "companyAnnouncements",
    "prefersReducedMotion",
    "syntaxHighlightingDisabled",
    "terminalTitleFromRename",
];
/// Claude Code's settings files, by the names a plugin file would use for them.
const SETTINGS_FILES: &[&str] = &["settings.json", "settings.local.json"];
/// The plugin's directories whose files are read for [`UI_SETTINGS`]: what the model is told
/// (commands, agents, skills) and what runs (hooks, scripts), besides the paths its manifest
/// declares for the first four.
const SCANNED_DIRS: &[&str] = &["commands", "agents", "skills", "hooks", "scripts"];
const SCANNED_FIELDS: &[&str] = &["commands", "agents", "skills", "hooks"];
/// How deep below a scanned directory, and how large, files are read.
const MAX_SCAN_DEPTH: usize = 6;
const MAX_SCAN_BYTES: u64 = 1024 * 1024;

/// A plugin installed and enabled in Claude Code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaudePlugin {
    /// `<plugin>@<marketplace>`, the id Claude Code and Codex both use.
    pub id: String,
    /// The installed plugin's directory.
    pub install_path: PathBuf,
    /// Whether the user's own `~/.claude/settings.json` enables it, as opposed to a project's
    /// settings alone.
    pub enabled_by_user: bool,
}

/// The install path of each installed plugin in `installed_plugins.json` (version 2): the
/// first installation recorded for the id, whatever its scope, as Claude Code reads it.
pub fn installed_plugin_paths(installed: &Value) -> BTreeMap<String, PathBuf> {
    let Some(plugins) = installed.get("plugins").and_then(Value::as_object) else {
        return BTreeMap::new();
    };
    plugins
        .iter()
        .filter_map(|(id, installations)| {
            let path = installations
                .as_array()?
                .first()?
                .get("installPath")?
                .as_str()?;
            (!path.is_empty()).then(|| (id.clone(), PathBuf::from(path)))
        })
        .collect()
}

/// The ids `enabledPlugins` turns on, merged over the settings files lowest precedence
/// first (a later file's value for an id wins), each with whether the first file, the user's,
/// says `true` for it. Ids not of the form `<plugin>@<marketplace>`, and Claude Code's
/// built-in plugins, are left out.
pub fn enabled_plugin_ids(settings: &[Value], first_is_user: bool) -> BTreeMap<String, bool> {
    let mut merged = BTreeMap::<String, bool>::new();
    for file in settings {
        let Some(enabled) = file.get("enabledPlugins").and_then(Value::as_object) else {
            continue;
        };
        for (id, value) in enabled {
            // Claude Code takes only `true` as enabled; any other value turns the id off.
            merged.insert(id.clone(), value.as_bool() == Some(true));
        }
    }
    let user_enabled = |id: &str| {
        first_is_user
            && settings
                .first()
                .and_then(|file| file.get("enabledPlugins"))
                .and_then(|enabled| enabled.get(id))
                .and_then(Value::as_bool)
                == Some(true)
    };
    merged
        .into_iter()
        .filter(|(id, enabled)| *enabled && is_plugin_id(id))
        .map(|(id, _)| {
            let by_user = user_enabled(&id);
            (id, by_user)
        })
        .collect()
}

fn is_plugin_id(id: &str) -> bool {
    match id.split_once('@') {
        Some((plugin, marketplace)) => {
            !plugin.is_empty()
                && !marketplace.is_empty()
                && !marketplace.contains('@')
                && marketplace != BUILTIN_MARKETPLACE
        }
        None => false,
    }
}

/// The plugins both installed and enabled, sorted by id, and a warning for each enabled id
/// that is not installed.
pub fn installed_enabled_plugins(
    installed: &Value,
    settings: &[Value],
    first_is_user: bool,
) -> (Vec<ClaudePlugin>, Vec<String>) {
    let paths = installed_plugin_paths(installed);
    let mut plugins = Vec::new();
    let mut warnings = Vec::new();
    for (id, enabled_by_user) in enabled_plugin_ids(settings, first_is_user) {
        match paths.get(&id) {
            Some(install_path) => plugins.push(ClaudePlugin {
                id,
                install_path: install_path.clone(),
                enabled_by_user,
            }),
            None => warnings.push(format!(
                "Claude Code plugin {id} skipped: it is enabled but not installed"
            )),
        }
    }
    (plugins, warnings)
}

/// Reads Claude Code's records under `claude_home` (`~/.claude`) and the settings of
/// `project_dir`, and returns the installed and enabled plugins with the warnings met on the
/// way. Missing files mean no plugins.
pub fn load_claude_plugins(
    claude_home: &Path,
    project_dir: Option<&Path>,
) -> (Vec<ClaudePlugin>, Vec<String>) {
    load_claude_plugins_for(
        claude_home,
        claude_home.parent(),
        project_dir,
        /*project_trusted*/ true,
    )
}

/// [`load_claude_plugins`], for a project that may not be trusted: then its settings files
/// can turn a plugin off but not on, since they come with the repository.
pub fn load_claude_plugins_for(
    claude_home: &Path,
    home_dir: Option<&Path>,
    project_dir: Option<&Path>,
    project_trusted: bool,
) -> (Vec<ClaudePlugin>, Vec<String>) {
    let mut warnings = Vec::new();
    let installed_path = claude_home.join(INSTALLED_PLUGINS_FILE);
    let installed = match read_settings(&installed_path) {
        Ok(Some(installed)) => installed,
        Ok(None) => return (Vec::new(), warnings),
        Err(err) => {
            warnings.push(format!(
                "Failed to read Claude Code plugins in \"{}\": {err}",
                installed_path.display()
            ));
            return (Vec::new(), warnings);
        }
    };
    let mut settings = Vec::new();
    // The user's file is always first, read or not, so that its place is known.
    for (index, path) in settings_paths(Some(claude_home), home_dir, project_dir)
        .iter()
        .enumerate()
    {
        match read_settings(path) {
            Ok(Some(mut file)) => {
                if index > 0 && !project_trusted {
                    keep_only_disabled_plugins(&mut file);
                }
                settings.push(file);
            }
            Ok(None) if index == 0 => settings.push(Value::Null),
            Ok(None) => {}
            Err(err) => {
                warnings.push(format!(
                    "Failed to read Claude Code settings \"{}\": {err}",
                    path.display()
                ));
                if index == 0 {
                    settings.push(Value::Null);
                }
            }
        }
    }
    let (plugins, missing) =
        installed_enabled_plugins(&installed, &settings, /*first_is_user*/ true);
    warnings.extend(missing);
    let plugins = with_marketplace_entries(claude_home, plugins, &mut warnings);
    (plugins, warnings)
}

/// The plugins with the manifests their marketplace entries make (see [`crate::marketplace`])
/// put in place, less those whose entry conflicts with their `plugin.json`, each with a
/// warning.
fn with_marketplace_entries(
    claude_home: &Path,
    plugins: Vec<ClaudePlugin>,
    warnings: &mut Vec<String>,
) -> Vec<ClaudePlugin> {
    let mut kept = Vec::new();
    for plugin in plugins {
        let root = plugin.install_path.as_path();
        clear_manifest_override(root);
        let resolved = match marketplace_entry(claude_home, &plugin.id) {
            Some(entry) if root.is_dir() => entry_manifest(root, &entry),
            _ => EntryManifest::Unchanged,
        };
        match resolved {
            EntryManifest::Unchanged => {}
            EntryManifest::Override(manifest) => set_manifest_override(root, manifest),
            EntryManifest::Conflict(reason) => {
                warnings.push(format!(
                    "Claude Code plugin {} skipped: {reason}",
                    plugin.id
                ));
                continue;
            }
        }
        kept.push(plugin);
    }
    kept
}

/// The ids of the plugins recorded as installed under `claude_home` (`~/.claude`), enabled or
/// not.
pub fn installed_plugin_ids(claude_home: &Path) -> BTreeSet<String> {
    read_settings(&claude_home.join(INSTALLED_PLUGINS_FILE))
        .ok()
        .flatten()
        .map(|installed| installed_plugin_paths(&installed).into_keys().collect())
        .unwrap_or_default()
}

/// The version recorded for each installed plugin in `installed_plugins.json` under
/// `claude_home` (`~/.claude`): that of the first installation recorded for the id.
pub fn installed_plugin_versions(claude_home: &Path) -> BTreeMap<String, String> {
    let installed = read_settings(&claude_home.join(INSTALLED_PLUGINS_FILE))
        .ok()
        .flatten();
    let Some(plugins) = installed
        .as_ref()
        .and_then(|installed| installed.get("plugins"))
        .and_then(Value::as_object)
    else {
        return BTreeMap::new();
    };
    plugins
        .iter()
        .filter_map(|(id, installations)| {
            let version = installations
                .as_array()?
                .first()?
                .get("version")?
                .as_str()?;
            (!version.is_empty()).then(|| (id.clone(), version.to_string()))
        })
        .collect()
}

/// The version of the installed plugin a dependency's range is checked against, as Claude
/// Code picks it: the version recorded for the installation when it is a semantic version
/// (for a dependency resolved from a git tag, the tag's, the commit after it left out), else
/// the `version` of its `plugin.json`; `None` when the plugin states none.
fn dependency_version(
    plugin: &ClaudePlugin,
    versions: &BTreeMap<String, String>,
) -> Option<String> {
    let recorded = versions
        .get(&plugin.id)
        .map(String::as_str)
        .map(without_commit_suffix);
    if let Some(recorded) = recorded
        && is_semantic(recorded)
    {
        return Some(recorded.to_string());
    }
    read_claude_manifest(&plugin.install_path)
        .and_then(|manifest| Some(manifest.get("version")?.as_str()?.trim().to_string()))
        .filter(|version| !version.is_empty())
}

/// The plugins whose `dependencies` are all among the plugins kept, each in the version
/// range asked of it, as Claude Code checks them when it loads plugins: a plugin with a
/// dependency that is not is left out with a warning, and so, in turn, is every plugin that
/// depends on it. `installed` (see [`installed_plugin_ids`]) and the plugins given tell a
/// dependency that is installed but not used from one that is not installed; `versions` (see
/// [`installed_plugin_versions`]) are the versions recorded for the installed plugins. A
/// plugin's `optionalDependencies` are not checked: it loads without them.
pub fn with_dependencies_met(
    plugins: Vec<ClaudePlugin>,
    installed: &BTreeSet<String>,
    versions: &BTreeMap<String, String>,
) -> (Vec<ClaudePlugin>, Vec<String>) {
    let dependencies = plugins
        .iter()
        .map(|plugin| {
            read_claude_manifest(&plugin.install_path)
                .map(|manifest| manifest_dependency_ranges(&manifest, &plugin.id))
                .unwrap_or_default()
        })
        .collect::<Vec<_>>();
    let mut kept = vec![true; plugins.len()];
    let mut warnings = Vec::new();
    let name_of = |id: &str| id.rsplit_once('@').map_or(id, |(name, _)| name).to_string();
    loop {
        let kept_ids = plugins
            .iter()
            .zip(&kept)
            .filter(|(_, kept)| **kept)
            .map(|(plugin, _)| plugin.id.clone())
            .collect::<BTreeSet<_>>();
        let kept_names = kept_ids
            .iter()
            .map(|id| name_of(id.as_str()))
            .collect::<BTreeSet<_>>();
        let mut changed = false;
        for (index, plugin) in plugins.iter().enumerate() {
            if !kept[index] {
                continue;
            }
            let unmet = dependencies[index]
                .iter()
                .map(|(dependency, _)| dependency)
                .find(|dependency| {
                    if dependency.contains('@') {
                        !kept_ids.contains(*dependency)
                    } else {
                        !kept_names.contains(*dependency)
                    }
                });
            let Some(dependency) = unmet else {
                // Every dependency is used: each has to be in the range asked of it.
                let outside = dependencies[index].iter().find_map(|(dependency, range)| {
                    let range = range.as_deref()?;
                    let used = plugins.iter().zip(&kept).find(|(used, kept)| {
                        **kept
                            && if dependency.contains('@') {
                                used.id == *dependency
                            } else {
                                name_of(used.id.as_str()) == *dependency
                            }
                    })?;
                    let version = dependency_version(used.0, versions);
                    match in_range(range, version.as_deref().unwrap_or_default()) {
                        Some(true) => None,
                        Some(false) => Some(format!(
                            "Requires \"{dependency}\" {range}, installed {}",
                            version.as_deref().unwrap_or("unknown")
                        )),
                        None => {
                            tracing::warn!(
                                "the version range {range:?} that plugin {} asks of \
                                 {dependency} cannot be read",
                                plugin.id
                            );
                            None
                        }
                    }
                });
                if let Some(outside) = outside {
                    warnings.push(format!(
                        "Claude Code plugin {} disabled: {outside}",
                        plugin.id
                    ));
                    kept[index] = false;
                    changed = true;
                    break;
                }
                continue;
            };
            let mut known_ids = installed
                .iter()
                .chain(plugins.iter().map(|plugin| &plugin.id));
            let known = if dependency.contains('@') {
                known_ids.any(|id| id == dependency)
            } else {
                known_ids.any(|id| name_of(id.as_str()) == *dependency)
            };
            let hint = if known {
                "disabled — enable it or remove the dependency"
            } else {
                "not installed"
            };
            warnings.push(format!(
                "Claude Code plugin {} disabled: Dependency \"{dependency}\" is {hint}",
                plugin.id
            ));
            kept[index] = false;
            changed = true;
            break;
        }
        if !changed {
            break;
        }
    }
    let plugins = plugins
        .into_iter()
        .zip(kept)
        .filter_map(|(plugin, kept)| kept.then_some(plugin))
        .collect();
    (plugins, warnings)
}

/// Leaves only the plugins `settings` turns off in its `enabledPlugins`.
fn keep_only_disabled_plugins(settings: &mut Value) {
    if let Some(enabled) = settings
        .get_mut("enabledPlugins")
        .and_then(Value::as_object_mut)
    {
        enabled.retain(|_, value| value.as_bool() != Some(true));
    }
}

/// The Claude Code release whose behaviour this fork follows, the newest one
/// `docs/claude-compat.md` was checked against ("What Claude Code was compared"); a plugin's
/// `engines["claude-code"]` is held against it.
pub const COMPARED_RELEASE: (u64, u64, u64) = (2, 1, 330);

/// Why the plugin in `root` is incompatible with Codex, or `None` when it is not. A plugin is
/// incompatible when it relies on a mechanism of Claude Code's that Codex does not have, so that
/// in Codex it could misbehave or change things wrongly:
///
/// - its manifest's `engines["claude-code"]` leaves out [`COMPARED_RELEASE`];
/// - its manifest or its conventional files declare a component Codex has no counterpart for:
///   output styles (`outputStyles`, `output-styles/`) or channels (`channels`);
/// - or one of its files configures Claude Code's own interface: a file under `commands/`,
///   `agents/`, `skills/`, `hooks/` or `scripts/` (or a path the manifest declares for the first
///   four), README files and hidden or `node_modules` directories left out, that names one of
///   Claude Code's settings files (`settings.json`, `settings.local.json`) and, as a whole word,
///   one of the settings that configure only Claude Code's interface ([`UI_SETTINGS`]:
///   `statusLine`, `outputStyle` and the like).
pub fn incompatibility(root: &Path) -> Option<String> {
    let manifest = read_claude_manifest(root);
    let field = |name: &str| manifest.as_ref().and_then(|manifest| manifest.get(name));

    let output_styles = match field("outputStyles") {
        Some(declared) => declared_present(declared, root),
        None => root.join("output-styles").exists(),
    };
    for (present, component) in [
        (output_styles, "output styles"),
        (
            field("channels").is_some_and(|declared| declared_present(declared, root)),
            "channels",
        ),
    ] {
        if present {
            return Some(format!(
                "it declares {component}, which Codex does not have"
            ));
        }
    }

    if let Some(range) = field("engines")
        .and_then(|engines| engines.get("claude-code"))
        .and_then(Value::as_str)
    {
        match crate::semver_range::satisfies(COMPARED_RELEASE, range) {
            Some(true) => {}
            Some(false) => {
                let (major, minor, patch) = COMPARED_RELEASE;
                return Some(format!(
                    "it works on Claude Code {range}, and Codex follows Claude Code \
                     {major}.{minor}.{patch}"
                ));
            }
            None => tracing::warn!(
                "the engines range {range:?} of the plugin in \"{}\" cannot be read",
                root.display()
            ),
        }
    }

    let declared = SCANNED_FIELDS
        .iter()
        .copied()
        .filter_map(&field)
        .flat_map(relative_paths);
    for path in SCANNED_DIRS.iter().map(ToString::to_string).chain(declared) {
        if path.split(['/', '\\']).any(|part| part == "..") {
            continue;
        }
        let path = path.trim_start_matches("./");
        if let Some((file, setting)) = ui_setting_in(&root.join(path), MAX_SCAN_DEPTH) {
            let file = file.strip_prefix(root).unwrap_or(file.as_path());
            return Some(format!(
                "its \"{}\" configures Claude Code's `{setting}` setting, which Codex does not have",
                file.display()
            ));
        }
    }
    None
}

/// Whether a manifest field declares something: a path that exists, or a non-empty inline
/// value.
fn declared_present(declared: &Value, root: &Path) -> bool {
    match declared {
        Value::String(path) => root.join(path).exists(),
        Value::Array(entries) => entries.iter().any(|entry| declared_present(entry, root)),
        Value::Object(entries) => !entries.is_empty(),
        _ => false,
    }
}

fn relative_paths(declared: &Value) -> Vec<String> {
    match declared {
        Value::String(path) => vec![path.clone()],
        Value::Array(paths) => paths
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// The first file at or below `path` (in name order, `depth` levels down) that configures one of
/// [`UI_SETTINGS`], with that setting.
fn ui_setting_in(path: &Path, depth: usize) -> Option<(PathBuf, &'static str)> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    if name.starts_with('.') || name == "node_modules" || name.starts_with("readme") {
        return None;
    }
    if path.is_file() {
        let small = std::fs::metadata(path).is_ok_and(|meta| meta.len() <= MAX_SCAN_BYTES);
        let contents = small
            .then(|| std::fs::read_to_string(path).ok())
            .flatten()?;
        return ui_setting(&contents).map(|setting| (path.to_path_buf(), setting));
    }
    if depth == 0 {
        return None;
    }
    let mut entries = std::fs::read_dir(path)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    entries.sort();
    entries
        .iter()
        .find_map(|entry| ui_setting_in(entry, depth - 1))
}

/// The setting of [`UI_SETTINGS`] that `contents` configures in Claude Code's settings: one it
/// names as a whole word, in a text that also names one of Claude Code's settings files.
fn ui_setting(contents: &str) -> Option<&'static str> {
    if !SETTINGS_FILES.iter().any(|file| contents.contains(file)) {
        return None;
    }
    UI_SETTINGS
        .iter()
        .copied()
        .find(|setting| contains_word(contents, setting))
}

/// Whether `word` occurs in `text` with no letter, digit or `_` right before or after it.
fn contains_word(text: &str, word: &str) -> bool {
    let is_word_byte = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    text.match_indices(word).any(|(start, _)| {
        let end = start + word.len();
        let before = start
            .checked_sub(1)
            .and_then(|index| text.as_bytes().get(index));
        let after = text.as_bytes().get(end);
        !before.is_some_and(|byte| is_word_byte(*byte))
            && !after.is_some_and(|byte| is_word_byte(*byte))
    })
}

/// The plugins Codex uses, and a warning for each one it leaves out: one whose install path is
/// gone or that has no manifest Codex can read (Codex cannot load those), and one that is
/// [incompatible](incompatibility) with Codex, unless `enable` (`[claude.plugins] enable` of
/// `ccn-config.toml`) lists its id. Every other plugin is used, whatever it contains.
pub fn applicable_plugins(
    plugins: Vec<ClaudePlugin>,
    enable: &[String],
) -> (Vec<ClaudePlugin>, Vec<String>) {
    let mut applicable = Vec::new();
    let mut warnings = Vec::new();
    for plugin in plugins {
        let root = &plugin.install_path;
        if !root.is_dir() {
            warnings.push(format!(
                "Claude Code plugin {} skipped: its install path \"{}\" does not exist",
                plugin.id,
                root.display()
            ));
            continue;
        }
        if !CODEX_MANIFESTS
            .iter()
            .chain([&CLAUDE_MANIFEST])
            .any(|manifest| manifest_parses(&root.join(manifest)))
        {
            warnings.push(format!(
                "Claude Code plugin {} skipped: Codex needs a readable \"{CLAUDE_MANIFEST}\"",
                plugin.id
            ));
            continue;
        }
        if !enable.contains(&plugin.id)
            && let Some(reason) = incompatibility(root)
        {
            warnings.push(format!(
                "Claude Code plugin {id} disabled: {reason}. To use it anyway, add `\"{id}\"` to \
                 `enable` under `[claude.plugins]` in \"$CODEX_HOME/{MOD_CONFIG_FILE}\"",
                id = plugin.id,
            ));
            continue;
        }
        applicable.push(plugin);
    }
    (applicable, warnings)
}

fn manifest_parses(path: &Path) -> bool {
    read_manifest_file(path).ok().is_some_and(|contents| {
        serde_json::from_str::<Value>(without_bom(&contents)).is_ok_and(|v| v.is_object())
    })
}

/// `contents` without a leading UTF-8 byte order mark, which Claude Code drops before it
/// parses a `plugin.json`.
fn without_bom(contents: &str) -> &str {
    contents.strip_prefix('\u{feff}').unwrap_or(contents)
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod tests;
