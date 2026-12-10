// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Checking the ranges a `fold_history` call asks for against the live history, before
//! anything is folded: each range is widened to whole exchanges, and refused with the reason
//! when it cannot be folded.

use codex_history::ResponseItemEnvelope;
use codex_protocol::models::ResponseItem;
use codex_utils_output_truncation::approx_token_count;

use super::HistoryRef;
use super::fold_of;
use super::parse_fold_id;
use crate::context_manager::estimate_item_token_count;

/// Tool calls the recent zone keeps at least, with their outputs.
const RECENT_TOOL_CALLS: usize = 3;

/// Tokens the recent zone keeps at least.
const RECENT_TOKENS: i64 = 12_000;

/// Tokens a fold covers at least.
const MIN_FOLD_TOKENS: i64 = 8_000;

/// The share of a range's tokens a summary may take at most, as a divisor.
const SUMMARY_DIVISOR: i64 = 2;

/// One range a call asks to fold.
#[derive(Debug, Clone)]
pub(crate) struct FoldRequest {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) topic: String,
    pub(crate) summary: String,
}

/// How much of the newest history stays unfolded, and how small a fold may be.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FoldLimits {
    pub(crate) recent_tokens: i64,
    pub(crate) min_tokens: i64,
}

impl Default for FoldLimits {
    fn default() -> Self {
        Self {
            recent_tokens: RECENT_TOKENS,
            min_tokens: MIN_FOLD_TOKENS,
        }
    }
}

/// A range that can be folded, widened to whole exchanges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedFold {
    pub(crate) first_sequence: u64,
    pub(crate) last_sequence: u64,
    /// Folds this one covers, by `(namespace, number)`.
    pub(crate) replaces: Vec<(String, u64)>,
    /// The skills whose texts the range holds, itself or in the folds it covers.
    pub(crate) skills: Vec<String>,
    pub(crate) source_tokens: i64,
    pub(crate) topic: String,
    pub(crate) summary: String,
}

/// Why a range was not folded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The id is not one this session's history has in its context window.
    UnknownId(String),
    /// `from` comes after `to`.
    Reversed { from: String, to: String },
    /// The range holds a user message or instructions, which are never folded.
    Instructions { range: String },
    /// The range reaches into the newest part of the history.
    RecentZone { range: String, first_recent: String },
    /// The range is smaller than a fold is worth.
    TooSmall {
        range: String,
        tokens: i64,
        min: i64,
    },
    /// The summary is longer than half the range.
    SummaryTooLong {
        range: String,
        summary: i64,
        max: i64,
    },
    /// The range overlaps another one of the same call.
    Overlap { range: String },
}

fn sequence(envelope: &ResponseItemEnvelope) -> Option<u64> {
    envelope.metadata.as_ref()?.history_sequence
}

fn call_id(item: &ResponseItem) -> Option<&str> {
    match item {
        ResponseItem::FunctionCall { call_id, .. }
        | ResponseItem::CustomToolCall { call_id, .. } => Some(call_id),
        ResponseItem::LocalShellCall { call_id, .. }
        | ResponseItem::ToolSearchCall { call_id, .. } => call_id.as_deref(),
        _ => None,
    }
}

fn output_call_id(item: &ResponseItem) -> Option<&str> {
    match item {
        ResponseItem::FunctionCallOutput { call_id, .. }
        | ResponseItem::ToolSearchOutput { call_id, .. } => call_id.as_deref(),
        ResponseItem::CustomToolCallOutput { call_id, .. } => Some(call_id),
        _ => None,
    }
}

/// A user message, instructions or a message from another agent: never folded. A note asking
/// for a fold (`super::offer`) is the harness's own and may be.
pub(crate) fn is_instructions(envelope: &ResponseItemEnvelope) -> bool {
    if super::offer::offered_mass(envelope).is_some() {
        return false;
    }
    match &envelope.item {
        ResponseItem::Message { role, .. } => role != "assistant",
        ResponseItem::AgentMessage { .. } | ResponseItem::AdditionalTools { .. } => true,
        _ => false,
    }
}

/// The index where the recent zone starts: the newest items that hold at least
/// `recent_tokens` tokens and [`RECENT_TOOL_CALLS`] tool calls.
pub(crate) fn recent_zone_start(history: &[ResponseItemEnvelope], recent_tokens: i64) -> usize {
    let mut tokens = 0i64;
    let mut calls = 0usize;
    for (index, envelope) in history.iter().enumerate().rev() {
        tokens = tokens.saturating_add(estimate_item_token_count(&envelope.item));
        calls += usize::from(call_id(&envelope.item).is_some());
        if tokens >= recent_tokens && calls >= RECENT_TOOL_CALLS {
            return index;
        }
    }
    0
}

/// Widens `start..=end` until no call is apart from its output and no reasoning from the
/// item it precedes.
pub(crate) fn snap(
    history: &[ResponseItemEnvelope],
    mut start: usize,
    mut end: usize,
) -> (usize, usize) {
    let is_reasoning = |index: usize| matches!(history[index].item, ResponseItem::Reasoning { .. });
    loop {
        while start > 0 && is_reasoning(start - 1) {
            start -= 1;
        }
        while end + 1 < history.len() && is_reasoning(end) {
            end += 1;
        }
        let (old_start, old_end) = (start, end);
        // The bounds found so far are widened in place; the loop repeats until they hold.
        for envelope in &history[old_start..=old_end] {
            let item = &envelope.item;
            if let Some(id) = call_id(item)
                && let Some(output) = history
                    .iter()
                    .rposition(|other| output_call_id(&other.item) == Some(id))
            {
                end = end.max(output);
            }
            if let Some(id) = output_call_id(item)
                && let Some(call) = history
                    .iter()
                    .position(|other| call_id(&other.item) == Some(id))
            {
                start = start.min(call);
            }
        }
        if (start, end) == (old_start, old_end) {
            return (start, end);
        }
    }
}

/// The index in `history` an end of a range names: an item by its sequence, or a fold's
/// header by the fold's id (`<namespace>/F<number>`).
fn locate(history: &[ResponseItemEnvelope], text: &str, own: &str) -> Result<usize, Refusal> {
    let unknown = || Refusal::UnknownId(text.trim().to_string());
    let trimmed = text.trim();
    if let Some((namespace, number)) = parse_fold_id(trimmed, own) {
        return history
            .iter()
            .position(|envelope| {
                fold_of(envelope)
                    .is_some_and(|fold| fold.namespace == namespace && fold.number == number)
            })
            .ok_or_else(unknown);
    }
    let reference = HistoryRef::parse(trimmed, own).map_err(|_| unknown())?;
    if reference.namespace != own || reference.first != reference.last {
        return Err(unknown());
    }
    history
        .iter()
        .position(|envelope| sequence(envelope) == Some(reference.first))
        .ok_or_else(unknown)
}

/// The skills whose texts `covered` holds, in the items themselves or in the folds among
/// them, each once, oldest first.
fn covered_skills(covered: &[ResponseItemEnvelope]) -> Vec<String> {
    let mut skills: Vec<String> = Vec::new();
    for envelope in covered {
        let named: Vec<&str> = match fold_of(envelope) {
            Some(fold) => fold.skills.iter().map(String::as_str).collect(),
            None => crate::skill_retention::invoked_skill(envelope)
                .into_iter()
                .collect(),
        };
        for skill in named {
            if !skills.iter().any(|known| known == skill) {
                skills.push(skill.to_string());
            }
        }
    }
    skills
}

/// Checks each range of a call in order. A range is refused when it overlaps one before it
/// in the same call, so that every fold of a call covers items of its own.
pub(crate) fn plan(
    own: &str,
    history: &[ResponseItemEnvelope],
    requests: &[FoldRequest],
    limits: FoldLimits,
) -> Vec<Result<PlannedFold, Refusal>> {
    let recent = recent_zone_start(history, limits.recent_tokens);
    let mut taken: Vec<(usize, usize)> = Vec::new();
    requests
        .iter()
        .map(|request| {
            let from = locate(history, &request.from, own)?;
            let to = locate(history, &request.to, own)?;
            if from > to {
                return Err(Refusal::Reversed {
                    from: request.from.trim().to_string(),
                    to: request.to.trim().to_string(),
                });
            }
            let (start, end) = snap(history, from, to);
            let covered = &history[start..=end];
            let first_sequence = covered.iter().filter_map(sequence).min().unwrap_or(0);
            let last_sequence = covered
                .iter()
                .filter_map(|envelope| {
                    fold_of(envelope)
                        .map(|fold| fold.last_sequence)
                        .or_else(|| sequence(envelope))
                })
                .max()
                .unwrap_or(0);
            let range = format!("{own}/{}", super::range_text(first_sequence, last_sequence));
            if covered.iter().any(is_instructions) {
                return Err(Refusal::Instructions { range });
            }
            if end >= recent {
                let first_recent = history[recent..]
                    .iter()
                    .find_map(sequence)
                    .map_or_else(String::new, |sequence| format!("{own}/{sequence}"));
                return Err(Refusal::RecentZone {
                    range,
                    first_recent,
                });
            }
            if taken
                .iter()
                .any(|(other_start, other_end)| start <= *other_end && *other_start <= end)
            {
                return Err(Refusal::Overlap { range });
            }
            let tokens = covered
                .iter()
                .map(|envelope| estimate_item_token_count(&envelope.item))
                .fold(0i64, i64::saturating_add);
            if tokens < limits.min_tokens {
                return Err(Refusal::TooSmall {
                    range,
                    tokens,
                    min: limits.min_tokens,
                });
            }
            let summary = i64::try_from(approx_token_count(&request.summary)).unwrap_or(i64::MAX);
            let max = tokens / SUMMARY_DIVISOR;
            if summary > max {
                return Err(Refusal::SummaryTooLong {
                    range,
                    summary,
                    max,
                });
            }
            taken.push((start, end));
            Ok(PlannedFold {
                first_sequence,
                last_sequence,
                replaces: covered
                    .iter()
                    .filter_map(fold_of)
                    .map(|fold| (fold.namespace.clone(), fold.number))
                    .collect(),
                skills: covered_skills(covered),
                source_tokens: tokens,
                topic: request.topic.trim().to_string(),
                summary: request.summary.trim().to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
