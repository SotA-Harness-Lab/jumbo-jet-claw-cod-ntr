// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_history::CodexHarnessMetadata;
use codex_history::ResponseItemEnvelope;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseItem;
use pretty_assertions::assert_eq;

use super::*;

const OWN: &str = "000000aa";

fn numbered(item: ResponseItem, sequence: u64) -> ResponseItemEnvelope {
    ResponseItemEnvelope {
        item,
        metadata: Some(CodexHarnessMetadata {
            history_sequence: Some(sequence),
            ..Default::default()
        }),
    }
}

fn message(role: &str, text: &str) -> ResponseItem {
    ResponseItem::Message {
        encrypted_content: None,
        status: None,
        id: None,
        role: role.to_string(),
        content: vec![ContentItem::InputText {
            text: text.to_string(),
        }],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    }
}

fn call(call_id: &str) -> ResponseItem {
    ResponseItem::FunctionCall {
        encrypted_content: None,
        status: None,
        id: None,
        name: "Bash".to_string(),
        namespace: None,
        arguments: "{}".to_string(),
        encrypted_function_args: None,
        call_id: call_id.to_string(),
        internal_chat_message_metadata_passthrough: None,
    }
}

fn output(call_id: &str, bytes: usize) -> ResponseItem {
    ResponseItem::FunctionCallOutput {
        id: None,
        call_id: Some(call_id.to_string()),
        name: None,
        namespace: None,
        output: FunctionCallOutputPayload::from_text("x".repeat(bytes)),
        internal_chat_message_metadata_passthrough: None,
    }
}

/// Instructions and a user message, two large exchanges and a small one that can be
/// folded, then three exchanges of 5,000 tokens each that make the recent zone.
fn history() -> Vec<ResponseItemEnvelope> {
    let mut items = vec![
        numbered(message("developer", "instructions"), 1),
        numbered(message("user", "count"), 2),
        numbered(call("a"), 3),
        numbered(output("a", 40_000), 4),
        numbered(call("b"), 5),
        numbered(output("b", 40_000), 6),
        numbered(call("s"), 7),
        numbered(output("s", 100), 8),
    ];
    for (index, id) in ["r1", "r2", "r3"].into_iter().enumerate() {
        let sequence = 9 + 2 * index as u64;
        items.push(numbered(call(id), sequence));
        items.push(numbered(output(id, 20_000), sequence + 1));
    }
    items
}

fn request(from: &str, to: &str, summary: &str) -> FoldRequest {
    FoldRequest {
        from: from.to_string(),
        to: to.to_string(),
        topic: "counting".to_string(),
        summary: summary.to_string(),
    }
}

fn plan_one(request: FoldRequest) -> Result<PlannedFold, Refusal> {
    plan(OWN, &history(), &[request], FoldLimits::default())
        .pop()
        .expect("one result")
}

#[test]
fn a_range_widens_to_whole_exchanges() {
    let planned = plan_one(request("4", "000000aa/4", "counted")).expect("folds");
    assert_eq!(
        (planned.first_sequence, planned.last_sequence),
        (3, 4),
        "the call goes with its output"
    );
    assert!(planned.source_tokens >= 10_000, "{planned:?}");
}

#[test]
fn each_refusal_says_why() {
    let cases = [
        (request("2", "4", "s"), "instructions"),
        (request("11", "12", "s"), "recent"),
        (request("7", "8", "s"), "small"),
        (request("3", "4", &"word ".repeat(12_000)), "summary"),
        (request("ffffffff/3", "ffffffff/4", "s"), "unknown"),
        (request("5", "3", "s"), "reversed"),
    ];
    for (request, kind) in cases {
        let refusal = plan_one(request).expect_err(kind);
        let matches = match (&refusal, kind) {
            (Refusal::Instructions { .. }, "instructions")
            | (Refusal::RecentZone { .. }, "recent")
            | (Refusal::TooSmall { .. }, "small")
            | (Refusal::SummaryTooLong { .. }, "summary")
            | (Refusal::UnknownId(_), "unknown")
            | (Refusal::Reversed { .. }, "reversed") => true,
            _ => false,
        };
        assert!(matches, "{kind}: {refusal:?}");
    }
}

#[test]
fn the_recent_zone_holds_three_calls_and_enough_tokens() {
    let items = history();
    let start = recent_zone_start(&items, FoldLimits::default().recent_tokens);
    assert_eq!(
        items[start].metadata.as_ref().unwrap().history_sequence,
        Some(9)
    );
}

#[test]
fn several_ranges_fold_in_one_call_and_may_not_overlap() {
    let results = plan(
        OWN,
        &history(),
        &[
            request("3", "4", "first"),
            request("5", "6", "second"),
            request("4", "5", "overlaps"),
        ],
        FoldLimits::default(),
    );
    assert_eq!(
        results
            .iter()
            .map(|result| result.as_ref().map(|fold| fold.first_sequence).ok())
            .collect::<Vec<_>>(),
        vec![Some(3), Some(5), None]
    );
    assert!(matches!(results[2], Err(Refusal::Overlap { .. })));
}

#[test]
fn a_range_may_name_an_earlier_fold() {
    let mut items = history();
    let header = crate::history_fold::fold_header(
        codex_history::HistoryFoldRecord {
            namespace: OWN.to_string(),
            number: 1,
            first_sequence: 3,
            last_sequence: 4,
            replaces: Vec::new(),
            skills: Vec::new(),
            topic: "a".to_string(),
            source_tokens: 10_000,
            summary_tokens: 2,
            call_id: None,
        },
        "counted to a",
    );
    items.splice(2..4, [header]);
    let planned = plan(
        OWN,
        &items,
        &[request("F1", "6", "both")],
        FoldLimits::default(),
    )
    .pop()
    .unwrap()
    .expect("folds");
    assert_eq!(
        (
            planned.first_sequence,
            planned.last_sequence,
            planned.replaces
        ),
        (3, 6, vec![(OWN.to_string(), 1)])
    );
}

#[test]
fn a_fold_records_the_skills_whose_texts_it_takes_in() {
    let mut items = history();
    // The first exchange is a skill's, and an earlier fold over the second holds another.
    items[3].metadata.as_mut().unwrap().invoked_skill = Some("release".to_string());
    let header = crate::history_fold::fold_header(
        codex_history::HistoryFoldRecord {
            namespace: OWN.to_string(),
            number: 1,
            first_sequence: 5,
            last_sequence: 6,
            replaces: Vec::new(),
            skills: vec!["docs:lint".to_string(), "release".to_string()],
            topic: "b".to_string(),
            source_tokens: 10_000,
            summary_tokens: 2,
            call_id: None,
        },
        "linted",
    );
    items.splice(4..6, [header]);

    let planned = plan(
        OWN,
        &items,
        &[request("3", r#"FOLD "000000aa/F1""#, "both")],
        FoldLimits::default(),
    )
    .pop()
    .unwrap()
    .expect("folds");

    assert_eq!(
        (
            planned.first_sequence,
            planned.last_sequence,
            planned.skills
        ),
        (3, 6, vec!["release".to_string(), "docs:lint".to_string()]),
        "each skill once, in the order of the history"
    );
    assert_eq!(
        plan_one(request("3", "6", "both")).expect("folds").skills,
        Vec::<String>::new()
    );
}
