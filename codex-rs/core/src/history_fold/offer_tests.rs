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

/// Instructions and a user message, then `old` exchanges with outputs of `bytes` bytes each
/// (a user message after the first `split` of them when given), then three exchanges of
/// 5,000 tokens each that make the recent zone.
fn history(old: usize, bytes: usize, split: Option<usize>) -> Vec<ResponseItemEnvelope> {
    let mut sequence = 0;
    let mut next = || {
        sequence += 1;
        sequence
    };
    let mut items = vec![
        numbered(message("developer", "instructions"), next()),
        numbered(message("user", "work"), next()),
    ];
    for index in 0..old {
        if split == Some(index) {
            items.push(numbered(message("user", "and then"), next()));
        }
        let id = format!("o{index}");
        items.push(numbered(call(&id), next()));
        items.push(numbered(output(&id, bytes), next()));
    }
    for id in ["r1", "r2", "r3"] {
        items.push(numbered(call(id), next()));
        items.push(numbered(output(id, 20_000), next()));
    }
    items
}

fn offered(mass: i64, sequence: u64) -> ResponseItemEnvelope {
    let offer = Offer {
        mass,
        ranges: Vec::new(),
    };
    let mut envelope = offer_item(&offer, message("developer", "fold"));
    if let Some(metadata) = &mut envelope.metadata {
        metadata.history_sequence = Some(sequence);
    }
    envelope
}

#[test]
fn no_offer_while_the_older_work_is_small() {
    assert_eq!(
        offer(&history(2, 40_000, None), None, FoldLimits::default()),
        None
    );
}

#[test]
fn an_offer_lists_the_older_work_after_the_user_message() {
    let found = offer(&history(4, 60_000, None), None, FoldLimits::default()).expect("an offer");
    assert_eq!(found.ranges.len(), 1);
    let (first, last, tokens) = found.ranges[0];
    assert_eq!((first, last), (3, 10));
    assert_eq!(tokens, found.mass);
    assert!(found.mass >= MIN_MASS, "{}", found.mass);
}

#[test]
fn a_user_message_splits_the_stretches() {
    let found = offer(&history(4, 60_000, Some(2)), None, FoldLimits::default()).expect("an offer");
    let ranges = found
        .ranges
        .iter()
        .map(|(first, last, _)| (*first, *last))
        .collect::<Vec<_>>();
    assert_eq!(ranges, vec![(3, 6), (8, 11)]);
}

#[test]
fn a_large_compaction_limit_raises_the_threshold() {
    assert_eq!(
        offer(
            &history(4, 60_000, None),
            Some(1_000_000),
            FoldLimits::default()
        ),
        None
    );
}

#[test]
fn no_second_offer_until_the_work_grew() {
    let mut items = history(4, 60_000, None);
    let mass = offer(&items, None, FoldLimits::default())
        .expect("an offer")
        .mass;
    items.push(offered(mass, 100));
    assert_eq!(offer(&items, None, FoldLimits::default()), None);

    let mut grown = history(6, 60_000, None);
    grown.insert(grown.len() - 6, offered(mass, 100));
    assert!(offer(&grown, None, FoldLimits::default()).is_some());
}

#[test]
fn a_fold_pays_only_when_little_follows_it() {
    assert!(break_even(60_000, 20_000) < MAX_BREAK_EVEN);
    assert!(break_even(40_000, 400_000) > MAX_BREAK_EVEN);
    assert_eq!(break_even(100, 0), f64::INFINITY);
}

#[test]
fn the_note_names_each_range_with_the_session() {
    let text = offer_text(
        OWN,
        &Offer {
            mass: 41_000,
            ranges: vec![(3, 10, 30_000), (12, 15, 11_000)],
        },
    );
    assert!(text.contains("41000"), "{text}");
    assert!(text.contains("- `000000aa/3-10`: 30000 tokens"), "{text}");
    assert!(text.contains("- `000000aa/12-15`: 11000 tokens"), "{text}");
}
