// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! File changes as ACP `diff` content. An added or deleted file carries its whole text; an
//! update carries a unified diff, shown as one `diff` per hunk with the hunk's lines alone.

use agent_client_protocol_schema::v1 as acp;
use codex_app_server_protocol::FileUpdateChange;
use codex_app_server_protocol::PatchChangeKind;

/// Old and new text of one hunk of a unified diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hunk {
    pub old_text: String,
    pub new_text: String,
}

/// Splits a unified diff into its hunks. Lines before the first `@@` (file headers) and the
/// trailer the app server appends to a move are skipped.
pub(crate) fn hunks(unified_diff: &str) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in unified_diff.lines() {
        if line.starts_with("@@") {
            hunks.push(Hunk {
                old_text: String::new(),
                new_text: String::new(),
            });
            continue;
        }
        if line.starts_with("Moved to: ") {
            break;
        }
        let Some(hunk) = hunks.last_mut() else {
            continue;
        };
        if let Some(removed) = line.strip_prefix('-') {
            hunk.old_text.push_str(removed);
            hunk.old_text.push('\n');
        } else if let Some(added) = line.strip_prefix('+') {
            hunk.new_text.push_str(added);
            hunk.new_text.push('\n');
        } else if let Some(context) = line.strip_prefix(' ') {
            hunk.old_text.push_str(context);
            hunk.old_text.push('\n');
            hunk.new_text.push_str(context);
            hunk.new_text.push('\n');
        }
        // "\ No newline at end of file" and blank separator lines belong to neither side.
    }
    hunks
}

/// The content blocks that show one changed file.
pub(crate) fn change_content(change: &FileUpdateChange) -> Vec<acp::ToolCallContent> {
    match &change.kind {
        PatchChangeKind::Add => vec![acp::ToolCallContent::Diff(acp::Diff::new(
            change.path.clone(),
            change.diff.clone(),
        ))],
        PatchChangeKind::Delete => vec![acp::ToolCallContent::Diff(
            acp::Diff::new(change.path.clone(), String::new()).old_text(change.diff.clone()),
        )],
        PatchChangeKind::Update { move_path, .. } => {
            let path = move_path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_else(|| change.path.clone());
            let hunks = hunks(&change.diff);
            if hunks.is_empty() {
                // Not a unified diff after all: show what there is as text.
                return vec![acp::ToolCallContent::Content(acp::Content::new(
                    change.diff.clone(),
                ))];
            }
            hunks
                .into_iter()
                .map(|hunk| {
                    acp::ToolCallContent::Diff(
                        acp::Diff::new(path.clone(), hunk.new_text).old_text(hunk.old_text),
                    )
                })
                .collect()
        }
    }
}

/// Content and locations for all files of a change.
pub(crate) fn changes_content(
    changes: &[FileUpdateChange],
) -> (Vec<acp::ToolCallContent>, Vec<acp::ToolCallLocation>) {
    let content = changes.iter().flat_map(change_content).collect();
    let locations = changes
        .iter()
        .map(|change| acp::ToolCallLocation::new(change.path.clone()))
        .collect();
    (content, locations)
}

#[cfg(test)]
#[path = "diff_tests.rs"]
mod tests;
