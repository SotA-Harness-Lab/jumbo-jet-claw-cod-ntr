// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: load Claude Code's custom slash commands; a plugin root's SKILL.md

use std::collections::HashSet;
use std::io;
use std::time::Duration;

use codex_exec_server::EnvironmentAccess;
use codex_exec_server::EnvironmentAccessExt;
use codex_exec_server::FileMetadata;
use codex_exec_server::GetMetadataOptions;
use codex_exec_server::ReadFileOptions;
use codex_exec_server::WalkEntryKind;
use codex_exec_server::WalkOptions;
use codex_utils_path_uri::PathUri;
use codex_utils_plugins::DISCOVERABLE_PLUGIN_MANIFEST_PATHS;

use super::MAX_SCAN_DEPTH;
use super::MAX_SKILLS_DIRS_PER_ROOT;
use super::SKILLS_FILENAME;

/// The suffix of Claude Code's command files (see [`SkillDiscoveryLayout::CommandFiles`]).
const COMMAND_FILE_SUFFIX: &str = ".md";
use super::SKILLS_METADATA_DIR;
use super::SKILLS_METADATA_FILENAME;

const MAX_SKILLS_ENTRIES_PER_ROOT: usize = 20_000;
pub(crate) const MAX_CONCURRENT_SKILL_LOADS: usize = 64;

#[derive(PartialEq, Eq)]
pub(super) enum SkillDiscoveryLayout {
    Host,
    AgentPlugin,
    System,
    Environment,
    /// Claude Code's custom slash commands: every Markdown file under the root is a command.
    CommandFiles,
}

pub(super) struct SkillDiscovery {
    pub skills: Vec<DiscoveredSkill>,
    pub plugin_roots: HashSet<PathUri>,
    pub namespace_roots: HashSet<PathUri>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

pub(super) struct DiscoveredSkill {
    pub path: PathUri,
    pub metadata: SkillMetadataDiscovery,
}

pub(super) enum SkillMetadataDiscovery {
    Present(PathUri),
    Absent,
    Probe(PathUri),
}

// Each filesystem operation gets its own deadline during discovery.
pub(super) async fn with_discovery_timeout<T>(
    operation: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    tokio::time::timeout(Duration::from_secs(/*secs*/ 60), operation).await?
}

pub(super) async fn read_discovery_file(
    file_system: &dyn EnvironmentAccess,
    path: &PathUri,
) -> io::Result<String> {
    with_discovery_timeout(file_system.read_file_text(path, ReadFileOptions::default())).await
}

pub(super) async fn get_discovery_metadata(
    file_system: &dyn EnvironmentAccess,
    path: &PathUri,
) -> io::Result<FileMetadata> {
    with_discovery_timeout(file_system.get_metadata(path, GetMetadataOptions::default())).await
}

pub(super) async fn discover_skills(
    file_system: &dyn EnvironmentAccess,
    root: &PathUri,
    layout: SkillDiscoveryLayout,
) -> SkillDiscovery {
    let empty_discovery = || SkillDiscovery {
        skills: Vec::new(),
        plugin_roots: HashSet::new(),
        namespace_roots: HashSet::new(),
        warnings: Vec::new(),
        error: None,
    };
    // A plugin's manifest may name a single command file rather than a directory.
    if layout == SkillDiscoveryLayout::CommandFiles
        && root
            .basename()
            .is_some_and(|name| name.ends_with(COMMAND_FILE_SUFFIX))
        && get_discovery_metadata(file_system, root)
            .await
            .is_ok_and(|metadata| metadata.is_file)
    {
        return SkillDiscovery {
            skills: vec![DiscoveredSkill {
                path: root.clone(),
                metadata: SkillMetadataDiscovery::Absent,
            }],
            namespace_roots: HashSet::from([root.clone()]),
            ..empty_discovery()
        };
    }
    // The root of a Claude Code plugin that is its own skill names its SKILL.md.
    if layout != SkillDiscoveryLayout::CommandFiles
        && root.basename().as_deref() == Some(SKILLS_FILENAME)
        && get_discovery_metadata(file_system, root)
            .await
            .is_ok_and(|metadata| metadata.is_file)
    {
        return SkillDiscovery {
            skills: vec![DiscoveredSkill {
                path: root.clone(),
                metadata: SkillMetadataDiscovery::Absent,
            }],
            namespace_roots: HashSet::from([root.clone()]),
            ..empty_discovery()
        };
    }
    let skip_hidden = layout != SkillDiscoveryLayout::Environment;
    let walk = match with_discovery_timeout(file_system.walk(
        root,
        WalkOptions {
            max_depth: match layout {
                SkillDiscoveryLayout::Host
                | SkillDiscoveryLayout::Environment
                | SkillDiscoveryLayout::CommandFiles => MAX_SCAN_DEPTH,
                SkillDiscoveryLayout::AgentPlugin => 2,
                // Bundled skills have a fixed layout. Probe agents/openai.yaml directly.
                SkillDiscoveryLayout::System => 1,
            },
            max_directories: MAX_SKILLS_DIRS_PER_ROOT,
            max_entries: MAX_SKILLS_ENTRIES_PER_ROOT,
            follow_directory_symlinks: layout != SkillDiscoveryLayout::System,
            prune_hidden_directories: skip_hidden,
        },
    ))
    .await
    {
        Ok(walk) => walk,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return empty_discovery(),
        Err(error) => {
            let mut discovery = empty_discovery();
            if error.kind() == io::ErrorKind::Unsupported {
                discovery.error = Some(error.to_string());
            }
            discovery
                .warnings
                .push(format!("failed to walk skills root {root}: {error:#}"));
            return discovery;
        }
    };

    let inventory_complete = !walk.truncated && walk.errors.is_empty();
    let mut warnings = walk
        .errors
        .into_iter()
        .map(|error| {
            format!(
                "failed to scan skill path {}: {}",
                error.path, error.message
            )
        })
        .collect::<Vec<_>>();
    if walk.truncated {
        warnings.push(format!(
            "skills scan reached its traversal limit (root: {root})"
        ));
    }

    let direct_children = matches!(
        layout,
        SkillDiscoveryLayout::AgentPlugin | SkillDiscoveryLayout::System
    );
    let mut skill_files = Vec::new();
    let mut file_paths = HashSet::new();
    let mut metadata_directory_parents = HashSet::new();
    let mut plugin_roots = HashSet::new();
    for entry in walk.entries {
        if skip_hidden && has_hidden_ancestor_below_root(&entry.path, root) {
            continue;
        }
        match entry.kind {
            WalkEntryKind::Directory => {
                if entry
                    .path
                    .basename()
                    .is_some_and(|name| name.eq_ignore_ascii_case(SKILLS_METADATA_DIR))
                    && let Some(skill_dir) = entry.path.parent()
                {
                    metadata_directory_parents.insert(skill_dir);
                }
                if DISCOVERABLE_PLUGIN_MANIFEST_PATHS
                    .iter()
                    .any(|path| path.split('/').next() == entry.path.basename().as_deref())
                    && let Some(plugin_root) = entry.path.parent()
                {
                    plugin_roots.insert(plugin_root);
                }
            }
            WalkEntryKind::File => {
                file_paths.insert(entry.path.clone());
                if layout == SkillDiscoveryLayout::CommandFiles {
                    if entry
                        .path
                        .basename()
                        .is_some_and(|name| name.ends_with(COMMAND_FILE_SUFFIX))
                    {
                        skill_files.push(entry.path);
                    }
                } else if entry.path.basename().as_deref() == Some(SKILLS_FILENAME)
                    && (!direct_children
                        || entry
                            .path
                            .parent()
                            .and_then(|parent| parent.parent())
                            .as_ref()
                            == Some(root))
                {
                    skill_files.push(entry.path);
                }
            }
        }
    }
    let skills = skill_files
        .into_iter()
        .filter(|path| {
            layout != SkillDiscoveryLayout::CommandFiles
                || !is_command_package_support_file(path, root, &file_paths)
        })
        .map(|path| DiscoveredSkill {
            // A command file has no `agents/openai.yaml` of its own: its directory holds
            // other commands.
            metadata: if layout == SkillDiscoveryLayout::CommandFiles {
                SkillMetadataDiscovery::Absent
            } else {
                discover_skill_metadata(
                    &path,
                    &file_paths,
                    &metadata_directory_parents,
                    inventory_complete,
                )
            },
            path,
        })
        .collect();

    SkillDiscovery {
        skills,
        plugin_roots,
        namespace_roots: HashSet::from([root.clone()]),
        warnings,
        error: None,
    }
}

/// A commands subdirectory with a SKILL.md is one command, and the other files of that directory
/// are its resources. Files of directories further down are commands again, as in Claude Code,
/// which groups command files by the directory they are in.
fn is_command_package_support_file(
    path: &PathUri,
    root: &PathUri,
    files: &HashSet<PathUri>,
) -> bool {
    path.parent()
        .filter(|directory| directory != root)
        .and_then(|directory| directory.join(SKILLS_FILENAME).ok())
        .is_some_and(|entry| &entry != path && files.contains(&entry))
}

fn has_hidden_ancestor_below_root(path: &PathUri, root: &PathUri) -> bool {
    let mut ancestor = path.parent();
    while let Some(current) = ancestor {
        if &current == root {
            return false;
        }
        if current.basename().is_some_and(|name| name.starts_with('.')) {
            return true;
        }
        ancestor = current.parent();
    }
    false
}

fn discover_skill_metadata(
    skill_path: &PathUri,
    file_paths: &HashSet<PathUri>,
    metadata_directory_parents: &HashSet<PathUri>,
    inventory_complete: bool,
) -> SkillMetadataDiscovery {
    let Some(skill_dir) = skill_path.parent() else {
        return SkillMetadataDiscovery::Absent;
    };
    let Ok(metadata_dir) = skill_dir.join(SKILLS_METADATA_DIR) else {
        return SkillMetadataDiscovery::Absent;
    };
    let Ok(metadata_path) = metadata_dir.join(SKILLS_METADATA_FILENAME) else {
        return SkillMetadataDiscovery::Absent;
    };
    if file_paths.contains(&metadata_path) {
        return SkillMetadataDiscovery::Present(metadata_path);
    }

    if inventory_complete && !metadata_directory_parents.contains(&skill_dir) {
        SkillMetadataDiscovery::Absent
    } else {
        // A complete walk proves ordinary absence, but keep a filesystem probe for case aliases,
        // file symlinks omitted by the walk, and incomplete inventories.
        SkillMetadataDiscovery::Probe(metadata_path)
    }
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod tests;
