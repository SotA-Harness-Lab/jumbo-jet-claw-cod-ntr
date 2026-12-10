// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Context folding: the model's way to find and read back what its history held, by id.
//!
//! Every item of a thread's history has a `history_sequence`, which compaction keeps and the
//! rollout records. The model names an item as `<namespace>/<sequence>`, where the namespace
//! is a short form of the thread's id ([`namespace`]): it never changes for the thread, so an
//! id the model wrote into its own text stays valid after a rename, a resume or a compaction.
//! A fork has a namespace of its own and still resolves the ids of the threads it was forked
//! from, whose items it carries with their sequences. A subagent reads its parent's items by
//! the parent's ids, from the parent's stored history.
//!
//! A fold replaces a stretch of the history with a summary the model wrote: an assistant
//! message, the fold's header, whose metadata records what it covers
//! (`codex_history::HistoryFoldRecord`). The header is written to the rollout after the items
//! it covers, and replaying the rollout applies it where it is read, so a resume, a fork or
//! a rollback rebuilds the history the live session had at that point. A fold's id is
//! `<namespace>/F<number>`, and the model reads and writes it as `FOLD "<id>"`
//! (`crate::references`). A fold may take in the text of a skill the model invoked; its
//! header then names the skill, so that the model can invoke it again.
//!
//! A compaction keeps the newest fold headers as they are and summarizes the rest of the
//! window ([`retain`]).
//!
//! The originals are read from the thread's stored history, which keeps every item whole
//! (the live history keeps tool outputs cut to the model's budget), so a read gives back the
//! items as they were, even those a compaction has since summarized.

use std::collections::BTreeMap;
use std::collections::HashMap;

use codex_history::CodexHarnessMetadata;
use codex_history::HistoryFoldRecord;
use codex_history::ResponseItemEnvelope;
use codex_history::RolloutItem;
use codex_protocol::ThreadId;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ReasoningItemContent;
use codex_protocol::models::ReasoningItemReasoningSummary;
use codex_protocol::models::ResponseItem;

use crate::context_manager::estimate_item_token_count;
use crate::context_manager::is_user_turn_boundary;

/// Hex digits of a thread id kept as its namespace: the last ones, which are random in a
/// version 7 UUID, where the first ones are the time it was made and repeat between threads
/// started close together.
const NAMESPACE_LEN: usize = 8;

/// Characters of a search hit's line of context.
const SNIPPET_CHARS: usize = 160;

/// Characters of a user message shown for its turn in the overview.
const TURN_LABEL_CHARS: usize = 80;

/// The overview's label of the items before the first user message.
const OVERVIEW_CONTEXT: &str = codex_prompt_texts::text!("core/history_fold/overview_context.md");

/// The namespace of a thread's history ids: the last hex digits of its id.
pub(crate) fn namespace(thread_id: ThreadId) -> String {
    let hex = thread_id
        .to_string()
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|c| c.to_ascii_lowercase())
        .collect::<Vec<char>>();
    hex[hex.len().saturating_sub(NAMESPACE_LEN)..]
        .iter()
        .collect()
}

/// The header that stands for a fold in the history: an assistant message with the fold's
/// reference (`FOLD "<id>"`), range and topic, how to read the originals back, the skills
/// whose texts went into the fold, then the summary. It carries the
/// sequence of the first item it covers, so the history keeps its order.
pub(crate) fn fold_header(record: HistoryFoldRecord, summary: &str) -> ResponseItemEnvelope {
    let range = format!(
        "{}/{}",
        record.namespace,
        range_text(record.first_sequence, record.last_sequence)
    );
    let skills = if record.skills.is_empty() {
        String::new()
    } else {
        let named = format!(
            codex_prompt_texts::text!("core/history_fold/header_skills.md"),
            skills = crate::references::skills(&record.skills)
        );
        format!("\n{named}")
    };
    let text = format!(
        codex_prompt_texts::text!("core/history_fold/header.md"),
        fold = crate::references::fold(&record.namespace, record.number),
        range = range,
        id = crate::references::fold_id(&record.namespace, record.number),
        topic = record.topic,
        skills = skills,
        summary = summary
    );
    ResponseItemEnvelope {
        item: ResponseItem::Message {
            encrypted_content: None,
            status: None,
            id: None,
            role: "assistant".to_string(),
            content: vec![ContentItem::OutputText {
                text,
                annotations: None,
                logprobs: None,
            }],
            phase: None,
            internal_chat_message_metadata_passthrough: None,
        },
        metadata: Some(CodexHarnessMetadata {
            history_sequence: Some(record.first_sequence),
            history_fold: Some(Box::new(record)),
            ..Default::default()
        }),
    }
}

/// The fold record an item carries when it is a fold's header.
pub(crate) fn fold_of(envelope: &ResponseItemEnvelope) -> Option<&HistoryFoldRecord> {
    envelope.metadata.as_ref()?.history_fold.as_deref()
}

/// Reads a fold's id, `<namespace>/F<number>` (`F<number>` for this thread's own), also
/// when it comes as the whole reference, `FOLD "<id>"`.
pub(crate) fn parse_fold_id(text: &str, own: &str) -> Option<(String, u64)> {
    let trimmed = crate::references::fold_id_in(text);
    let (namespace, local) = trimmed
        .split_once('/')
        .map_or((own.to_string(), trimmed), |(namespace, local)| {
            (namespace.trim().to_ascii_lowercase(), local.trim())
        });
    let number = local
        .strip_prefix('F')
        .or_else(|| local.strip_prefix('f'))?
        .parse::<u64>()
        .ok()?;
    (!namespace.is_empty()).then_some((namespace, number))
}

/// What an id names: the items `first..=last` of the thread whose namespace it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoryRef {
    pub(crate) namespace: String,
    pub(crate) first: u64,
    pub(crate) last: u64,
}

impl HistoryRef {
    /// Reads `<namespace>/<n>` or `<namespace>/<a>-<b>`. An id without a namespace is one of
    /// this thread's (`own`); a leading `#` is allowed. `Err` holds the id as it was given.
    pub(crate) fn parse(text: &str, own: &str) -> Result<Self, String> {
        let trimmed = text.trim();
        let (namespace, local) = match trimmed.split_once('/') {
            Some((namespace, local)) => (namespace.trim().to_ascii_lowercase(), local),
            None => (own.to_string(), trimmed),
        };
        let local = local.trim().trim_start_matches('#');
        let number = |part: &str| {
            part.trim()
                .trim_start_matches('#')
                .parse::<u64>()
                .map_err(|_| trimmed.to_string())
        };
        let (first, last) = match local.split_once('-') {
            Some((first, last)) => (number(first)?, number(last)?),
            None => {
                let n = number(local)?;
                (n, n)
            }
        };
        if namespace.is_empty() || first > last {
            return Err(trimmed.to_string());
        }
        Ok(Self {
            namespace,
            first,
            last,
        })
    }
}

/// Why a read of an id found nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResolveError {
    /// The namespace is neither this thread's nor one of the threads it was forked from.
    UnknownNamespace(String),
    /// The range holds no item of this history.
    NoItems(String),
}

/// One match of a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchHit {
    pub(crate) sequence: u64,
    pub(crate) line: String,
}

/// The originals of a thread's history, keyed by sequence, from its stored history.
pub(crate) struct Archive {
    own: String,
    known: Vec<String>,
    items: BTreeMap<u64, ResponseItem>,
    call_names: HashMap<String, String>,
    /// Each fold once, with its header's text, in the order they were made.
    folds: Vec<(HistoryFoldRecord, String)>,
}

impl Archive {
    /// Collects the items of `history`, the stored history of the thread `thread_id` in the
    /// order it was written. A sequence found twice (a compaction's or a fork's copy) keeps
    /// its first item, the original.
    pub(crate) fn new(thread_id: ThreadId, history: &[RolloutItem]) -> Self {
        let own = namespace(thread_id);
        let mut archive = Self {
            known: vec![own.clone()],
            own,
            items: BTreeMap::new(),
            call_names: HashMap::new(),
            folds: Vec::new(),
        };
        for item in history {
            match item {
                RolloutItem::SessionMeta(meta) => {
                    for id in [Some(meta.meta.id), meta.meta.forked_from_id]
                        .into_iter()
                        .flatten()
                    {
                        let other = namespace(id);
                        if !archive.known.contains(&other) {
                            archive.known.push(other);
                        }
                    }
                }
                RolloutItem::ResponseItem(envelope) => archive.collect(envelope),
                _ => {}
            }
        }
        archive
    }

    /// An archive of the live history alone, for a thread that stores none.
    pub(crate) fn from_live(thread_id: ThreadId, history: &[ResponseItemEnvelope]) -> Self {
        let mut archive = Self::new(thread_id, &[]);
        for envelope in history {
            archive.collect(envelope);
        }
        archive
    }

    /// Takes in an item of the history: a fold's header among the folds, any other item
    /// among the originals.
    fn collect(&mut self, envelope: &ResponseItemEnvelope) {
        if let Some(fold) = fold_of(envelope) {
            if !self
                .folds
                .iter()
                .any(|(known, _)| known.namespace == fold.namespace && known.number == fold.number)
            {
                let text = item_text(&envelope.item, &self.call_names)
                    .map(|(_, text)| text)
                    .unwrap_or_default();
                self.folds.push((fold.clone(), text));
            }
            return;
        }
        match &envelope.item {
            ResponseItem::FunctionCall { name, call_id, .. }
            | ResponseItem::CustomToolCall { name, call_id, .. } => {
                self.call_names
                    .entry(call_id.clone())
                    .or_insert_with(|| name.clone());
            }
            _ => {}
        }
        if let Some(sequence) = envelope
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.history_sequence)
        {
            self.items
                .entry(sequence)
                .or_insert_with(|| envelope.item.clone());
        }
    }

    /// The range of originals a fold's id names, when `text` is a fold's id.
    pub(crate) fn fold_ref(&self, text: &str) -> Option<Result<HistoryRef, ResolveError>> {
        let (namespace, number) = parse_fold_id(text, &self.own)?;
        Some(
            self.folds
                .iter()
                .find(|(fold, _)| fold.namespace == namespace && fold.number == number)
                .map(|(fold, _)| HistoryRef {
                    namespace: fold.namespace.clone(),
                    first: fold.first_sequence,
                    last: fold.last_sequence,
                })
                .ok_or_else(|| {
                    ResolveError::NoItems(crate::references::fold_id(&namespace, number))
                }),
        )
    }

    /// The number the thread's next fold takes.
    pub(crate) fn next_fold_number(&self) -> u64 {
        self.folds
            .iter()
            .filter(|(fold, _)| fold.namespace == self.own)
            .map(|(fold, _)| fold.number)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// This thread's namespace.
    pub(crate) fn own_namespace(&self) -> &str {
        &self.own
    }

    /// Whether ids of `namespace` resolve here: this thread's own, and those of the threads
    /// it was forked from, whose items it carries.
    pub(crate) fn knows(&self, namespace: &str) -> bool {
        self.known.iter().any(|known| known == namespace)
    }

    /// The items an id names, oldest first.
    pub(crate) fn resolve(
        &self,
        reference: &HistoryRef,
    ) -> Result<Vec<(u64, &ResponseItem)>, ResolveError> {
        if !self.known.contains(&reference.namespace) {
            return Err(ResolveError::UnknownNamespace(reference.namespace.clone()));
        }
        let found = self
            .items
            .range(reference.first..=reference.last)
            .filter(|(_, item)| item_text(item, &self.call_names).is_some())
            .map(|(sequence, item)| (*sequence, item))
            .collect::<Vec<_>>();
        if found.is_empty() {
            return Err(ResolveError::NoItems(format!(
                "{}/{}",
                reference.namespace,
                range_text(reference.first, reference.last)
            )));
        }
        Ok(found)
    }

    /// An item as the model reads it back: a line with its id and kind, then its text.
    pub(crate) fn render(&self, sequence: u64, item: &ResponseItem) -> String {
        let (label, text) = item_text(item, &self.call_names).unwrap_or_default();
        format!("=== {}/{sequence} {label} ===\n{text}\n", self.own)
    }

    /// The items whose text holds the most of the words of `query`, newest first among
    /// equals, at most `limit` of them. Case is ignored.
    pub(crate) fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let terms = query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<String>>();
        if terms.is_empty() {
            return Vec::new();
        }
        let score = |name: String, text: &str, sequence: u64| {
            let lower = text.to_lowercase();
            let matched = terms
                .iter()
                .filter(|term| lower.contains(term.as_str()))
                .count();
            (matched > 0).then(|| {
                let line = format!("{name}: {}", snippet(text, &lower, &terms));
                (matched, sequence, line)
            })
        };
        let mut scored = self
            .items
            .iter()
            .filter_map(|(sequence, item)| {
                let (label, text) = item_text(item, &self.call_names)?;
                score(format!("{}/{sequence} {label}", self.own), &text, *sequence)
            })
            .chain(self.folds.iter().filter_map(|(fold, text)| {
                score(
                    crate::references::fold(&fold.namespace, fold.number),
                    text,
                    fold.last_sequence,
                )
            }))
            .collect::<Vec<_>>();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, sequence, line)| SearchHit { sequence, line })
            .collect()
    }
}

/// The current context window turn by turn, oldest first: each turn's range of ids, size
/// and first words of its user message.
pub(crate) fn overview(own: &str, history: &[ResponseItemEnvelope]) -> Vec<String> {
    let folds = history.iter().filter_map(fold_of).map(|fold| {
        let range = format!(
            "{}/{}",
            fold.namespace,
            range_text(fold.first_sequence, fold.last_sequence)
        );
        format!(
            codex_prompt_texts::text!("core/history_fold/overview_fold.md"),
            fold = crate::references::fold(&fold.namespace, fold.number),
            range = range,
            topic = fold.topic,
            source = fold.source_tokens,
            summary = fold.summary_tokens
        )
    });
    folds.chain(turns(own, history)).collect()
}

/// The overview's line for each turn.
fn turns(own: &str, history: &[ResponseItemEnvelope]) -> Vec<String> {
    struct Turn {
        first: u64,
        last: u64,
        items: usize,
        tokens: i64,
        label: Option<String>,
    }
    let mut turns: Vec<Turn> = Vec::new();
    for envelope in history {
        let Some(sequence) = envelope
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.history_sequence)
        else {
            continue;
        };
        let starts_turn = is_user_turn_boundary(&envelope.item);
        if starts_turn || turns.is_empty() {
            turns.push(Turn {
                first: sequence,
                last: sequence,
                items: 0,
                tokens: 0,
                label: starts_turn.then(|| turn_label(&envelope.item)),
            });
        }
        if let Some(turn) = turns.last_mut() {
            turn.first = turn.first.min(sequence);
            turn.last = turn.last.max(sequence);
            turn.items += 1;
            turn.tokens = turn
                .tokens
                .saturating_add(estimate_item_token_count(&envelope.item));
        }
    }
    turns
        .into_iter()
        .map(|turn| {
            let label = turn
                .label
                .map(|label| format!("user: {label}"))
                .unwrap_or_else(|| OVERVIEW_CONTEXT.trim_end().to_string());
            let id = format!("{own}/{}", range_text(turn.first, turn.last));
            format!(
                codex_prompt_texts::text!("core/history_fold/overview_turn.md"),
                id = id,
                items = turn.items,
                tokens = turn.tokens,
                label = label,
            )
        })
        .collect()
}

/// `a` or `a-b`.
pub(crate) fn range_text(first: u64, last: u64) -> String {
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    }
}

fn turn_label(item: &ResponseItem) -> String {
    let text = match item {
        ResponseItem::Message { content, .. } => message_text(content),
        _ => String::new(),
    };
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    cut(line.trim(), TURN_LABEL_CHARS)
}

/// What an item is and its text, or `None` for an item with nothing to read back (tool
/// declarations, encrypted reasoning and compaction, settings).
fn item_text(
    item: &ResponseItem,
    call_names: &HashMap<String, String>,
) -> Option<(String, String)> {
    let output_name = |name: &Option<String>, call_id: Option<&String>| {
        name.clone()
            .or_else(|| call_id.and_then(|id| call_names.get(id).cloned()))
            .unwrap_or_else(|| "tool".to_string())
    };
    let (label, text) = match item {
        ResponseItem::Message { role, content, .. } => (role.clone(), message_text(content)),
        ResponseItem::AgentMessage {
            author, content, ..
        } => (
            format!("message from {author}"),
            serde_json::to_string(content).unwrap_or_default(),
        ),
        ResponseItem::Reasoning {
            summary, content, ..
        } => {
            let mut parts = summary
                .iter()
                .map(|part| match part {
                    ReasoningItemReasoningSummary::SummaryText { text } => text.as_str(),
                })
                .collect::<Vec<&str>>();
            parts.extend(content.iter().flatten().map(|part| match part {
                ReasoningItemContent::ReasoningText { text }
                | ReasoningItemContent::Text { text } => text.as_str(),
            }));
            ("reasoning".to_string(), parts.join("\n"))
        }
        ResponseItem::FunctionCall {
            name, arguments, ..
        } => (format!("call {name}"), arguments.clone()),
        ResponseItem::CustomToolCall { name, input, .. } => (format!("call {name}"), input.clone()),
        ResponseItem::LocalShellCall { action, .. } => (
            "call local_shell".to_string(),
            serde_json::to_string(action).unwrap_or_default(),
        ),
        ResponseItem::ToolSearchCall { arguments, .. } => {
            ("call tool_search".to_string(), arguments.to_string())
        }
        ResponseItem::WebSearchCall { action, .. } => (
            "web search".to_string(),
            serde_json::to_string(action).unwrap_or_default(),
        ),
        ResponseItem::FunctionCallOutput {
            name,
            call_id,
            output,
            ..
        } => (
            format!("output of {}", output_name(name, call_id.as_ref())),
            output_text(output),
        ),
        ResponseItem::CustomToolCallOutput {
            name,
            call_id,
            output,
            ..
        } => (
            format!("output of {}", output_name(name, Some(call_id))),
            output_text(output),
        ),
        ResponseItem::ImageGenerationCall { revised_prompt, .. } => (
            "image generation".to_string(),
            revised_prompt.clone().unwrap_or_default(),
        ),
        ResponseItem::AdditionalTools { .. }
        | ResponseItem::ToolSearchOutput { .. }
        | ResponseItem::Compaction { .. }
        | ResponseItem::ConfigurationUpdate { .. }
        | ResponseItem::CompactionTrigger {}
        | ResponseItem::ContextCompaction { .. }
        | ResponseItem::Other => return None,
    };
    (!text.trim().is_empty()).then_some((label, text))
}

fn message_text(content: &[ContentItem]) -> String {
    content
        .iter()
        .map(|part| match part {
            ContentItem::InputText { text } | ContentItem::OutputText { text, .. } => text.as_str(),
            ContentItem::InputImage { .. } => "[image]",
            ContentItem::InputAudio { .. } => "[audio]",
        })
        .collect::<Vec<&str>>()
        .join("\n")
}

fn output_text(output: &FunctionCallOutputPayload) -> String {
    if let Some(text) = output.text_content() {
        return text.to_string();
    }
    output
        .content_items()
        .unwrap_or_default()
        .iter()
        .map(|part| match part {
            FunctionCallOutputContentItem::InputText { text } => text.as_str(),
            _ => "[attachment]",
        })
        .collect::<Vec<&str>>()
        .join("\n")
}

/// The line of `text` where the first term found in it occurs, cut around it.
fn snippet(text: &str, lower: &str, terms: &[String]) -> String {
    let at = terms
        .iter()
        .filter_map(|term| lower.find(term.as_str()))
        .min()
        .unwrap_or(0);
    // `to_lowercase` can change lengths; fall back to the start when the offsets differ.
    let at = if lower.len() == text.len() && text.is_char_boundary(at) {
        at
    } else {
        0
    };
    let line_start = text[..at].rfind('\n').map_or(0, |index| index + 1);
    let line_end = text[at..].find('\n').map_or(text.len(), |index| at + index);
    let line = &text[line_start..line_end];
    let before = line[..at - line_start].char_indices().collect::<Vec<_>>();
    let start = before
        .len()
        .checked_sub(SNIPPET_CHARS / 3)
        .map_or(0, |index| before[index].0);
    let prefix = if start > 0 { "..." } else { "" };
    format!("{prefix}{}", cut(line[start..].trim(), SNIPPET_CHARS))
}

fn cut(text: &str, chars: usize) -> String {
    let mut out = text.chars().take(chars).collect::<String>();
    if text.chars().nth(chars).is_some() {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests;

mod offer;
mod plan;
mod retain;
pub(crate) use offer::maybe_offer;
pub(crate) use plan::FoldLimits;
pub(crate) use plan::FoldRequest;
pub(crate) use plan::Refusal;
pub(crate) use plan::plan;
pub(crate) use retain::RetainedFolds;
pub(crate) use retain::kept_folds_note;
