// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: invoke skills as /name

mod aliases;
pub mod catalog;
mod catalog_delta;
mod catalog_observability;
mod catalog_prompt;
mod catalog_state;
mod claude_grants;
mod claude_invocation;
mod config;
mod extension;
mod fragments;
mod host_aliases;
mod host_outcome;
mod host_prompt;
mod host_roots;
mod host_service;
mod host_snapshot;
mod invocation;
mod loader;
mod preparation;
pub mod provider;
mod render;
mod render_observability;
mod required;
mod selection;
mod sources;
mod state;
mod step_state;
mod telemetry;
mod tools;
mod warnings;
mod world_state;
mod world_state_catalogs;

pub use catalog::merge_catalogs;
pub use claude_grants::denied_skill_tools;
pub use claude_grants::deny_skill_tools;
pub use claude_grants::grant_skill_tools;
pub use claude_grants::granted_skill_tools;
pub use claude_grants::skill_tool_grants;
pub use config::SkillsExtensionConfig;
pub use extension::install;
pub use extension::install_with_providers;
pub use host_outcome::SkillLoadOutcome;
pub use host_prompt::HostSkillPrompts;
pub use host_prompt::InjectedHostSkillPrompts;
pub use host_service::HostSkillsLoadInput;
pub use host_service::HostSkillsRequest;
pub use host_service::HostSkillsService;
pub use host_snapshot::HostSkillsSnapshot;
pub use invocation::SkillInvocation;
pub use invocation::SkillInvocationLocation;
pub use invocation::detect_implicit_skill_invocation;
pub use invocation::detect_implicit_skill_read;
pub use provider::ExecutorSkillProvider;
pub use provider::FrozenCloudSkillProvider;
pub use provider::HostSkillProvider;
pub use provider::SkillProvider;
pub use required::EnvironmentSkillRequirements;
pub use required::validate_required_skills;
pub use sources::SkillProviderSource;
pub use sources::SkillProviders;
pub use state::SkillsThreadState;
pub use telemetry::record_plugin_turn_usage;

/// Allows the step's host catalog to abbreviate exactly reconstructible file paths.
pub struct CompressSkillPaths;

/// This step exposes both tools used by the bundled settings skill.
pub struct ShowSettingsSkill;

/// Selected environments whose discovery can use a turn-scoped filesystem grant.
pub struct TurnSkillFilesystemGrants {
    pub environment_ids: std::collections::HashSet<String>,
}

/// Recognizes persisted explicit skill prompts without exposing their fragment implementation.
pub fn is_skill_prompt_fragment(text: &str) -> bool {
    <fragments::SkillInstructions as codex_extension_api::ContextualUserFragment>::matches_text(
        text,
    )
}
