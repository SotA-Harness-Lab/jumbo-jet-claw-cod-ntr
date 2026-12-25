// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: load Claude Code's custom slash commands; read manifests that
// marketplace entries make

//! Plugin path resolution, plaintext mention sigils, and MCP connector helpers shared across Codex
//! crates.

use codex_utils_absolute_path::AbsolutePathBuf;

pub mod mcp_connector;
pub mod mention_syntax;
pub mod plugin_namespace;

/// The manifest a Claude Code plugin's marketplace entry makes, with the entry's hooks.
pub use codex_claude_compat::EntryHooks as MarketplaceEntryHooks;
pub use codex_claude_compat::ManifestOverride as PluginManifestOverride;
pub use codex_claude_compat::clear_manifest_override as clear_plugin_manifest_override;
pub use codex_claude_compat::manifest_override as plugin_manifest_override;
/// The text of a plugin's manifest file, the one a Claude Code plugin's marketplace entry makes
/// included.
pub use codex_claude_compat::read_manifest_file as read_plugin_manifest_file;
pub use codex_claude_compat::set_manifest_override as set_plugin_manifest_override;
pub use codex_exec_server_protocol::DISCOVERABLE_PLUGIN_MANIFEST_PATHS;
pub use plugin_namespace::AGENT_PLUGIN_MANIFEST_RELATIVE_PATH;
pub use plugin_namespace::AGENT_PLUGIN_SCHEMA_PREFIX;
pub use plugin_namespace::AGENT_PLUGIN_SCHEMA_URI;
pub use plugin_namespace::AgentPluginSchemaStatus;
pub use plugin_namespace::SUPPORTED_AGENT_PLUGIN_SCHEMA_URIS;
pub use plugin_namespace::agent_plugin_schema_status;
pub use plugin_namespace::find_plugin_manifest_path;

pub const OPENAI_PRIMARY_RUNTIME_MARKETPLACE_NAME: &str = "openai-primary-runtime";
pub const OPENAI_BUNDLED_MARKETPLACE_NAME: &str = "openai-bundled";
pub const OPENAI_BUNDLED_ALPHA_MARKETPLACE_NAME: &str = "openai-bundled-alpha";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SkillDiscoveryMode {
    #[default]
    Recursive,
    DirectChildren,
    /// Claude Code's custom slash commands: Markdown files are named after their relative
    /// path, and an SKILL.md in a subdirectory makes that directory one command.
    CommandFiles,
}

/// The local identifier and optional remote identifier for a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PluginIdentity {
    pub plugin_id: String,
    pub remote_plugin_id: Option<String>,
}

/// Metadata from the same inventory as the loaded plugins, keyed by local configuration ID.
/// A catalog may enrich a visible skill from this index, but never authorize one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginIndex {
    pub plugins: std::collections::BTreeMap<String, PluginMetadata>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginMetadata {
    pub remote_id: Option<String>,
    pub description: Option<String>,
    pub priority: PluginPriority,
}

/// Ordering reflects the effective distribution policy. Local installations do not
/// record whether the user manually installed a plugin before its policy changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PluginPriority {
    #[default]
    User,
    Managed,
    MarketplaceDefault,
    Bundled,
}

impl PluginPriority {
    pub fn for_local_id(id: &str) -> Self {
        match id.rsplit_once('@') {
            Some((
                _,
                OPENAI_BUNDLED_MARKETPLACE_NAME
                | OPENAI_BUNDLED_ALPHA_MARKETPLACE_NAME
                | OPENAI_PRIMARY_RUNTIME_MARKETPLACE_NAME,
            )) => Self::Bundled,
            _ => Self::User,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PluginSkillRoot {
    pub path: AbsolutePathBuf,
    pub plugin_identity: PluginIdentity,
    pub plugin_namespace: String,
    pub plugin_root: AbsolutePathBuf,
    pub discovery_mode: SkillDiscoveryMode,
}

/// Directory containing private plugin metadata.
const PLUGIN_METADATA_DIR: &str = ".codex-plugin";
/// Directory containing commands converted into skills during plugin installation.
const MIGRATED_COMMAND_SKILLS_DIR: &str = "migrated-command-skills";

/// Returns the install-time command migration output directory for a plugin.
pub fn migrated_command_skills_root(plugin_root: &AbsolutePathBuf) -> AbsolutePathBuf {
    plugin_root
        .join(PLUGIN_METADATA_DIR)
        .join(MIGRATED_COMMAND_SKILLS_DIR)
}
