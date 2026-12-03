// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The working directory a `Bash` call's `cd` leaves for the next call, as in Claude Code:
//! it carries over while it stays inside the project (the session's working directory);
//! a command that ends outside puts the next one back in the project, and its result says
//! so. Subagents, like Claude Code's, always start in the project.
//!
//! The command reports where it ended through a file written after it (see
//! `codex_claude_compat::tools::bash::cwd_trailer`), which the exec runtime adds after
//! approval and lets the sandbox write. Commands on a remote executor are not followed.
//! The relative paths and default directories of `Read`, `Glob`, `Grep` and the other file
//! tools follow the same directory, as Claude Code's do.

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_protocol::protocol::SessionSource;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathUri;

use crate::session::session::Session;
use crate::session::turn_context::TurnEnvironment;
use crate::tools::context::ToolInvocation;

/// The directory the next `Bash` call of an environment starts in, when it is not the
/// project.
struct Carried {
    project: AbsolutePathBuf,
    cwd: AbsolutePathBuf,
}

/// The directory carried over in each environment, by environment id: a `cd` in one
/// environment leaves the others where they are.
#[derive(Default)]
struct ShellCwd(Mutex<HashMap<String, Carried>>);

/// Files the exec runtime writes a `Bash` command's final directory to, by call id.
#[derive(Default)]
struct CwdReports(Mutex<HashMap<String, AbsolutePathBuf>>);

/// Takes the file a `Bash` call asked its command to report its directory to, if any.
pub(crate) fn take_cwd_report(session: &Session, call_id: &str) -> Option<AbsolutePathBuf> {
    session
        .services
        .session_extension_data
        .get_or_init::<CwdReports>(CwdReports::default)
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(call_id)
}

/// Where the session's `Bash` commands start, for one call.
pub(super) struct Tracking {
    environment_id: String,
    project: AbsolutePathBuf,
    /// Where the call starts, when not in the project.
    pub(super) start: Option<AbsolutePathBuf>,
}

impl Tracking {
    /// `None` when the call's directory is not followed: in a subagent, or on a remote
    /// executor.
    pub(super) fn for_call(
        invocation: &ToolInvocation,
        environment: &TurnEnvironment,
    ) -> Option<Self> {
        if matches!(
            invocation.step_context.turn.session_source,
            SessionSource::SubAgent(_)
        ) || environment.environment().is_remote()
        {
            return None;
        }
        let project = environment.cwd().to_abs_path().ok()?;
        let environment_id = environment.selection.environment_id.clone();
        let start = carried(&invocation.session, &environment_id, &project);
        Some(Self {
            environment_id,
            project,
            start,
        })
    }

    /// Asks the exec runtime to report where the command `call_id` ends, to a file in a
    /// directory made for it; the directory is removed when the returned guard is dropped.
    pub(super) fn request_report(
        &self,
        session: &Session,
        call_id: &str,
    ) -> Option<(tempfile::TempDir, PathBuf)> {
        let directory = tempfile::Builder::new()
            .prefix("ccn-bash-cwd-")
            .tempdir()
            .ok()?;
        let file = directory.path().join("cwd");
        let absolute = AbsolutePathBuf::from_absolute_path(&file).ok()?;
        session
            .services
            .session_extension_data
            .get_or_init::<CwdReports>(CwdReports::default)
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(call_id.to_string(), absolute);
        Some((directory, file))
    }

    /// Records where a command that succeeded ended (`reported`, its `pwd -P`).
    pub(super) fn finish(&self, session: &Session, reported: &str) -> Finished {
        let project_display = self.project.as_path().display().to_string();
        let reported = Path::new(reported);
        let physical_project = std::fs::canonicalize(self.project.as_path()).ok();
        let (next, reset) = match next_cwd(
            self.start.as_ref().map(AbsolutePathBuf::as_path),
            self.project.as_path(),
            physical_project.as_deref(),
            reported,
        ) {
            // Calls run side by side: one that did not move must not undo another's `cd`.
            NextCwd::Unchanged => return Finished::default(),
            NextCwd::Project => (None, false),
            NextCwd::Carry(cwd) => (AbsolutePathBuf::from_absolute_path(&cwd).ok(), false),
            NextCwd::Reset => (None, true),
        };
        let old_cwd = self.start.clone().unwrap_or_else(|| self.project.clone());
        let new_cwd = next.clone().unwrap_or_else(|| self.project.clone());
        let state = state(session);
        let mut carried = state.0.lock().unwrap_or_else(PoisonError::into_inner);
        record_next(&mut carried, &self.environment_id, &self.project, next);
        drop(carried);
        Finished {
            reset_message: reset
                .then(|| codex_claude_compat::tools::bash::shell_reset_message(&project_display)),
            moved: (old_cwd != new_cwd).then_some((old_cwd, new_cwd)),
        }
    }
}

/// What a command's end did to the directory the next one starts in.
#[derive(Default)]
pub(super) struct Finished {
    /// The message for the model when the command ended outside the project.
    pub(super) reset_message: Option<String>,
    /// The directory before and after, when it changed (Claude Code's `CwdChanged`).
    pub(super) moved: Option<(AbsolutePathBuf, AbsolutePathBuf)>,
}

/// Where the next command starts, after one that started in `start` (the project when
/// `None`) ended in `reported`.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NextCwd {
    /// The command ended where it started; the directory carried over stays as it is.
    Unchanged,
    /// In the project.
    Project,
    /// In this directory inside the project.
    Carry(PathBuf),
    /// In the project again, since the command left it.
    Reset,
}

pub(super) fn next_cwd(
    start: Option<&Path>,
    project: &Path,
    physical_project: Option<&Path>,
    reported: &Path,
) -> NextCwd {
    let at_project = reported == project || physical_project == Some(reported);
    let unchanged = match start {
        Some(start) => reported == start,
        None => at_project,
    };
    if unchanged {
        NextCwd::Unchanged
    } else if at_project {
        NextCwd::Project
    } else if reported.starts_with(project)
        || physical_project.is_some_and(|physical| reported.starts_with(physical))
    {
        NextCwd::Carry(reported.to_path_buf())
    } else {
        NextCwd::Reset
    }
}

/// Records where the next command of `environment_id` starts: in `next`, or in the
/// project when `None`. Other environments keep theirs.
fn record_next(
    carried: &mut HashMap<String, Carried>,
    environment_id: &str,
    project: &AbsolutePathBuf,
    next: Option<AbsolutePathBuf>,
) {
    match next {
        Some(cwd) => {
            carried.insert(
                environment_id.to_string(),
                Carried {
                    project: project.clone(),
                    cwd,
                },
            );
        }
        None => {
            carried.remove(environment_id);
        }
    }
}

/// The directory carried over in `environment_id` for `project`, when it is still there.
fn carried_in(
    carried: &HashMap<String, Carried>,
    environment_id: &str,
    project: &AbsolutePathBuf,
) -> Option<AbsolutePathBuf> {
    carried
        .get(environment_id)
        .filter(|carried| &carried.project == project && carried.cwd.as_path().is_dir())
        .map(|carried| carried.cwd.clone())
}

fn state(session: &Session) -> std::sync::Arc<ShellCwd> {
    session
        .services
        .session_extension_data
        .get_or_init::<ShellCwd>(ShellCwd::default)
}

/// The directory carried over in `environment_id` for `project`, if it still exists.
fn carried(
    session: &Session,
    environment_id: &str,
    project: &AbsolutePathBuf,
) -> Option<AbsolutePathBuf> {
    let state = state(session);
    let state = state.0.lock().unwrap_or_else(PoisonError::into_inner);
    carried_in(&state, environment_id, project)
}

/// The directory relative paths of the Claude file tools resolve against: where `Bash`'s
/// `cd` left the session, or the environment's working directory.
pub(super) fn working_directory(
    invocation: &ToolInvocation,
    environment: &TurnEnvironment,
) -> PathUri {
    Tracking::for_call(invocation, environment)
        .and_then(|tracking| tracking.start)
        .map(|cwd| PathUri::from_abs_path(&cwd))
        .unwrap_or_else(|| environment.cwd().clone())
}

#[cfg(test)]
#[path = "shell_cwd_tests.rs"]
mod tests;
