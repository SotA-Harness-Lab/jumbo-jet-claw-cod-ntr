// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Tells the model when the branch or the commit it works on changed under it: the user
//! switched branches in another window, pulled, or a script committed. Nothing is said of the
//! state a session starts with, nor of a change that a Git command of the model's explains.
//! The note is appended to the history, so the requests before it stay a prefix of the next.

use super::PreviousSectionState;
use super::SectionTransition;
use super::WorldStateSection;
use super::WorldStateSnapshot;
use super::WorldStateUpdate;
use crate::context::ContextualUserFragment;
use codex_git_utils::HeadRef;
use codex_protocol::models::ContentItem;
use codex_protocol::models::ContentItemKind;
use codex_protocol::models::ResponseItem;
use codex_protocol::models::input_text;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

/// Branch names longer than this are cut in the note.
const MAX_BRANCH_CHARS: usize = 120;
const SHORT_COMMIT_CHARS: usize = 10;

/// The Git subcommands that can move HEAD or rename its branch. `gh` is taken for Git, for
/// `gh pr checkout` and `gh pr merge`.
const MOVING_SUBCOMMANDS: &[&str] = &[
    "am",
    "bisect",
    "branch",
    "checkout",
    "cherry-pick",
    "commit",
    "filter-branch",
    "filter-repo",
    "merge",
    "pull",
    "rebase",
    "reset",
    "revert",
    "stash",
    "switch",
    "symbolic-ref",
    "update-ref",
];

/// Tools whose arguments are text for a file, where a Git command is only written about.
const WRITING_TOOLS: &[&str] = &["Edit", "NotebookEdit", "Write", "apply_patch"];

/// Where a checkout's HEAD was when it was last looked at.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct GitHead {
    root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    commit: String,
}

impl From<HeadRef> for GitHead {
    fn from(head: HeadRef) -> Self {
        Self {
            root: head.root,
            branch: head.branch,
            commit: head.commit,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct GitHeadState {
    /// `None` outside a repository, before its first commit, or when Git did not answer.
    current: Option<GitHead>,
    /// What was last recorded, for a context window that starts without the record.
    recorded: Option<GitHead>,
    moved_by_model: bool,
}

impl GitHeadState {
    pub(crate) fn new<'a>(
        current: Option<HeadRef>,
        recorded: Option<&WorldStateSnapshot>,
        history: impl DoubleEndedIterator<Item = &'a ResponseItem>,
    ) -> Self {
        Self {
            current: current.map(GitHead::from),
            recorded: recorded
                .and_then(|snapshot| snapshot.section(Self::ID))
                .and_then(|section| GitHead::deserialize(section).ok()),
            moved_by_model: last_calls_move_head(history),
        }
    }
}

impl WorldStateSection for GitHeadState {
    const ID: &'static str = "git_head";
    type Snapshot = GitHead;

    fn render_diff(
        &self,
        previous: PreviousSectionState<'_, Self::Snapshot>,
    ) -> SectionTransition<Self::Snapshot> {
        let (previous, known) = match previous {
            PreviousSectionState::Known(previous) => (Some(previous), true),
            PreviousSectionState::Absent | PreviousSectionState::Unknown => {
                (self.recorded.as_ref(), false)
            }
        };
        let Some(current) = &self.current else {
            // Keep what was recorded, to compare with once Git answers again.
            return (previous.filter(|_| !known).cloned(), Vec::new());
        };
        if previous == Some(current) {
            return ((!known).then(|| current.clone()), Vec::new());
        }
        let note = previous
            .filter(|previous| previous.root == current.root && !self.moved_by_model)
            .map(|previous| GitHeadChange::new(previous, current));
        (
            Some(current.clone()),
            note.into_iter().map(WorldStateUpdate::fragment).collect(),
        )
    }
}

/// The note on a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitHeadChange {
    changes: String,
}

impl GitHeadChange {
    fn new(previous: &GitHead, current: &GitHead) -> Self {
        let mut changes = Vec::new();
        if previous.branch != current.branch {
            changes.push(format!(
                codex_prompt_texts::text!("core/context/world_state/git_head/branch.md"),
                branch_label(previous),
                branch_label(current)
            ));
        }
        if previous.commit != current.commit {
            changes.push(format!(
                codex_prompt_texts::text!("core/context/world_state/git_head/commit.md"),
                short_commit(previous),
                short_commit(current)
            ));
        }
        Self {
            changes: changes.join("\n"),
        }
    }
}

fn branch_label(head: &GitHead) -> String {
    match &head.branch {
        Some(branch) => format!(
            "`{}`",
            branch.chars().take(MAX_BRANCH_CHARS).collect::<String>()
        ),
        None => {
            codex_prompt_texts::text!("core/context/world_state/git_head/detached.md").to_string()
        }
    }
}

fn short_commit(head: &GitHead) -> String {
    head.commit.chars().take(SHORT_COMMIT_CHARS).collect()
}

impl ContextualUserFragment for GitHeadChange {
    fn content_kind(&self) -> ContentItemKind {
        ContentItemKind("git.head_change".to_string())
    }

    fn role(&self) -> &'static str {
        "developer"
    }

    fn markers(&self) -> (&'static str, &'static str) {
        Self::type_markers()
    }

    fn type_markers() -> (&'static str, &'static str) {
        ("<git_head_change>", "</git_head_change>")
    }

    fn body(&self) -> ContentItem {
        input_text(format!(
            "\n{}\n",
            format_args!(
                codex_prompt_texts::text!("core/context/world_state/git_head/body.md"),
                self.changes
            )
        ))
    }
}

/// Whether the tool calls of the model's last response can have moved HEAD, when their results
/// are what the history ends with. HEAD is read before every request, so earlier calls were
/// accounted for by the read after them.
fn last_calls_move_head<'a>(history: impl DoubleEndedIterator<Item = &'a ResponseItem>) -> bool {
    let mut in_calls = false;
    for item in history.rev() {
        let moves = match item {
            ResponseItem::FunctionCall {
                name, arguments, ..
            } => call_moves_head(name, arguments),
            ResponseItem::CustomToolCall { name, input, .. } => call_moves_head(name, input),
            ResponseItem::LocalShellCall { action, .. } => {
                serde_json::to_value(action).is_ok_and(|action| value_moves_head(&action))
            }
            ResponseItem::FunctionCallOutput { .. }
            | ResponseItem::CustomToolCallOutput { .. }
            | ResponseItem::ToolSearchOutput { .. } => {
                if in_calls {
                    return false;
                }
                continue;
            }
            ResponseItem::Message { role, .. } if role != "assistant" => {
                if in_calls {
                    return false;
                }
                continue;
            }
            _ if in_calls => continue,
            // The model has answered since its last call.
            _ => return false,
        };
        if moves {
            return true;
        }
        in_calls = true;
    }
    false
}

fn call_moves_head(tool: &str, arguments: &str) -> bool {
    if WRITING_TOOLS.contains(&tool) {
        return false;
    }
    // Read as JSON, so that a line break in a command is one, not the letter `n`.
    match serde_json::from_str::<Value>(arguments) {
        Ok(arguments) => value_moves_head(&arguments),
        Err(_) => text_moves_head(arguments),
    }
}

fn value_moves_head(value: &Value) -> bool {
    let mut texts = Vec::new();
    collect_texts(value, &mut texts);
    // A command may be a list of words, `["git", "commit"]`.
    text_moves_head(&texts.join(" "))
}

fn collect_texts<'a>(value: &'a Value, texts: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => texts.push(text),
        Value::Array(values) => values.iter().for_each(|value| collect_texts(value, texts)),
        Value::Object(values) => values
            .values()
            .for_each(|value| collect_texts(value, texts)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn text_moves_head(text: &str) -> bool {
    let words = || text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    words().any(|word| matches!(word, "git" | "gh"))
        && words().any(|word| MOVING_SUBCOMMANDS.contains(&word))
}

#[cfg(test)]
#[path = "git_head_tests.rs"]
mod tests;
