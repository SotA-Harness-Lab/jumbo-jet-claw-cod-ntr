// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code compatibility: the `InstructionsLoaded` hooks, told of each Claude Code
//! instruction file the session loads, as Claude Code tells them. The files loaded with the
//! context are reported when the session starts and again after a compaction; a rule or a
//! `CLAUDE.md` below the working directory when a file it covers is worked on. Claude Code's
//! auto memory (`MEMORY.md`) is not an instruction file for them.

use std::path::PathBuf;

use codex_claude_compat::InstructionExcludes;
use codex_claude_compat::InstructionFile;
use codex_claude_compat::InstructionKind;
use codex_claude_compat::LocalFiles;
use codex_hooks::InstructionsLoadedRequest;

use crate::hook_runtime::claude_only_common;
use crate::session::session::Session;
use crate::session::turn_context::TurnContext;

/// Reports the instruction files loaded with the context: at the start of the session, or
/// after a compaction when `compact` is set. A file brought in by an `@` import is reported
/// as `include`.
pub(crate) async fn loaded_with_context(sess: &Session, turn_context: &TurnContext, compact: bool) {
    let hooks = sess.hooks();
    if !codex_claude_compat::enabled() || !hooks.has_instructions_loaded_hooks() {
        return;
    }
    let reason = if compact { "compact" } else { "session_start" };
    let common = claude_only_common(sess, turn_context).await;
    for (file, memory_type) in context_files(turn_context).await {
        let load_reason = if file.parent.is_some() {
            "include"
        } else {
            reason
        };
        hooks.spawn_instructions_loaded(InstructionsLoadedRequest {
            common: common.clone(),
            file_path: file.path,
            memory_type: memory_type.to_string(),
            load_reason: load_reason.to_string(),
            globs: file.globs,
            trigger_file_path: None,
            parent_file_path: file.parent,
        });
    }
}

/// Reports the instruction files shown to the model because of the file each is paired
/// with, which the model worked on.
pub(crate) async fn loaded_for_files(
    sess: &Session,
    turn_context: &TurnContext,
    files: Vec<(InstructionFile, PathBuf)>,
) {
    let hooks = sess.hooks();
    if files.is_empty() || !hooks.has_instructions_loaded_hooks() {
        return;
    }
    let common = claude_only_common(sess, turn_context).await;
    for (file, trigger) in files {
        let Some(memory_type) = memory_type(file.kind) else {
            continue;
        };
        let load_reason = if file.globs.is_some() {
            "path_glob_match"
        } else if file.parent.is_some() {
            "include"
        } else {
            "nested_traversal"
        };
        hooks.spawn_instructions_loaded(InstructionsLoadedRequest {
            common: common.clone(),
            file_path: file.path,
            memory_type: memory_type.to_string(),
            load_reason: load_reason.to_string(),
            globs: file.globs,
            trigger_file_path: Some(trigger),
            parent_file_path: file.parent,
        });
    }
}

/// Claude Code's `memory_type` for a file of `kind`; `None` for the auto memory.
fn memory_type(kind: InstructionKind) -> Option<&'static str> {
    match kind {
        InstructionKind::User => Some("User"),
        InstructionKind::Project => Some("Project"),
        InstructionKind::Local => Some("Local"),
        InstructionKind::AutoMemory => None,
    }
}

/// The instruction files the context is built with, each with its `memory_type`, in the
/// order Claude Code loads them: the managed ones, the user's, then the project's. They are
/// read from this host, as the files shown for a file worked on are.
async fn context_files(turn_context: &TurnContext) -> Vec<(InstructionFile, &'static str)> {
    let home_dir = dirs::home_dir();
    let claude_home = codex_claude_compat::user_config_dir();
    let mut files = Vec::new();
    let managed_dir = codex_claude_compat::managed_dir();
    match codex_claude_compat::managed_instructions(&LocalFiles, &managed_dir, home_dir.as_deref())
        .await
    {
        Ok(managed) => files.extend(managed.into_iter().map(|file| (file, "Managed"))),
        Err(err) => tracing::warn!(
            "failed to list Claude Code's managed instructions for `InstructionsLoaded`: {err}"
        ),
    }
    if let Some(claude_home) = &claude_home {
        let source = InstructionExcludes::load(
            &LocalFiles,
            Some(claude_home.as_path()),
            home_dir.as_deref(),
            /*project_dir*/ None,
        );
        match codex_claude_compat::user_instructions(&source, claude_home, home_dir.as_deref())
            .await
        {
            Ok(user) => files.extend(user.into_iter().map(|file| (file, "User"))),
            Err(err) => tracing::warn!(
                "failed to list Claude Code's user instructions for `InstructionsLoaded`: {err}"
            ),
        }
    }
    let Some(environment) = turn_context.initial_environments.turn_environments().next() else {
        return files;
    };
    // Instruction files are read from this host, so a remote executor is out of reach.
    if environment.environment().is_remote() {
        return files;
    }
    let Ok(cwd) = environment.cwd().to_abs_path() else {
        return files;
    };
    let source = InstructionExcludes::load(
        &LocalFiles,
        claude_home.as_deref(),
        home_dir.as_deref(),
        turn_context
            .config
            .active_project
            .is_trusted()
            .then_some(cwd.as_path()),
    );
    let project = crate::agents_md::claude_project_files(
        &source,
        &LocalFiles,
        cwd.as_path(),
        home_dir.as_deref(),
        &turn_context.config.workspace_roots,
        // The warnings were given when the files were loaded for the context.
        &mut Vec::new(),
    )
    .await;
    files.extend(
        project
            .into_iter()
            .filter_map(|file| memory_type(file.kind).map(|memory_type| (file, memory_type))),
    );
    files
}
