// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A Claude Code subagent's own memory (`memory: user`, `project` or `local`): a directory
//! that persists across the agent's runs, shown to it with Claude Code's instructions for
//! auto memory under a heading of its own.

use std::path::MAIN_SEPARATOR;
use std::path::Path;
use std::path::PathBuf;

use crate::CLAUDE_DIR;
use crate::memory::auto_memory_dir;
use crate::memory::truncate_memory_index;
use crate::memory_instructions::auto_memory_base_dir;
use crate::memory_instructions::auto_memory_instructions_text;
use crate::memory_instructions::with_claude_tool_names;

const REMOTE_MEMORY_DIR_ENV: &str = "CLAUDE_CODE_REMOTE_MEMORY_DIR";
const EXTRA_GUIDELINES_ENV: &str = "CLAUDE_COWORK_MEMORY_EXTRA_GUIDELINES";

const HEADING: &str = codex_prompt_texts::text!("claude-compat/agent_memory/heading.md");
const SCOPE_USER: &str = codex_prompt_texts::text!("claude-compat/agent_memory/scope_user.md");
const SCOPE_PROJECT: &str =
    codex_prompt_texts::text!("claude-compat/agent_memory/scope_project.md");
const SCOPE_LOCAL: &str = codex_prompt_texts::text!("claude-compat/agent_memory/scope_local.md");
const INDEX_HEADING: &str =
    codex_prompt_texts::text!("claude-compat/agent_memory/index_heading.md");
const EMPTY_INDEX: &str = codex_prompt_texts::text!("claude-compat/agent_memory/empty_index.md");

/// Where a subagent keeps its memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentMemoryScope {
    /// `<memory base>/agent-memory/<agent>/`, shared by all projects.
    User,
    /// `<cwd>/.claude/agent-memory/<agent>/`, checked in with the project.
    Project,
    /// `<cwd>/.claude/agent-memory-local/<agent>/`, kept out of version control.
    Local,
}

impl AgentMemoryScope {
    /// The scope a `memory` value names; `None` for any other value, which Claude Code
    /// ignores.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "project" => Some(Self::Project),
            "local" => Some(Self::Local),
            _ => None,
        }
    }

    fn note(self) -> &'static str {
        match self {
            Self::User => SCOPE_USER,
            Self::Project => SCOPE_PROJECT,
            Self::Local => SCOPE_LOCAL,
        }
    }
}

/// The memory directory of the agent `agent_type` in `scope`, for a session in `cwd` whose
/// project (the main checkout of its repository) is `project_root`. A `:` of a plugin's
/// agent name becomes `-`. With `CLAUDE_CODE_REMOTE_MEMORY_DIR` set, the user scope is
/// under it and the local scope in its project's directory there. `None` only for a local
/// scope whose project path is too long to be named that way.
pub fn agent_memory_dir(
    scope: AgentMemoryScope,
    agent_type: &str,
    claude_home: &Path,
    cwd: &Path,
    project_root: &Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<PathBuf> {
    let dir_name = agent_type.replace(':', "-");
    match scope {
        AgentMemoryScope::User => Some(
            auto_memory_base_dir(claude_home, env)
                .join("agent-memory")
                .join(dir_name),
        ),
        AgentMemoryScope::Project => Some(cwd.join(CLAUDE_DIR).join("agent-memory").join(dir_name)),
        AgentMemoryScope::Local => match env(REMOTE_MEMORY_DIR_ENV).filter(|dir| !dir.is_empty()) {
            Some(remote) => {
                let project = auto_memory_dir(Path::new(&remote), project_root)?;
                Some(project.parent()?.join("agent-memory-local").join(dir_name))
            }
            None => Some(
                cwd.join(CLAUDE_DIR)
                    .join("agent-memory-local")
                    .join(dir_name),
            ),
        },
    }
}

/// What Claude Code adds to the system prompt of an agent with a memory in `memory_dir`:
/// its auto memory instructions under the heading "Persistent Agent Memory", with Claude
/// Code's tool names, the note of the scope and `CLAUDE_COWORK_MEMORY_EXTRA_GUIDELINES`,
/// then the agent's `MEMORY.md` (`index`, its contents when it has any), cut as auto
/// memory's index is.
pub fn agent_memory_instructions(
    scope: AgentMemoryScope,
    memory_dir: &Path,
    index: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> String {
    let mut dir = memory_dir.display().to_string();
    if !dir.ends_with(MAIN_SEPARATOR) {
        dir.push(MAIN_SEPARATOR);
    }
    let instructions = with_claude_tool_names(&auto_memory_instructions_text(&dir));
    // The template starts with auto memory's own heading.
    let body = instructions
        .split_once('\n')
        .map_or("", |(_heading, body)| body);
    let mut text = format!("{HEADING}\n{body}\n\n{}", scope.note());
    if let Some(extra) = env(EXTRA_GUIDELINES_ENV).filter(|extra| !extra.trim().is_empty()) {
        text.push('\n');
        text.push_str(&extra);
    }
    text.push_str("\n\n");
    text.push_str(INDEX_HEADING);
    text.push_str("\n\n");
    match index.filter(|index| !index.trim().is_empty()) {
        Some(index) => text.push_str(&truncate_memory_index(index)),
        None => text.push_str(EMPTY_INDEX),
    }
    text
}

#[cfg(test)]
#[path = "agent_memory_tests.rs"]
mod tests;
