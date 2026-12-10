// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Which folds a compaction keeps. A compaction replaces the window with a summary of it; a
//! fold's header is already a summary the model wrote, with the id that leads back to the
//! originals and the names of the skills folded with them, and summarizing it again would
//! lose them. So the new window starts with the
//! headers as they are, the newest first within [`RETAINED_FOLD_TOKENS`]: a header is kept
//! whole or not at all, and from the first that does not fit, the older ones go into the
//! compaction's summary with the rest of the window.
//!
//! Every way to compact chooses what a new window keeps through the same selection
//! (`compact_remote_v2::select_retained_items`), which asks [`RetainedFolds`] about each
//! header; a summary written here is told which folds stay ([`kept_folds_note`]), so that it
//! does not repeat them.

use codex_history::ResponseItemEnvelope;

use super::fold_of;
use crate::context_manager::estimate_item_token_count;

/// Tokens of fold headers a new context window starts with at most.
pub(crate) const RETAINED_FOLD_TOKENS: i64 = 20_000;

/// The budget of the folds a compaction keeps, spent on a history's headers newest first.
pub(crate) struct RetainedFolds {
    remaining: i64,
}

impl RetainedFolds {
    pub(crate) fn new() -> Self {
        Self {
            remaining: RETAINED_FOLD_TOKENS,
        }
    }

    /// Whether the compaction keeps the fold header `header`, which is older than every
    /// header asked about before.
    pub(crate) fn keeps(&mut self, header: &ResponseItemEnvelope) -> bool {
        let tokens = estimate_item_token_count(&header.item);
        if tokens > self.remaining {
            self.remaining = 0;
            return false;
        }
        self.remaining -= tokens;
        true
    }
}

/// The folds a compaction of `history` keeps, oldest first, each as its reference
/// (`FOLD "<id>"`).
pub(crate) fn kept_folds(history: &[ResponseItemEnvelope]) -> Vec<String> {
    let mut budget = RetainedFolds::new();
    let mut ids = history
        .iter()
        .rev()
        .filter(|envelope| fold_of(envelope).is_some())
        .take_while(|envelope| budget.keeps(envelope))
        .filter_map(fold_of)
        .map(|fold| crate::references::fold(&fold.namespace, fold.number))
        .collect::<Vec<_>>();
    ids.reverse();
    ids
}

/// What a request for a compaction's summary is told about the folds that stay, when
/// `history` holds any.
pub(crate) fn kept_folds_note(history: &[ResponseItemEnvelope]) -> Option<String> {
    let folds = kept_folds(history);
    (!folds.is_empty()).then(|| {
        format!(
            codex_prompt_texts::text!("core/history_fold/kept_folds_note.md"),
            folds = folds.join(", ")
        )
    })
}

#[cfg(test)]
#[path = "retain_tests.rs"]
mod tests;
