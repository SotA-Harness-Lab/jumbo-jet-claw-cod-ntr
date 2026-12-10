// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use codex_history::CodexHarnessMetadata;
use codex_history::HistoryFoldRecord;
use codex_history::ResponseItemEnvelope;
use codex_history::RolloutItem;
use codex_protocol::models::ContentItem;
use codex_protocol::models::ResponseItem;

use super::Collector;
use super::Entry;
use super::Fold;
use super::Request;
use super::render;

fn usage(input_tokens: i64, cached_input_tokens: i64) -> serde_json::Value {
    json!({
        "input_tokens": input_tokens,
        "cached_input_tokens": cached_input_tokens,
        "output_tokens": 10,
        "reasoning_output_tokens": 0,
        "total_tokens": input_tokens + 10,
    })
}

fn record(model: &str, input_tokens: i64, cached_input_tokens: i64) -> String {
    json!({
        "timestamp": "2026-12-09T00:00:00.000Z",
        "type": "token_usage_record",
        "payload": {
            "model": model,
            "response_id": "resp",
            "usage": usage(input_tokens, cached_input_tokens),
        },
    })
    .to_string()
}

fn token_count(total_input: i64, input_tokens: i64, cached_input_tokens: i64) -> String {
    json!({
        "timestamp": "2026-12-09T00:00:00.000Z",
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "total_token_usage": usage(total_input, cached_input_tokens),
                "last_token_usage": usage(input_tokens, cached_input_tokens),
                "model_context_window": 200000,
            },
            "rate_limits": null,
        },
    })
    .to_string()
}

fn compacted() -> String {
    json!({
        "timestamp": "2026-12-09T00:00:00.000Z",
        "type": "compacted",
        "payload": { "message": "summary" },
    })
    .to_string()
}

fn collect(lines: &[String]) -> Vec<Entry> {
    let mut collector = Collector::default();
    for line in lines {
        collector.push_line(line);
    }
    collector.finish()
}

fn request(model: Option<&str>, input_tokens: i64, cached_input_tokens: i64) -> Entry {
    Entry::Request(Request {
        model: model.map(str::to_string),
        input_tokens,
        cached_input_tokens,
    })
}

#[test]
fn usage_records_give_one_request_each() {
    let entries = collect(&[
        record("gpt-5.5", 1_000, 0),
        // The events of the same responses are not counted a second time.
        token_count(1_000, 1_000, 0),
        record("gpt-5.5", 2_000, 1_000),
        token_count(3_000, 2_000, 1_000),
        compacted(),
        record("gpt-5.5", 500, 400),
    ]);

    assert_eq!(
        entries,
        vec![
            request(Some("gpt-5.5"), 1_000, 0),
            request(Some("gpt-5.5"), 2_000, 1_000),
            Entry::Compaction,
            request(Some("gpt-5.5"), 500, 400),
        ]
    );
}

#[test]
fn a_rollout_without_records_is_read_from_its_events() {
    let entries = collect(&[
        token_count(1_000, 1_000, 0),
        // Sent again when only the rate limits changed: the total has not moved.
        token_count(1_000, 1_000, 0),
        token_count(3_000, 2_000, 1_500),
        "not json".to_string(),
        json!({ "type": "event_msg", "payload": { "type": "token_count", "info": null } })
            .to_string(),
    ]);

    assert_eq!(
        entries,
        vec![request(None, 1_000, 0), request(None, 2_000, 1_500)]
    );
}

#[test]
fn the_report_lists_each_request_and_the_totals() {
    let report = render(&[
        request(Some("gpt-5.5"), 1_000, 0),
        request(None, 3_000, 1_500),
        Entry::Compaction,
        request(Some("gpt-5.5"), 0, 0),
    ]);

    assert_eq!(
        report,
        "request\tmodel\tinput_tokens\tcached_input_tokens\tcached_share\n\
         1\tgpt-5.5\t1000\t0\t0.0%\n\
         2\t-\t3000\t1500\t50.0%\n\
         compaction\t-\t-\t-\t-\n\
         3\tgpt-5.5\t0\t0\t-\n\
         total\t-\t4000\t1500\t37.5%\n"
    );
}

/// A fold's header as the rollout writes it.
fn fold_line(number: u64) -> String {
    let item = RolloutItem::ResponseItem(ResponseItemEnvelope {
        item: ResponseItem::Message {
            encrypted_content: None,
            status: None,
            id: None,
            role: "assistant".to_string(),
            content: vec![ContentItem::OutputText {
                text: "summary".to_string(),
                annotations: None,
                logprobs: None,
            }],
            phase: None,
            internal_chat_message_metadata_passthrough: None,
        },
        metadata: Some(CodexHarnessMetadata {
            history_fold: Some(Box::new(HistoryFoldRecord {
                namespace: "0193ab7c".to_string(),
                number,
                first_sequence: 3,
                last_sequence: 40,
                replaces: Vec::new(),
                skills: Vec::new(),
                topic: "the test run".to_string(),
                source_tokens: 41_230,
                summary_tokens: 1_480,
                call_id: None,
            })),
            ..Default::default()
        }),
    });
    let mut line = serde_json::to_value(&item).expect("serialize");
    line["timestamp"] = json!("2026-12-09T00:00:00.000Z");
    line.to_string()
}

fn fold(number: u64) -> Entry {
    Entry::Fold(Fold {
        id: format!("0193ab7c/F{number}"),
        source_tokens: 41_230,
        summary_tokens: 1_480,
    })
}

#[test]
fn a_fold_is_read_from_its_header() {
    let entries = collect(&[
        record("gpt-5.5", 50_000, 49_000),
        fold_line(1),
        record("gpt-5.5", 12_000, 3_000),
    ]);
    assert_eq!(
        entries,
        vec![
            request(Some("gpt-5.5"), 50_000, 49_000),
            fold(1),
            request(Some("gpt-5.5"), 12_000, 3_000),
        ]
    );
}

#[test]
fn the_report_gives_each_fold_its_cost_and_the_requests_after_it() {
    let report = render(&[
        request(None, 50_000, 49_000),
        fold(1),
        request(None, 12_000, 3_000),
        request(None, 12_500, 12_000),
        Entry::Compaction,
        request(None, 9_000, 0),
    ]);
    assert_eq!(
        report,
        "request\tmodel\tinput_tokens\tcached_input_tokens\tcached_share\n\
         1\t-\t50000\t49000\t98.0%\n\
         fold\t0193ab7c/F1\t-\t-\t-\n\
         2\t-\t12000\t3000\t25.0%\n\
         3\t-\t12500\t12000\t96.0%\n\
         compaction\t-\t-\t-\t-\n\
         4\t-\t9000\t0\t0.0%\n\
         total\t-\t83500\t64000\t76.6%\n\
         \n\
         fold\tfolded_tokens\tsummary_tokens\tnext_uncached_input\trequests_after\n\
         0193ab7c/F1\t41230\t1480\t9000\t2\n"
    );
}
