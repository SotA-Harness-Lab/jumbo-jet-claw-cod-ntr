// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: invoke skills as /name; grant a skill's allowed-tools; run a
// skill's shell commands

use std::collections::HashSet;

use std::path::Path;

use codex_claude_compat::SkillExecutionVariables;
use codex_claude_compat::SkillFrontmatter;
use codex_claude_compat::SkillShellHost;
use codex_exec_server::EnvironmentAccess;
use codex_extension_api::ContextualUserFragment;
use codex_protocol::user_input::UserInput;
use codex_skills::SkillMetadata;
use codex_skills::normalize_skill_path;

use crate::HostSkillsSnapshot;
use crate::claude_grants::skill_tool_grants;
use crate::claude_invocation::expand_explicit_skill;
use crate::claude_invocation::invoked_with_slash;
use crate::fragments::SkillInstructions;
use crate::render::truncate_main_prompt_contents;

/// Host skill prompts already supplied or superseded by an extension.
///
/// Core preserves its host skill invocation lifecycle while avoiding duplicate
/// prompts and retaining executor/cloud skill precedence.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InjectedHostSkillPrompts {
    paths: HashSet<String>,
    superseded_paths: HashSet<String>,
}

impl InjectedHostSkillPrompts {
    pub fn insert_path(&mut self, path: impl Into<String>) {
        let path = path.into();
        self.paths.insert(normalize_host_skill_path(&path));
        self.paths.insert(path);
    }

    pub fn insert_superseded_path(&mut self, path: impl Into<String>) {
        let path = path.into();
        self.superseded_paths
            .insert(normalize_host_skill_path(&path));
        self.insert_path(path);
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    pub fn contains_path(&self, path: &str) -> bool {
        self.paths.contains(path) || self.paths.contains(&normalize_host_skill_path(path))
    }

    pub fn is_superseded_path(&self, path: &str) -> bool {
        self.superseded_paths
            .contains(&normalize_host_skill_path(path))
    }
}

/// Prompt fragments and read outcomes for a set of selected host skills.
pub struct HostSkillPrompts {
    pub fragments: Vec<Box<dyn ContextualUserFragment + Send>>,
    pub injected: Vec<SkillMetadata>,
    pub warnings: Vec<String>,
    /// The permission rules the skills' `allowed-tools` grant for the turn.
    pub claude_allowed_tools: Vec<String>,
    /// The texts of the skills, whose `disallowed-tools` the turn takes away.
    pub claude_skill_texts: Vec<String>,
    /// The frontmatter of the skills invoked as `/<name>`, whose `model` and `effort` the
    /// turn takes.
    pub claude_invoked_frontmatter: Vec<SkillFrontmatter>,
    /// The message that stopped a skill invoked as `/<name>`: one of its shell commands was
    /// refused or failed, and the turn ends without a request.
    pub claude_aborted: Option<String>,
}

fn normalize_host_skill_path(path: &str) -> String {
    normalize_skill_path(path).replace('\\', "/")
}

impl HostSkillsSnapshot {
    /// Reads selected host skills and builds their model-visible prompt fragments.
    ///
    /// Core calls this directly, including for hosts without an installed skills extension.
    ///
    /// `user_input` and `session_id` (the thread's id) are used to expand a skill invoked
    /// in Claude Code's way, as `/<name> <arguments>`; `shell` runs the shell commands of
    /// such a skill, unless `injected` holds it (an extension expanded it already).
    #[expect(
        clippy::too_many_arguments,
        reason = "the turn's input and the skill shell join the loader's own context"
    )]
    #[tracing::instrument(
        level = "trace",
        skip_all,
        fields(selected_skill_count = selected_skills.len())
    )]
    pub async fn load_skill_prompts(
        &self,
        selected_skills: &[SkillMetadata],
        accessors: &[&dyn EnvironmentAccess],
        user_input: &[UserInput],
        session_id: &str,
        variables: &SkillExecutionVariables,
        shell: Option<&dyn SkillShellHost>,
        injected: Option<&InjectedHostSkillPrompts>,
    ) -> HostSkillPrompts {
        let mut prompts = HostSkillPrompts {
            fragments: Vec::with_capacity(selected_skills.len()),
            injected: Vec::with_capacity(selected_skills.len()),
            warnings: Vec::new(),
            claude_allowed_tools: Vec::new(),
            claude_skill_texts: Vec::new(),
            claude_invoked_frontmatter: Vec::new(),
            claude_aborted: None,
        };

        for skill in selected_skills {
            match self.read_skill_text(skill, accessors).await {
                Ok(contents) => {
                    let path = skill.path_to_skills_md.inferred_native_path_string();
                    let grants =
                        skill_tool_grants(&contents, &path, variables.project_dir.as_deref());
                    prompts.claude_allowed_tools.extend(grants.iter().cloned());
                    prompts.claude_skill_texts.push(contents.clone());
                    let invoked = invoked_with_slash(&skill.name, user_input);
                    if invoked {
                        prompts.claude_invoked_frontmatter.push(
                            codex_claude_compat::skill_frontmatter_at(&contents, Path::new(&path)),
                        );
                    }
                    let contents = expand_explicit_skill(
                        contents,
                        &skill.name,
                        &path,
                        session_id,
                        user_input,
                        variables,
                    );
                    let shell = shell.filter(|_| {
                        invoked && !injected.is_some_and(|injected| injected.contains_path(&path))
                    });
                    let contents = match shell {
                        Some(shell) => match shell.expand(&contents, grants).await {
                            Ok(contents) => contents,
                            Err(message) => {
                                prompts.claude_aborted = Some(message);
                                break;
                            }
                        },
                        None => contents,
                    };
                    let (contents, truncated) = if self.outcome().is_agent_plugin_skill(skill) {
                        truncate_main_prompt_contents(&contents)
                    } else {
                        (contents, false)
                    };
                    if truncated {
                        prompts.warnings.push(format!(
                            "Skill `{}` exceeded the main prompt context limit and was truncated.",
                            skill.name
                        ));
                    }
                    prompts.fragments.push(Box::new(SkillInstructions {
                        name: skill.name.clone(),
                        path,
                        contents,
                        resource_access: None,
                    }));
                    prompts.injected.push(skill.clone());
                }
                Err(err) => {
                    prompts.warnings.push(format!(
                        "Failed to load skill {} at {}: {err:#}",
                        skill.name,
                        skill.path_to_skills_md.inferred_native_path_string()
                    ));
                }
            }
        }

        prompts
    }
}
