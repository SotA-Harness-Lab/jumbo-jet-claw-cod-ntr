// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_history::CodexHarnessMetadata;
use codex_history::HistoryFoldRecord;
use codex_history::ResponseItemEnvelope;
use codex_history::RolloutItem;
use codex_protocol::ThreadId;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseItem;
use codex_protocol::protocol::SessionMeta;
use codex_protocol::protocol::SessionMetaLine;
use pretty_assertions::assert_eq;

use super::*;

fn thread(id: &str) -> ThreadId {
    ThreadId::from_string(id).expect("thread id")
}

const OWN: &str = "019b0f5e-8c3a-7d2e-9f10-0000000000aa";
const PARENT: &str = "019b0f5e-8c3a-7d2e-9f10-0000000000bb";

fn with_sequence(item: ResponseItem, sequence: u64) -> ResponseItemEnvelope {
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
        content: vec![if role == "assistant" {
            ContentItem::OutputText {
                text: text.to_string(),
                annotations: None,
                logprobs: None,
            }
        } else {
            ContentItem::InputText {
                text: text.to_string(),
            }
        }],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    }
}

fn call(call_id: &str, name: &str, arguments: &str) -> ResponseItem {
    ResponseItem::FunctionCall {
        encrypted_content: None,
        status: None,
        id: None,
        name: name.to_string(),
        namespace: None,
        arguments: arguments.to_string(),
        encrypted_function_args: None,
        call_id: call_id.to_string(),
        internal_chat_message_metadata_passthrough: None,
    }
}

fn output(call_id: &str, text: &str) -> ResponseItem {
    ResponseItem::FunctionCallOutput {
        id: None,
        call_id: Some(call_id.to_string()),
        name: None,
        namespace: None,
        output: FunctionCallOutputPayload::from_text(text.to_string()),
        internal_chat_message_metadata_passthrough: None,
    }
}

fn line(item: ResponseItem, sequence: u64) -> RolloutItem {
    RolloutItem::ResponseItem(with_sequence(item, sequence))
}

fn meta(id: ThreadId, forked_from: Option<ThreadId>) -> RolloutItem {
    RolloutItem::SessionMeta(Box::new(SessionMetaLine {
        meta: SessionMeta {
            id,
            forked_from_id: forked_from,
            ..Default::default()
        },
        git: None,
    }))
}

/// A short session: a user message, a command and its output, an answer.
fn session() -> Vec<RolloutItem> {
    vec![
        meta(thread(OWN), None),
        line(message("user", "find the failing test"), 1),
        line(call("c1", "Bash", r#"{"command":"cargo test"}"#), 2),
        line(
            output(
                "c1",
                "running 3 tests\ntest parse ... FAILED: expected Needle\nok",
            ),
            3,
        ),
        line(message("assistant", "parse fails on the needle case"), 4),
    ]
}

#[test]
fn namespace_is_the_end_of_the_thread_id() {
    assert_eq!(namespace(thread(OWN)), "000000aa");
}

#[test]
fn ids_parse_with_and_without_namespace() {
    let own = "000000aa";
    let parse = |text| HistoryRef::parse(text, own);
    let range = |namespace: &str, first, last| HistoryRef {
        namespace: namespace.to_string(),
        first,
        last,
    };
    assert_eq!(parse("000000bb/12"), Ok(range("000000bb", 12, 12)));
    assert_eq!(parse("000000BB/#3-7"), Ok(range("000000bb", 3, 7)));
    assert_eq!(parse("#9"), Ok(range(own, 9, 9)));
    assert_eq!(parse("4-5"), Ok(range(own, 4, 5)));
    assert_eq!(parse("7-3"), Err("7-3".to_string()));
    assert_eq!(parse("abc/x"), Err("abc/x".to_string()));
}

#[test]
fn a_range_reads_exactly_its_items_whole() {
    let archive = Archive::new(thread(OWN), &session());
    let reference = HistoryRef::parse("000000aa/2-3", "000000aa").expect("id");
    let items = archive.resolve(&reference).expect("items");
    assert_eq!(
        items
            .iter()
            .map(|(sequence, item)| archive.render(*sequence, item))
            .collect::<Vec<_>>(),
        vec![
            "=== 000000aa/2 call Bash ===\n{\"command\":\"cargo test\"}\n".to_string(),
            "=== 000000aa/3 output of Bash ===\nrunning 3 tests\ntest parse ... FAILED: \
             expected Needle\nok\n"
                .to_string(),
        ]
    );
}

#[test]
fn a_compaction_copy_does_not_replace_the_original() {
    let mut history = session();
    // A compaction or a fork writes an item again with its sequence; the first stays.
    history.push(line(message("user", "copy of the first message"), 1));
    let archive = Archive::new(thread(OWN), &history);
    let reference = HistoryRef::parse("1", "000000aa").expect("id");
    let items = archive.resolve(&reference).expect("items");
    assert_eq!(items, vec![(1, &message("user", "find the failing test"))]);
}

#[test]
fn unknown_namespaces_and_empty_ranges_are_refused() {
    let archive = Archive::new(thread(OWN), &session());
    let unknown = HistoryRef::parse("12345678/1", "000000aa").expect("id");
    assert_eq!(
        archive.resolve(&unknown),
        Err(ResolveError::UnknownNamespace("12345678".to_string()))
    );
    let empty = HistoryRef::parse("40-50", "000000aa").expect("id");
    assert_eq!(
        archive.resolve(&empty),
        Err(ResolveError::NoItems("000000aa/40-50".to_string()))
    );
}

#[test]
fn a_fork_resolves_the_ids_of_the_thread_it_was_forked_from() {
    let mut history = vec![meta(thread(OWN), Some(thread(PARENT)))];
    history.push(meta(thread(PARENT), None));
    history.extend(session().into_iter().skip(1));
    let archive = Archive::new(thread(OWN), &history);
    let reference = HistoryRef::parse("000000bb/4", "000000aa").expect("id");
    assert_eq!(
        archive.resolve(&reference).expect("items"),
        vec![(4, &message("assistant", "parse fails on the needle case"))]
    );
}

#[test]
fn search_finds_terms_in_tool_output_and_messages() {
    let archive = Archive::new(thread(OWN), &session());
    let lines = |query| {
        archive
            .search(query, 10)
            .into_iter()
            .map(|hit| hit.line)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lines("NEEDLE"),
        vec![
            "000000aa/4 assistant: parse fails on the needle case".to_string(),
            "000000aa/3 output of Bash: test parse ... FAILED: expected Needle".to_string(),
        ]
    );
    // An item with more of the words comes first, newer or not.
    assert_eq!(
        lines("failed needle")[0],
        "000000aa/3 output of Bash: test parse ... FAILED: expected Needle"
    );
    assert_eq!(lines("absent"), Vec::<String>::new());
}

#[test]
fn overview_lists_each_turn_with_its_range() {
    let history = vec![
        with_sequence(message("developer", "instructions"), 1),
        with_sequence(message("user", "first question\nmore"), 2),
        with_sequence(message("assistant", "answer"), 3),
        with_sequence(message("user", "second"), 4),
    ];
    let lines = overview("000000aa", &history);
    assert_eq!(lines.len(), 3);
    assert!(
        lines[0].starts_with("000000aa/1: 1 items, about "),
        "{lines:?}"
    );
    assert!(
        lines[0].ends_with("; (instructions and context)"),
        "{lines:?}"
    );
    assert!(lines[1].starts_with("000000aa/2-3: 2 items"), "{lines:?}");
    assert!(lines[1].ends_with("; user: first question"), "{lines:?}");
    assert!(lines[2].ends_with("; user: second"), "{lines:?}");
}

fn fold(number: u64, first: u64, last: u64, summary: &str) -> RolloutItem {
    RolloutItem::ResponseItem(fold_header(
        HistoryFoldRecord {
            namespace: "000000aa".to_string(),
            number,
            first_sequence: first,
            last_sequence: last,
            replaces: Vec::new(),
            skills: Vec::new(),
            topic: "the test run".to_string(),
            source_tokens: 40,
            summary_tokens: 8,
            call_id: None,
        },
        summary,
    ))
}

#[test]
fn a_fold_is_read_back_by_its_id_and_its_summary_is_searched() {
    let mut rollout = session();
    rollout.push(fold(1, 2, 3, "cargo test: parse fails, Haystack case"));
    let archive = Archive::new(thread(OWN), &rollout);

    let reference = archive
        .fold_ref("000000aa/F1")
        .expect("a fold id")
        .expect("a known fold");
    let originals = archive.resolve(&reference).expect("originals");
    assert_eq!(
        originals
            .iter()
            .map(|(sequence, item)| (*sequence, (*item).clone()))
            .collect::<Vec<_>>(),
        vec![
            (2, call("c1", "Bash", r#"{"command":"cargo test"}"#)),
            (
                3,
                output(
                    "c1",
                    "running 3 tests\ntest parse ... FAILED: expected Needle\nok"
                )
            ),
        ],
        "the header does not take the place of the first original"
    );
    assert_eq!(
        archive.fold_ref("F1").map(|found| found.is_ok()),
        Some(true)
    );
    assert_eq!(
        archive
            .fold_ref(r#"FOLD "000000aa/F1""#)
            .map(|found| found.is_ok()),
        Some(true),
        "the whole reference names the fold as its id does"
    );
    assert!(matches!(
        archive.fold_ref("000000aa/F9"),
        Some(Err(ResolveError::NoItems(_)))
    ));
    assert_eq!(archive.fold_ref("000000aa/3"), None);
    assert_eq!(archive.next_fold_number(), 2);

    let hits = archive.search("haystack", 10);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(
        hits[0].line.starts_with(r#"FOLD "000000aa/F1": "#),
        "{hits:?}"
    );
}

#[test]
fn the_overview_lists_the_folds_of_the_window() {
    let header = match fold(1, 2, 3, "parse fails") {
        RolloutItem::ResponseItem(envelope) => envelope,
        _ => unreachable!(),
    };
    let history = vec![
        with_sequence(message("user", "find the failing test"), 1),
        header,
        with_sequence(message("assistant", "parse fails on the needle case"), 4),
    ];
    let lines = overview("000000aa", &history);
    assert!(
        lines[0].starts_with(r#"FOLD "000000aa/F1": 000000aa/2-3, the test run"#),
        "{lines:?}"
    );
}

#[test]
fn a_header_names_the_fold_and_the_skills_folded_with_it() {
    let text = |skills: Vec<String>| {
        let header = fold_header(
            HistoryFoldRecord {
                namespace: "000000aa".to_string(),
                number: 3,
                first_sequence: 4,
                last_sequence: 9,
                replaces: Vec::new(),
                skills,
                topic: "the release".to_string(),
                source_tokens: 40,
                summary_tokens: 8,
                call_id: None,
            },
            "tagged v1",
        );
        match header.item {
            ResponseItem::Message { content, .. } => match content.as_slice() {
                [ContentItem::OutputText { text, .. }] => text.clone(),
                other => panic!("unexpected content: {other:?}"),
            },
            other => panic!("not a message: {other:?}"),
        }
    };

    assert_eq!(
        text(Vec::new()),
        "[FOLD \"000000aa/F3\" stands for 000000aa/4-9: the release. \
         Originals: read_history 000000aa/F3]\ntagged v1"
    );
    assert_eq!(
        text(vec!["release".to_string(), "docs:lint".to_string()]),
        "[FOLD \"000000aa/F3\" stands for 000000aa/4-9: the release. \
         Originals: read_history 000000aa/F3]\n\
         Skills invoked in the folded part, their texts folded with it: \
         SKILL \"release\", SKILL \"docs:lint\"\ntagged v1"
    );
}
