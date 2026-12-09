// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::Collector;
use super::Entry;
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
