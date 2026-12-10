// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `jjcn debug cache-stats <ROLLOUT>`: how much of each model request of a recorded session
//! the provider answered from its prompt cache.
//!
//! A rollout keeps the usage of every completed response: as a `token_usage_record` line, and
//! in the `token_count` events sent to the client. The records are read where the rollout
//! has them; a rollout without any is read from its events, an event counting as a request
//! when the session's running total moved since the one before (the same event is sent again
//! when only the rate limits changed). A `compacted` line is shown between the requests it
//! falls between, since the request after a compaction can share no more than the
//! instructions and the tool definitions with the one before. A fold of the history
//! (`fold_history`) is shown the same way, by its id, and a second table after the totals
//! gives for each fold the tokens it folded, its summary's, the uncached input of the request
//! after it, which paid for the fold, and the requests that followed before the next fold or
//! compaction, each of which saved the folded tokens.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Context;
use serde_json::Value;

/// One line of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Request(Request),
    Compaction,
    Fold(Fold),
}

/// A fold of the history, as its header's record gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fold {
    /// `<namespace>/F<number>`.
    pub(crate) id: String,
    pub(crate) source_tokens: i64,
    pub(crate) summary_tokens: i64,
}

/// The usage of one completed response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    /// The model that answered, where the rollout names it.
    pub(crate) model: Option<String>,
    /// Input tokens, those read from the cache included.
    pub(crate) input_tokens: i64,
    /// Input tokens the provider read from its cache.
    pub(crate) cached_input_tokens: i64,
}

/// Reads a rollout line by line.
#[derive(Default)]
pub(crate) struct Collector {
    from_records: Vec<Entry>,
    from_events: Vec<Entry>,
    has_records: bool,
    /// The session's running total as the last `token_count` event gave it.
    last_event_total: Option<Value>,
}

impl Collector {
    pub(crate) fn push_line(&mut self, line: &str) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let payload = &value["payload"];
        match value["type"].as_str() {
            Some("token_usage_record") => {
                if let Some(request) = request(&payload["usage"], payload["model"].as_str()) {
                    self.has_records = true;
                    self.from_records.push(Entry::Request(request));
                }
            }
            Some("event_msg") if payload["type"].as_str() == Some("token_count") => {
                let info = &payload["info"];
                let total = &info["total_token_usage"];
                if total.is_null() || self.last_event_total.as_ref() == Some(total) {
                    return;
                }
                self.last_event_total = Some(total.clone());
                if let Some(request) = request(&info["last_token_usage"], /*model*/ None) {
                    self.from_events.push(Entry::Request(request));
                }
            }
            Some("response_item") => {
                if let Some(fold) = fold(&value["metadata"]["history_fold"]) {
                    self.from_records.push(Entry::Fold(fold.clone()));
                    self.from_events.push(Entry::Fold(fold));
                }
            }
            Some("compacted") => {
                self.from_records.push(Entry::Compaction);
                self.from_events.push(Entry::Compaction);
            }
            _ => {}
        }
    }

    pub(crate) fn finish(self) -> Vec<Entry> {
        if self.has_records {
            self.from_records
        } else {
            self.from_events
        }
    }
}

fn request(usage: &Value, model: Option<&str>) -> Option<Request> {
    Some(Request {
        model: model.map(str::to_string),
        input_tokens: usage["input_tokens"].as_i64()?,
        cached_input_tokens: usage["cached_input_tokens"].as_i64().unwrap_or(0),
    })
}

fn fold(record: &Value) -> Option<Fold> {
    Some(Fold {
        id: format!(
            "{}/F{}",
            record["namespace"].as_str()?,
            record["number"].as_u64()?
        ),
        source_tokens: record["source_tokens"].as_i64().unwrap_or(0),
        summary_tokens: record["summary_tokens"].as_i64().unwrap_or(0),
    })
}

/// The share of `input_tokens` read from the cache, as a percentage; `-` for a request
/// without input.
fn share(cached_input_tokens: i64, input_tokens: i64) -> String {
    if input_tokens <= 0 {
        return "-".to_string();
    }
    format!(
        "{:.1}%",
        100.0 * cached_input_tokens as f64 / input_tokens as f64
    )
}

/// The report: a tab-separated table with a header, one row for each request in order, a
/// row for each compaction and fold, and the totals; then, when the session folded, a table
/// of its folds.
pub(crate) fn render(entries: &[Entry]) -> String {
    let mut out = String::from("request\tmodel\tinput_tokens\tcached_input_tokens\tcached_share\n");
    let mut requests = 0usize;
    let mut input_tokens = 0i64;
    let mut cached_input_tokens = 0i64;
    for entry in entries {
        match entry {
            Entry::Request(request) => {
                requests += 1;
                input_tokens = input_tokens.saturating_add(request.input_tokens);
                cached_input_tokens =
                    cached_input_tokens.saturating_add(request.cached_input_tokens);
                let _ = writeln!(
                    out,
                    "{requests}\t{}\t{}\t{}\t{}",
                    request.model.as_deref().unwrap_or("-"),
                    request.input_tokens,
                    request.cached_input_tokens,
                    share(request.cached_input_tokens, request.input_tokens),
                );
            }
            Entry::Compaction => out.push_str("compaction\t-\t-\t-\t-\n"),
            Entry::Fold(fold) => {
                let _ = writeln!(out, "fold\t{}\t-\t-\t-", fold.id);
            }
        }
    }
    let _ = writeln!(
        out,
        "total\t-\t{input_tokens}\t{cached_input_tokens}\t{}",
        share(cached_input_tokens, input_tokens),
    );
    let folds = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| match entry {
            Entry::Fold(fold) => Some((index, fold)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if !folds.is_empty() {
        out.push_str("\nfold\tfolded_tokens\tsummary_tokens\tnext_uncached_input\trequests_after\n");
        for (index, fold) in folds {
            let after = &entries[index + 1..];
            let until = after
                .iter()
                .position(|entry| !matches!(entry, Entry::Request(_)))
                .unwrap_or(after.len());
            let requests = after[..until]
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Request(request) => Some(request),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let next = requests.first().map_or_else(
                || "-".to_string(),
                |request| {
                    (request.input_tokens - request.cached_input_tokens).to_string()
                },
            );
            let _ = writeln!(
                out,
                "{}\t{}\t{}\t{next}\t{}",
                fold.id,
                fold.source_tokens,
                fold.summary_tokens,
                requests.len(),
            );
        }
    }
    out
}

/// Prints the report for the rollout file at `rollout`, compressed or not.
pub(crate) async fn run(rollout: &Path) -> anyhow::Result<()> {
    let mut reader = codex_rollout::open_rollout_line_reader(rollout)
        .await
        .with_context(|| format!("cannot open the rollout {}", rollout.display()))?;
    let mut collector = Collector::default();
    while let Some(line) = reader
        .next_line()
        .await
        .with_context(|| format!("cannot read the rollout {}", rollout.display()))?
    {
        collector.push_line(&line);
    }
    print!("{}", render(&collector.finish()));
    Ok(())
}

#[cfg(test)]
#[path = "cache_stats_tests.rs"]
mod tests;
