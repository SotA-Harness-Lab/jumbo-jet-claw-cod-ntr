// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! When to ask the model to fold. After a response whose tool calls go on, the harness looks at
//! the older part of the history that folding could take: stretches of tool work that hold no
//! user message and no fold yet, outside the recent zone. When they hold enough, and a fold
//! would pay for itself within a few requests, it appends a note listing them, as a developer
//! message at the end of the history, so the request before stays a prefix of the next.
//!
//! A fold changes every request from its first item on: the next request reads the summary and
//! everything after it uncached, and the summary costs output. It saves the folded tokens on
//! every later request, at the cache-read price. [`break_even`] counts the requests until the
//! saving covers the cost, with Anthropic's price ratios (cache write 1.25, cache read 0.1,
//! output 5 times uncached input), and no note is given past [`MAX_BREAK_EVEN`].

use codex_history::CodexHarnessMetadata;
use codex_history::ResponseItemEnvelope;
use codex_protocol::models::ResponseItem;

use super::FoldLimits;
use super::fold_of;
use super::plan::is_instructions;
use super::plan::recent_zone_start;
use super::plan::snap;
use super::range_text;
use crate::context::ContextualUserFragment;
use crate::context::DeveloperInstructions;
use crate::context_manager::estimate_item_token_count;
use crate::session::session::Session;
use crate::session::step_context::StepContext;

/// The least the foldable stretches hold before a note is given, and the share of the
/// auto-compaction limit, as a divisor, that raises it for large windows.
const MIN_MASS: i64 = 32_000;
const COMPACT_LIMIT_DIVISOR: i64 = 4;

/// After a note the model did not act on, the next waits until the stretches grew by this.
const REOFFER_GROWTH: i64 = 16_000;

/// The most requests a fold may take to pay for itself.
pub(crate) const MAX_BREAK_EVEN: f64 = 10.0;

/// Prices relative to uncached input.
const CACHE_WRITE: f64 = 1.25;
const CACHE_READ: f64 = 0.1;
const OUTPUT: f64 = 5.0;

/// The summary's expected size, as a divisor of what it folds.
const EXPECTED_SUMMARY_DIVISOR: i64 = 20;

/// A note to give: the stretches that can be folded, by sequence, with their tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) mass: i64,
    pub(crate) ranges: Vec<(u64, u64, i64)>,
}

fn sequence(envelope: &ResponseItemEnvelope) -> Option<u64> {
    envelope.metadata.as_ref()?.history_sequence
}

/// The mass a note was given for, when `envelope` is one.
pub(crate) fn offered_mass(envelope: &ResponseItemEnvelope) -> Option<u64> {
    envelope.metadata.as_ref()?.fold_offer
}

/// Requests until a fold of `mass` tokens pays for itself, with `after` tokens left after it.
pub(crate) fn break_even(mass: i64, after: i64) -> f64 {
    let summary = (mass / EXPECTED_SUMMARY_DIVISOR).max(200);
    let saved = (mass - summary) as f64 * CACHE_READ;
    if saved <= 0.0 {
        return f64::INFINITY;
    }
    ((CACHE_WRITE - CACHE_READ) * (summary + after) as f64 + OUTPUT * summary as f64) / saved
}

/// The stretches outside the recent zone that hold neither a user message nor a fold, each
/// cut so that no call in it has its output in the recent zone, and kept when it holds at
/// least `limits.min_tokens`.
fn stretches(
    history: &[ResponseItemEnvelope],
    recent: usize,
    limits: FoldLimits,
) -> Vec<(usize, usize, i64)> {
    let mut runs = Vec::new();
    let mut start = None;
    for index in 0..=recent.min(history.len()) {
        let breaks = index == recent
            || index >= history.len()
            || fold_of(&history[index]).is_some()
            || is_instructions(&history[index]);
        match (breaks, start) {
            (true, Some(first)) => {
                runs.push((first, index - 1));
                start = None;
            }
            (false, None) => start = Some(index),
            _ => {}
        }
    }
    runs.into_iter()
        .filter_map(|(first, mut last)| {
            while snap(history, first, last).1 >= recent {
                if last == first {
                    return None;
                }
                last -= 1;
            }
            let tokens = history[first..=last]
                .iter()
                .map(|envelope| estimate_item_token_count(&envelope.item))
                .fold(0i64, i64::saturating_add);
            (tokens >= limits.min_tokens).then_some((first, last, tokens))
        })
        .collect()
}

/// The note to give now, if any.
pub(crate) fn offer(
    history: &[ResponseItemEnvelope],
    compact_limit: Option<i64>,
    limits: FoldLimits,
) -> Option<Offer> {
    let recent = recent_zone_start(history, limits.recent_tokens);
    let found = stretches(history, recent, limits);
    let mass = found.iter().map(|(_, _, tokens)| tokens).sum::<i64>();
    let threshold = MIN_MASS.max(compact_limit.unwrap_or(0) / COMPACT_LIMIT_DIVISOR);
    if mass < threshold {
        return None;
    }
    let last_fold = history
        .iter()
        .rposition(|envelope| fold_of(envelope).is_some());
    let last_offer = history
        .iter()
        .enumerate()
        .rev()
        .take_while(|(index, _)| last_fold.is_none_or(|fold| *index > fold))
        .find_map(|(_, envelope)| offered_mass(envelope));
    if last_offer.is_some_and(|offered| {
        mass < i64::try_from(offered)
            .unwrap_or(i64::MAX)
            .saturating_add(REOFFER_GROWTH)
    }) {
        return None;
    }
    let first = found.first().map_or(recent, |(first, _, _)| *first);
    let after = history[first..]
        .iter()
        .map(|envelope| estimate_item_token_count(&envelope.item))
        .fold(0i64, i64::saturating_add)
        - mass;
    if break_even(mass, after) > MAX_BREAK_EVEN {
        return None;
    }
    let ranges = found
        .into_iter()
        .filter_map(|(first, last, tokens)| {
            let first = history[first..=last].iter().find_map(sequence)?;
            let last = history[..=last].iter().rev().find_map(sequence)?;
            Some((first, last, tokens))
        })
        .collect();
    Some(Offer { mass, ranges })
}

/// The note as the developer message the history records.
pub(crate) fn offer_item(offer: &Offer, item: ResponseItem) -> ResponseItemEnvelope {
    ResponseItemEnvelope {
        item,
        metadata: Some(CodexHarnessMetadata {
            fold_offer: Some(u64::try_from(offer.mass).unwrap_or(0)),
            ..Default::default()
        }),
    }
}

/// The text of the note.
pub(crate) fn offer_text(own: &str, offer: &Offer) -> String {
    let ranges = offer
        .ranges
        .iter()
        .map(|(first, last, tokens)| {
            let range = format!("{own}/{}", range_text(*first, *last));
            format!(
                codex_prompt_texts::text!("core/history_fold/offer_range.md"),
                range = range,
                tokens = tokens
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        codex_prompt_texts::text!("core/history_fold/offer.md"),
        mass = offer.mass,
        ranges = ranges
    )
}

/// Appends the note when one is due: after a response whose tool calls go on, with
/// `[harness] context_folding` on.
pub(crate) async fn maybe_offer(sess: &Session, step_context: &StepContext) {
    let turn = step_context.turn.as_ref();
    if !crate::tools::spec_plan::context_folding_enabled(turn) {
        return;
    }
    let model_info = &step_context.settings.model_info;
    let history = sess.clone_history().await;
    let Some(offer) = offer(
        history.annotated_items(),
        model_info.auto_compact_token_limit(),
        FoldLimits::default(),
    ) else {
        return;
    };
    let own = super::namespace(sess.thread_id());
    let item = ContextualUserFragment::into(DeveloperInstructions::new(offer_text(&own, &offer)));
    sess.record_annotated_conversation_items(turn, model_info, vec![offer_item(&offer, item)])
        .await;
}

#[cfg(test)]
#[path = "offer_tests.rs"]
mod tests;
