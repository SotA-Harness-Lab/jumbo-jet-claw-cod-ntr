// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code compatibility: skills whose frontmatter has `paths:`.
//!
//! Claude Code keeps such a skill out of the model's list, and out of reach of the `Skill`
//! tool, until a file its globs cover (relative to the working directory, read as a
//! rule's `paths:`) is worked on; from then on it is offered for the rest of the session.
//! Here the skills of a step are offered with those not brought up yet disabled, and with
//! `skillOverrides` of Claude Code's settings applied.

use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;

use codex_extension_api::ExtensionData;
use codex_skills_extension::HostSkillsSnapshot;
use codex_skills_extension::SkillLoadOutcome;
use codex_utils_path_uri::PathUri;

/// How many files worked on are kept until the skills are first offered.
const MAX_PENDING_FILES: usize = 1_000;

/// The conditional skills of one session.
#[derive(Default)]
struct ConditionalSkills(Mutex<ConditionalSkillsState>);

#[derive(Default)]
struct ConditionalSkillsState {
    /// The snapshot `globs` was read from, kept so that its address stays its own.
    source: Option<Arc<HostSkillsSnapshot>>,
    /// The globs of each skill of `source` that has `paths:`.
    globs: HashMap<PathUri, Vec<String>>,
    /// Files worked on before the skills were first offered.
    touched: Vec<PathBuf>,
    /// The conditional skills a file was worked on for.
    activated: HashSet<PathUri>,
    /// The snapshot last offered for `source`, with the number of skills it disables.
    offered: Option<(usize, Arc<HostSkillsSnapshot>)>,
    /// `skillOverrides` of Claude Code's settings, read with `globs`.
    overrides: HashMap<String, codex_claude_compat::SkillOverride>,
}

impl ConditionalSkills {
    fn state(&self) -> MutexGuard<'_, ConditionalSkillsState> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Notes the files a tool call worked on, for the skills with `paths:`, and looks for the
/// `.claude/skills` folders between them and the working directory, in a trusted project.
pub(crate) async fn files_worked_on(
    session_data: &ExtensionData,
    cwd: &Path,
    files: &[PathBuf],
    include_project: bool,
) {
    {
        let conditional = session_data.get_or_init(ConditionalSkills::default);
        let mut state = conditional.state();
        if state.source.is_some() {
            let activated = activated_skills(&state.globs, &state.activated, cwd, files);
            state.activated.extend(activated);
        } else if state.touched.len() < MAX_PENDING_FILES {
            state.touched.extend(files.iter().cloned());
        }
    }
    if include_project {
        crate::claude_nested_skills::discover(session_data, cwd, files).await;
    }
}

/// The skills of `snapshot` to offer now: those with `paths:` for which no file has been
/// worked on yet in this session are disabled.
pub(crate) async fn offered_skills(
    session_data: &ExtensionData,
    cwd: &Path,
    snapshot: Arc<HostSkillsSnapshot>,
) -> Arc<HostSkillsSnapshot> {
    if !codex_claude_compat::enabled() {
        return snapshot;
    }
    offer_skills(session_data, cwd, snapshot).await
}

async fn offer_skills(
    session_data: &ExtensionData,
    cwd: &Path,
    snapshot: Arc<HostSkillsSnapshot>,
) -> Arc<HostSkillsSnapshot> {
    let conditional = session_data.get_or_init(ConditionalSkills::default);
    let known = conditional
        .state()
        .source
        .as_ref()
        .is_some_and(|source| std::ptr::eq(source.outcome(), snapshot.outcome()));
    if !known {
        let globs = read_globs(snapshot.outcome()).await;
        let overrides = read_skill_overrides(cwd);
        let mut state = conditional.state();
        state.source = Some(Arc::clone(&snapshot));
        state.globs = globs;
        state.overrides = overrides;
        state.offered = None;
    }

    let mut state = conditional.state();
    let touched = std::mem::take(&mut state.touched);
    let activated = activated_skills(&state.globs, &state.activated, cwd, &touched);
    state.activated.extend(activated);
    let hidden = state
        .globs
        .keys()
        .filter(|path| !state.activated.contains(*path))
        .cloned()
        .collect::<HashSet<_>>();
    if hidden.is_empty()
        && state.overrides.is_empty()
        && nested_name_clashes(snapshot.outcome(), cwd).is_empty()
    {
        return snapshot;
    }
    if let Some((count, offered)) = &state.offered
        && *count == hidden.len()
    {
        return Arc::clone(offered);
    }
    let mut outcome = snapshot.outcome().clone();
    outcome.disabled_paths.extend(hidden.iter().cloned());
    apply_skill_overrides(&mut outcome, &state.overrides);
    for (index, name) in nested_name_clashes(&outcome, cwd) {
        outcome.skills[index].name = name;
    }
    let offered = Arc::new(HostSkillsSnapshot::new(Arc::new(outcome)));
    state.offered = Some((hidden.len(), Arc::clone(&offered)));
    offered
}

/// `skillOverrides` of Claude Code's settings files for a session in `cwd`: the user's, the
/// project's and the local ones. They only take skills away from the model or the user.
fn read_skill_overrides(cwd: &Path) -> HashMap<String, codex_claude_compat::SkillOverride> {
    // Unit tests never read the real home directory's Claude Code settings.
    if cfg!(test) {
        return HashMap::new();
    }
    let home = dirs::home_dir();
    let claude_home = codex_claude_compat::user_config_dir();
    let settings =
        codex_claude_compat::settings_paths(claude_home.as_deref(), home.as_deref(), Some(cwd))
            .iter()
            .filter_map(|path| codex_claude_compat::read_settings(path).ok().flatten())
            .collect::<Vec<_>>();
    codex_claude_compat::skill_overrides(settings.iter())
}

/// Applies `skillOverrides` to the skills of `outcome` other than plugins': `off` disables a
/// skill, `user-invocable-only` keeps the model from invoking it, `name-only` lists it
/// without its description.
fn apply_skill_overrides(
    outcome: &mut SkillLoadOutcome,
    overrides: &HashMap<String, codex_claude_compat::SkillOverride>,
) {
    use codex_claude_compat::SkillOverride;
    let mut off = Vec::new();
    for skill in outcome
        .skills
        .iter_mut()
        .filter(|skill| skill.plugin_id.is_none() && skill.remote_plugin_id.is_none())
    {
        match overrides.get(&skill.name) {
            Some(SkillOverride::Off) => off.push(skill.path_to_skills_md.clone()),
            Some(SkillOverride::UserInvocableOnly) => {
                skill
                    .policy
                    .get_or_insert_with(Default::default)
                    .allow_implicit_invocation = Some(false);
            }
            Some(SkillOverride::NameOnly) => {
                skill.description = String::new();
                skill.short_description = None;
            }
            None => {}
        }
    }
    outcome.disabled_paths.extend(off);
}

/// The skills of `.claude/skills` folders below `cwd` whose name another skill has too, each
/// with the name Claude Code gives it then: the folder's directory relative to `cwd`, `:`,
/// and the skill's name (`apps/web/.claude/skills/deploy` is `apps/web:deploy`).
fn nested_name_clashes(outcome: &SkillLoadOutcome, cwd: &Path) -> Vec<(usize, String)> {
    let mut counts = HashMap::<&str, usize>::new();
    for skill in &outcome.skills {
        *counts.entry(skill.name.as_str()).or_default() += 1;
    }
    outcome
        .skills
        .iter()
        .enumerate()
        .filter(|(_, skill)| counts.get(skill.name.as_str()).copied().unwrap_or(0) > 1)
        .filter_map(|(index, skill)| {
            let path = skill.path_to_skills_md.to_abs_path().ok()?;
            // `<dir>/.claude/skills/<name>/SKILL.md`
            let skills_dir = path.as_path().parent()?.parent()?;
            let dot_claude = skills_dir.parent()?;
            if skills_dir.file_name()? != "skills" || dot_claude.file_name()? != ".claude" {
                return None;
            }
            let dir = dot_claude.parent()?.strip_prefix(cwd).ok()?;
            let dir = dir.to_str().filter(|dir| !dir.is_empty())?;
            Some((index, format!("{}:{}", dir.replace('\\', "/"), skill.name)))
        })
        .collect()
}

/// The conditional skills not yet `activated` that one of `touched` brings up.
fn activated_skills(
    globs: &HashMap<PathUri, Vec<String>>,
    activated: &HashSet<PathUri>,
    cwd: &Path,
    touched: &[PathBuf],
) -> Vec<PathUri> {
    if touched.is_empty() {
        return Vec::new();
    }
    globs
        .iter()
        .filter(|(path, _)| !activated.contains(*path))
        .filter(|(_, globs)| {
            touched
                .iter()
                .any(|file| codex_claude_compat::glob_matches(globs, cwd, file))
        })
        .map(|(path, _)| path.clone())
        .collect()
}

/// The `paths:` globs of the enabled skills of `outcome` that have them, read from their
/// `SKILL.md` on this host. A file that cannot be read here is offered from the start.
async fn read_globs(outcome: &SkillLoadOutcome) -> HashMap<PathUri, Vec<String>> {
    let mut globs = HashMap::new();
    for skill in outcome
        .skills
        .iter()
        .filter(|skill| outcome.is_skill_enabled(skill))
    {
        let Ok(path) = skill.path_to_skills_md.to_abs_path() else {
            continue;
        };
        let Ok(contents) = tokio::fs::read_to_string(path.as_path()).await else {
            continue;
        };
        if let Some(paths) = codex_claude_compat::skill_frontmatter(&contents).paths {
            globs.insert(skill.path_to_skills_md.clone(), paths);
        }
    }
    globs
}

#[cfg(test)]
#[path = "claude_skill_paths_tests.rs"]
mod tests;
