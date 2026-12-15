// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;
use std::path::PathBuf;

use pretty_assertions::assert_eq;

use super::AgentMemoryScope;
use super::agent_memory_dir;
use super::agent_memory_instructions;

fn no_env(_: &str) -> Option<String> {
    None
}

#[test]
fn each_scope_has_its_directory() {
    let home = Path::new("/home/u/.claude");
    let cwd = Path::new("/work/app");
    let dir = |scope| agent_memory_dir(scope, "plug:reviewer", home, cwd, cwd, &no_env);
    assert_eq!(
        dir(AgentMemoryScope::User),
        Some(PathBuf::from("/home/u/.claude/agent-memory/plug-reviewer"))
    );
    assert_eq!(
        dir(AgentMemoryScope::Project),
        Some(PathBuf::from(
            "/work/app/.claude/agent-memory/plug-reviewer"
        ))
    );
    assert_eq!(
        dir(AgentMemoryScope::Local),
        Some(PathBuf::from(
            "/work/app/.claude/agent-memory-local/plug-reviewer"
        ))
    );
}

#[test]
fn a_remote_memory_directory_holds_the_user_and_local_scopes() {
    let env =
        |name: &str| (name == "CLAUDE_CODE_REMOTE_MEMORY_DIR").then(|| "/mnt/memory".to_string());
    let home = Path::new("/home/u/.claude");
    let cwd = Path::new("/work/app/sub");
    let root = Path::new("/work/app");
    assert_eq!(
        agent_memory_dir(AgentMemoryScope::User, "w", home, cwd, root, &env),
        Some(PathBuf::from("/mnt/memory/agent-memory/w"))
    );
    assert_eq!(
        agent_memory_dir(AgentMemoryScope::Local, "w", home, cwd, root, &env),
        Some(PathBuf::from(
            "/mnt/memory/projects/-work-app/agent-memory-local/w"
        ))
    );
    assert_eq!(
        agent_memory_dir(AgentMemoryScope::Project, "w", home, cwd, root, &env),
        Some(PathBuf::from("/work/app/sub/.claude/agent-memory/w"))
    );
}

#[test]
fn instructions_name_the_directory_scope_and_index() {
    let dir = Path::new("/home/u/.claude/agent-memory/w");
    let text = agent_memory_instructions(AgentMemoryScope::User, dir, None, &no_env);
    assert!(text.starts_with("# Persistent Agent Memory\n\n"), "{text}");
    assert!(text.contains("`/home/u/.claude/agent-memory/w/`"), "{text}");
    assert!(text.contains("with the Write tool"), "{text}");
    assert!(text.contains(
        "future conversations.\n\n- Since this memory is user-scope, keep learnings general since they apply across all projects\n\n## MEMORY.md\n\nYour MEMORY.md is currently empty."
    ), "{text}");

    let extra = |name: &str| {
        (name == "CLAUDE_COWORK_MEMORY_EXTRA_GUIDELINES").then(|| "Keep it short.".to_string())
    };
    let text = agent_memory_instructions(
        AgentMemoryScope::Local,
        dir,
        Some("- [Style](style.md) — house style\n"),
        &extra,
    );
    assert!(text.contains(
        "tailor your memories to this project and machine\nKeep it short.\n\n## MEMORY.md\n\n- [Style](style.md) — house style"
    ), "{text}");
    assert!(!text.contains("currently empty"), "{text}");
}
