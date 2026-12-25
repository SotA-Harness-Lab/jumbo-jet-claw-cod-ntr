// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: detect a skill read through the Read tool

use codex_exec_server::LOCAL_ENVIRONMENT_ID;
use codex_extension_api::ExtensionData;
use codex_protocol::protocol::SkillScope;
use codex_skills::ImplicitSkillAccess;
use codex_skills::SkillMetadata;
use codex_skills::detect_implicit_skill_invocation_for_command;
use codex_skills::detect_implicit_skill_invocation_for_read;
use codex_skills::implicit_skill_accesses_for_command;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathUri;

use crate::HostSkillsSnapshot;
use crate::catalog::SkillAuthority;
use crate::catalog::SkillCatalogEntry;
use crate::catalog::SkillResourceId;
use crate::catalog::SkillSourceKind;
use crate::catalog::SkillSourceLocation;

/// The skill that a command or a file read reaches.
#[derive(Clone, Debug)]
pub struct SkillInvocation {
    pub skill_name: String,
    pub location: SkillInvocationLocation,
    /// The plugin that provides the route the access used.
    pub plugin_id: Option<String>,
}

/// Where the invoked skill's main prompt lives.
#[derive(Clone, Debug)]
pub enum SkillInvocationLocation {
    /// A skill loaded from the host; `path` is its `SKILL.md`.
    Host { path: PathUri, scope: SkillScope },
    /// A skill of the step's catalog; `id` is its main prompt resource.
    Resource {
        id: String,
        scope: Option<SkillScope>,
    },
}

impl SkillCatalogEntry {
    /// Uses merged identity and scope, with plugin attribution from the route actually used.
    pub(crate) fn invocation(&self, source: &SkillSourceLocation) -> SkillInvocation {
        let location = if source.authority.kind == SkillSourceKind::Host
            && let Some(scope) = self.invocation_scope
            && let Ok(path) = PathUri::from_host_native_path(source.main_prompt.as_str())
        {
            SkillInvocationLocation::Host { path, scope }
        } else {
            SkillInvocationLocation::Resource {
                id: self.main_prompt.as_str().to_owned(),
                scope: self.invocation_scope,
            }
        };
        SkillInvocation {
            skill_name: self.name.clone(),
            location,
            plugin_id: source.plugin_id.clone(),
        }
    }
}

/// Identifies the executor-owned or host-owned skill referenced by a command.
pub fn detect_implicit_skill_invocation(
    turn_store: &ExtensionData,
    step_store: &ExtensionData,
    environment_id: &str,
    command: &str,
    workdir: &PathUri,
    native_workdir: Option<&AbsolutePathBuf>,
) -> Option<SkillInvocation> {
    if environment_id == LOCAL_ENVIRONMENT_ID
        && let Some(native_workdir) = native_workdir
        && let Some(host_snapshot) = HostSkillsSnapshot::for_step(step_store, turn_store)
        && let Some(skill) = detect_implicit_skill_invocation_for_command(
            host_snapshot.outcome(),
            command,
            native_workdir,
        )
    {
        return Some(host_skill_invocation(skill));
    }

    executor_skill_invocation(
        step_store,
        environment_id,
        implicit_skill_accesses_for_command(command, workdir),
    )
}

/// Identifies the executor-owned or host-owned skill whose document a file tool reads at
/// `path`: the skill a command reading that file is taken to invoke.
pub fn detect_implicit_skill_read(
    turn_store: &ExtensionData,
    step_store: &ExtensionData,
    environment_id: &str,
    path: &PathUri,
    native_path: Option<&AbsolutePathBuf>,
) -> Option<SkillInvocation> {
    if environment_id == LOCAL_ENVIRONMENT_ID
        && let Some(native_path) = native_path
        && let Some(host_snapshot) = HostSkillsSnapshot::for_step(step_store, turn_store)
        && let Some(skill) =
            detect_implicit_skill_invocation_for_read(host_snapshot.outcome(), native_path)
    {
        return Some(host_skill_invocation(skill));
    }

    executor_skill_invocation(
        step_store,
        environment_id,
        vec![ImplicitSkillAccess::Document(path.clone())],
    )
}

fn host_skill_invocation(skill: SkillMetadata) -> SkillInvocation {
    SkillInvocation {
        skill_name: skill.name,
        location: SkillInvocationLocation::Host {
            path: skill.path_to_skills_md,
            scope: skill.scope,
        },
        plugin_id: skill.plugin_id,
    }
}

/// The executor skill of the step's catalog that one of `accesses` reaches.
fn executor_skill_invocation(
    step_store: &ExtensionData,
    environment_id: &str,
    accesses: Vec<ImplicitSkillAccess>,
) -> Option<SkillInvocation> {
    if accesses.is_empty() {
        return None;
    }
    let step_state = step_store.get::<crate::step_state::SkillsStepState>()?;
    let step_catalog = &step_state.catalog;
    for access in accesses {
        let matches_route = |authority: &SkillAuthority, main_prompt: &SkillResourceId| {
            if authority.kind != SkillSourceKind::Executor
                || main_prompt.environment_id() != Some(environment_id)
            {
                return false;
            }
            let Some((_, skill_path)) = main_prompt.environment_path() else {
                return false;
            };
            match &access {
                ImplicitSkillAccess::Document(path) => path == skill_path,
                ImplicitSkillAccess::Script(path) => skill_path
                    .parent()
                    .and_then(|skill_dir| skill_dir.join("scripts").ok())
                    .is_some_and(|scripts_dir| path.starts_with(&scripts_dir)),
            }
        };
        for entry in step_catalog.merged.entries.iter().filter(|entry| {
            matches!(
                entry.authority.kind,
                SkillSourceKind::Cloud | SkillSourceKind::Executor
            )
        }) {
            if entry.enabled && matches_route(&entry.authority, &entry.main_prompt) {
                return Some(entry.invocation(&entry.primary_source()));
            }
            if let Some(source) = entry.sources.iter().find(|source| {
                source.enabled && matches_route(&source.authority, &source.main_prompt)
            }) {
                return Some(entry.invocation(source));
            }
        }
    }

    None
}

#[cfg(test)]
#[path = "invocation_tests.rs"]
mod tests;
