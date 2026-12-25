// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: do not prefix a skill name that has its plugin's prefix;
// skip a byte order mark at the start of plugin.json; take the manifest a Claude Code plugin's
// marketplace entry makes

use std::collections::HashMap;
use std::collections::HashSet;
use std::io;

use codex_exec_server::EnvironmentAccess;
use codex_utils_path_uri::PathUri;
use codex_utils_plugins::DISCOVERABLE_PLUGIN_MANIFEST_PATHS;
use futures::StreamExt;

use super::discovery::MAX_CONCURRENT_SKILL_LOADS;
use super::discovery::get_discovery_metadata;
use super::discovery::read_discovery_file;

/// Resolves the namespace prefix applied to skill names during one skills scan.
///
/// A plugin namespace is the plugin name from the nearest valid plugin manifest
/// above a skill path. For example, a skill named `search` beneath a plugin named
/// `sample` is exposed as `sample:search`.
///
/// Resolving the namespace separately for every `SKILL.md` repeats the same
/// ancestor manifest probes for sibling skills. This resolver resolves relevant
/// roots once per scan, then selects the nearest matching root for each skill.
///
/// Namespace precedence is:
///
/// 1. the deepest matching canonical symlink root or nested plugin root;
/// 2. the namespace inherited from the scanned skills root.
pub(crate) struct SkillNamespaceResolver {
    inherited_namespace: ResolvedSkillNamespace,
    nested_namespaces: Vec<(PathUri, ResolvedSkillNamespace)>,
}

impl SkillNamespaceResolver {
    /// Uses the authoritative namespace supplied by an owning plugin.
    pub(crate) fn with_provided_namespace(namespace: &str) -> Self {
        Self {
            inherited_namespace: ResolvedSkillNamespace::Plugin(namespace.to_string()),
            nested_namespaces: Vec::new(),
        }
    }

    pub(crate) async fn discover(
        fs: &dyn EnvironmentAccess,
        root: &PathUri,
        skill_paths: &[PathUri],
        plugin_roots: HashSet<PathUri>,
        namespace_roots: HashSet<PathUri>,
    ) -> Self {
        // Only probe plugin roots above loaded skills; unused siblings cannot affect names.
        let mut skill_ancestors = HashSet::new();
        for skill_path in skill_paths {
            let mut ancestor = skill_path.parent();
            while let Some(path) = ancestor {
                skill_ancestors.insert(path.clone());
                ancestor = path.parent();
            }
        }
        let plugin_roots = plugin_roots
            .into_iter()
            .filter(|plugin_root| skill_ancestors.contains(plugin_root))
            .collect::<HashSet<_>>();

        // The scan root is already the fallback above if nothing else matches, exclude from the search.
        let namespace_roots = namespace_roots
            .into_iter()
            .filter(|namespace_root| namespace_root != root)
            .collect::<Vec<_>>();
        let namespace_root_set = namespace_roots.iter().cloned().collect::<HashSet<_>>();
        let plugin_roots = plugin_roots
            .into_iter()
            .filter(|plugin_root| plugin_root != root && !namespace_root_set.contains(plugin_root))
            .collect::<Vec<_>>();

        let lookup_roots = std::iter::once(root.clone())
            .chain(namespace_roots.iter().cloned())
            .collect::<Vec<_>>();
        let mut pending_lookups = lookup_roots
            .iter()
            .cloned()
            .map(|lookup_root| (lookup_root.clone(), lookup_root))
            .collect::<Vec<_>>();
        let mut direct_plugin_roots = plugin_roots.iter().cloned().collect::<HashSet<_>>();
        let mut namespaces_by_root = HashMap::new();
        let mut namespaces_by_lookup_root = HashMap::new();
        while !pending_lookups.is_empty() {
            let probe_roots = pending_lookups
                .iter()
                .map(|(_, ancestor)| ancestor.clone())
                .chain(direct_plugin_roots.drain())
                .filter(|ancestor| !namespaces_by_root.contains_key(ancestor))
                .collect::<HashSet<_>>();
            namespaces_by_root.extend(
                futures::stream::iter(probe_roots)
                    .map(|manifest_root| async move {
                        let namespace = plugin_namespace_for_root_uri(fs, &manifest_root).await;
                        (manifest_root, namespace)
                    })
                    .buffered(MAX_CONCURRENT_SKILL_LOADS)
                    .collect::<HashMap<_, _>>()
                    .await,
            );

            let mut next_lookups = Vec::new();
            for (lookup_root, ancestor) in pending_lookups {
                match namespaces_by_root.get(&ancestor) {
                    Some(Some(namespace)) => {
                        namespaces_by_lookup_root.insert(lookup_root, Some(namespace.clone()));
                    }
                    Some(None) => match ancestor.parent() {
                        Some(parent) => next_lookups.push((lookup_root, parent)),
                        None => {
                            namespaces_by_lookup_root.insert(lookup_root, None);
                        }
                    },
                    None => unreachable!("pending namespace ancestor was not probed"),
                }
            }
            pending_lookups = next_lookups;
        }

        // Ordinary descendants fall back to the nearest valid manifest at or above the scan root.
        let inherited_namespace = namespaces_by_lookup_root
            .get(root)
            .and_then(Option::as_ref)
            .cloned()
            .unwrap_or(ResolvedSkillNamespace::Plain);
        let namespace_lookups = namespace_roots.into_iter().map(|namespace_root| {
            let namespace = namespaces_by_lookup_root
                .get(&namespace_root)
                .and_then(Option::as_ref)
                .cloned()
                .unwrap_or(ResolvedSkillNamespace::Plain);
            (namespace_root, namespace)
        });
        // Invalid nested manifests are omitted, so the deepest remaining match wins.
        let plugin_lookups = plugin_roots.into_iter().filter_map(|plugin_root| {
            namespaces_by_root
                .get(&plugin_root)
                .and_then(Option::as_ref)
                .cloned()
                .map(|namespace| (plugin_root, namespace))
        });
        let nested_namespaces = namespace_lookups.chain(plugin_lookups).collect();

        Self {
            inherited_namespace,
            nested_namespaces,
        }
    }

    pub(crate) fn for_skill(&self, root: &PathUri, path: &PathUri) -> &ResolvedSkillNamespace {
        // Ancestor symlink targets cannot override skills still owned by the scan root.
        let path_is_under_root = path.starts_with(root);
        // The deepest matching path prefix is the nearest applicable namespace.
        self.nested_namespaces
            .iter()
            .filter(|(namespace_root, _)| {
                path.starts_with(namespace_root)
                    && (!path_is_under_root || !root.starts_with(namespace_root))
            })
            .max_by_key(|(namespace_root, _)| namespace_root.ancestors().count())
            .map(|(_, namespace)| namespace)
            .unwrap_or(&self.inherited_namespace)
    }
}

/// The completed namespace resolution for a skill root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ResolvedSkillNamespace {
    /// No plugin namespace applies to matching skills.
    Plain,
    /// Qualify matching skill names with this plugin namespace.
    Plugin(String),
    /// Falling back to another name could bypass a name-based disable rule.
    TimedOut,
}

impl ResolvedSkillNamespace {
    /// The name prefixed with the plugin's namespace. A name that already starts with
    /// `<namespace>:` (a skill whose frontmatter `name` is `acme:review` in plugin `acme`)
    /// is left as it is, as Claude Code leaves it, rather than becoming `acme:acme:review`.
    pub(crate) fn qualify(&self, base_name: &str) -> Result<String, String> {
        match self {
            Self::Plain => Ok(base_name.to_string()),
            Self::Plugin(namespace)
                if base_name
                    .strip_prefix(namespace.as_str())
                    .is_some_and(|rest| rest.starts_with(':')) =>
            {
                Ok(base_name.to_string())
            }
            Self::Plugin(namespace) => Ok(format!("{namespace}:{base_name}")),
            Self::TimedOut => Err("timed out reading plugin manifest".to_string()),
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPluginManifestName {
    #[serde(default)]
    name: String,
}

/// Where a Claude Code plugin keeps its manifest.
const CLAUDE_PLUGIN_MANIFEST: &str = ".claude-plugin/plugin.json";

/// The manifest a Claude Code plugin's marketplace entry makes for the plugin at `plugin_root`.
fn manifest_override(
    plugin_root: &PathUri,
) -> Option<std::sync::Arc<codex_claude_compat::ManifestOverride>> {
    codex_claude_compat::manifest_override(&plugin_root.to_path_buf())
}

/// Finds the first manifest supported by plugin discovery under this root. `Some(Err(_))`
/// says that a probe timed out, so nothing is known about the root.
async fn probe_plugin_manifest_uri(
    fs: &dyn EnvironmentAccess,
    plugin_root: &PathUri,
) -> Option<io::Result<PathUri>> {
    for relative_path in DISCOVERABLE_PLUGIN_MANIFEST_PATHS {
        let candidate = plugin_root.join(relative_path).ok()?;
        // A Claude Code plugin whose marketplace entry makes its manifest has it in memory.
        if *relative_path == CLAUDE_PLUGIN_MANIFEST && manifest_override(plugin_root).is_some() {
            return Some(Ok(candidate));
        }
        match get_discovery_metadata(fs, &candidate).await {
            Ok(metadata) if metadata.is_file => return Some(Ok(candidate)),
            Err(error) if error.kind() == io::ErrorKind::TimedOut => return Some(Err(error)),
            Ok(_) | Err(_) => {}
        }
    }
    None
}

/// Finds the first manifest supported by plugin discovery under this root.
pub(crate) async fn discoverable_plugin_manifest_uri(
    fs: &dyn EnvironmentAccess,
    plugin_root: &PathUri,
) -> Option<PathUri> {
    probe_plugin_manifest_uri(fs, plugin_root).await?.ok()
}

/// A timed-out manifest stops the ancestor search just like a valid namespace.
async fn plugin_namespace_for_root_uri(
    fs: &dyn EnvironmentAccess,
    plugin_root: &PathUri,
) -> Option<ResolvedSkillNamespace> {
    let manifest_path = match probe_plugin_manifest_uri(fs, plugin_root).await? {
        Ok(manifest_path) => manifest_path,
        Err(_) => return Some(ResolvedSkillNamespace::TimedOut),
    };
    let contents = match manifest_override(plugin_root) {
        Some(manifest)
            if manifest_path
                .encoded_path()
                .ends_with(CLAUDE_PLUGIN_MANIFEST) =>
        {
            manifest.manifest.clone()
        }
        _ => match read_discovery_file(fs, &manifest_path).await {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                return Some(ResolvedSkillNamespace::TimedOut);
            }
            Err(_) => return None,
        },
    };
    // A manifest saved with a UTF-8 byte order mark is read as if it had none, as Claude
    // Code reads it.
    let contents = contents
        .strip_prefix('\u{feff}')
        .unwrap_or(contents.as_str());
    let RawPluginManifestName { name: raw_name } = serde_json::from_str(contents).ok()?;
    Some(ResolvedSkillNamespace::Plugin(
        plugin_root
            .basename()
            .filter(|_| raw_name.trim().is_empty())
            .unwrap_or(raw_name),
    ))
}

#[cfg(test)]
#[path = "namespace_tests.rs"]
mod tests;
