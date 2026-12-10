// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_history::CodexHarnessMetadata;
use codex_history::HistoryFoldRecord;
use codex_history::ResponseItemEnvelope;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseItem;
use pretty_assertions::assert_eq;

use super::*;
use crate::compact_remote_v2::retained_client_items;
use crate::context_manager::ContextManager;
use crate::history_fold::fold_header;
use crate::session::FileAudioDurations;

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

fn user(text: &str) -> ResponseItem {
    ResponseItem::Message {
        encrypted_content: None,
        status: None,
        id: None,
        role: "user".to_string(),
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

fn output(call_id: &str) -> ResponseItem {
    ResponseItem::FunctionCallOutput {
        id: None,
        call_id: Some(call_id.to_string()),
        name: None,
        namespace: None,
        output: FunctionCallOutputPayload::from_text("x".repeat(400)),
        internal_chat_message_metadata_passthrough: None,
    }
}

/// The header of fold `number`, which covers the two items from `first` on, with a summary
/// of `summary_bytes` bytes.
fn header(number: u64, first: u64, summary_bytes: usize) -> ResponseItemEnvelope {
    fold_header(
        HistoryFoldRecord {
            namespace: OWN.to_string(),
            number,
            first_sequence: first,
            last_sequence: first + 1,
            replaces: Vec::new(),
            skills: Vec::new(),
            topic: format!("topic {number}"),
            source_tokens: 10_000,
            summary_tokens: u64::try_from(summary_bytes / 4).unwrap(),
            call_id: None,
        },
        &"s".repeat(summary_bytes),
    )
}

/// A user message, three folds and work that no fold covers.
fn history(summary_bytes: usize) -> Vec<ResponseItemEnvelope> {
    vec![
        numbered(user("count"), 1),
        header(1, 2, summary_bytes),
        header(2, 4, summary_bytes),
        numbered(user("go on"), 6),
        header(3, 7, summary_bytes),
        numbered(call("a"), 9),
        numbered(output("a"), 10),
    ]
}

fn folds(items: &[ResponseItemEnvelope]) -> Vec<&ResponseItemEnvelope> {
    items
        .iter()
        .filter(|envelope| fold_of(envelope).is_some())
        .collect()
}

#[test]
fn folds_within_the_budget_are_all_kept() {
    assert_eq!(
        kept_folds(&history(400)),
        vec![
            format!(r#"FOLD "{OWN}/F1""#),
            format!(r#"FOLD "{OWN}/F2""#),
            format!(r#"FOLD "{OWN}/F3""#)
        ]
    );
}

#[test]
fn the_newest_folds_are_kept_when_the_budget_runs_out() {
    // 9,000 tokens each: two fit in the 20,000.
    assert_eq!(
        kept_folds(&history(36_000)),
        vec![format!(r#"FOLD "{OWN}/F2""#), format!(r#"FOLD "{OWN}/F3""#)]
    );
}

#[test]
fn a_fold_that_does_not_fit_ends_the_kept_ones() {
    // The newest fold is over the budget alone: the older ones, small as they are, go too.
    let mut items = history(400);
    items[4] = header(3, 7, 100_000);
    assert_eq!(kept_folds(&items), Vec::<String>::new());
    assert_eq!(kept_folds_note(&items), None);
}

#[test]
fn the_note_names_the_kept_folds() {
    let note = kept_folds_note(&history(36_000)).unwrap();
    assert!(
        note.starts_with(&format!(
            r#"The fold summaries FOLD "{OWN}/F2", FOLD "{OWN}/F3" stay"#
        )),
        "{note}"
    );
    assert_eq!(kept_folds_note(&[numbered(user("count"), 1)]), None);
}

#[test]
fn a_summary_made_here_keeps_the_fold_headers_as_they_are() {
    let mut context = ContextManager::default();
    context.replace_annotated(history(400));
    let items = context.annotated_items().to_vec();

    let compacted = crate::compact::build_compacted_history(&context, "the summary");

    assert_eq!(folds(&compacted), folds(&items));
    // The headers and the user messages keep their order, the summary comes last, and the
    // work outside the folds is gone.
    assert_eq!(compacted.len(), 6);
    assert_eq!(compacted[1..3], items[1..3]);
    assert_eq!(compacted[4], items[4]);
}

#[test]
fn a_new_window_keeps_the_newest_fold_headers_whole() {
    let items = history(36_000);

    let kept = retained_client_items(
        &items,
        &FileAudioDurations::default(),
        ResponseItemEnvelope::is_always_retained,
        /*window_features*/ None,
    );

    // The oldest fold is over the budget: it is left out, not cut short.
    assert_eq!(
        kept.into_values().collect::<Vec<_>>(),
        vec![items[2].clone(), items[4].clone()]
    );
}

#[test]
fn a_fresh_child_does_not_get_its_parents_folds() {
    let kept = retained_client_items(
        &history(400),
        &FileAudioDurations::default(),
        |item| item.child_retention() == Some(true),
        /*window_features*/ None,
    );

    assert_eq!(kept.into_values().collect::<Vec<_>>(), Vec::new());
}
