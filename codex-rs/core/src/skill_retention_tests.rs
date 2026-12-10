// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_history::CodexHarnessMetadata;
use codex_history::ResponseItemEnvelope;
use codex_protocol::models::ContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseItem;
use pretty_assertions::assert_eq;

use super::*;
use crate::compact_remote_v2::retained_client_items;
use crate::context_manager::ContextManager;
use crate::session::FileAudioDurations;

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

fn call(call_id: &str, tool: &str, arguments: &str) -> ResponseItem {
    ResponseItem::FunctionCall {
        encrypted_content: None,
        status: None,
        id: None,
        name: tool.to_string(),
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

/// The call of the skill `name` and its result, a text of 8,000 tokens, as the `Skill` tool
/// records them.
fn skill(call_id: &str, name: &str, sequence: u64) -> [ResponseItemEnvelope; 2] {
    let text = format!(
        "Launching skill: {name}\n\nTEXT OF {name} {}",
        "x".repeat(32_000)
    );
    let mut result = numbered(output(call_id, &text), sequence + 1);
    let metadata = result.metadata.as_mut().unwrap();
    metadata.invoked_skill = Some(name.to_string());
    metadata.history_truncation_token_limit = Some(9_000);
    [
        numbered(
            call(call_id, "Skill", &format!(r#"{{"skill":"{name}"}}"#)),
            sequence,
        ),
        result,
    ]
}

/// A user message, `release` invoked, a command, `docs:lint` invoked, `release` invoked
/// again, and a command.
fn history() -> Vec<ResponseItemEnvelope> {
    let mut items = vec![numbered(user("release it"), 1)];
    items.extend(skill("s1", "release", 2));
    items.push(numbered(call("b1", "Bash", "{}"), 4));
    items.push(numbered(output("b1", "ok"), 5));
    items.extend(skill("s2", "docs:lint", 6));
    items.extend(skill("s3", "release", 8));
    items.push(numbered(call("b2", "Bash", "{}"), 10));
    items.push(numbered(output("b2", "ok"), 11));
    items
}

fn text_of(envelope: &ResponseItemEnvelope) -> String {
    match &envelope.item {
        ResponseItem::FunctionCallOutput { output, .. } => output.to_string(),
        other => panic!("not a tool result: {other:?}"),
    }
}

/// What a new window holds of `history()`: the calls at 5 and 7, each followed by a
/// reference.
fn assert_references(kept: &[ResponseItemEnvelope], items: &[ResponseItemEnvelope]) {
    assert_eq!(kept.len(), 4, "{kept:?}");
    assert_eq!((&kept[0], &kept[2]), (&items[5], &items[7]));
    for (reference, name) in [(&kept[1], "docs:lint"), (&kept[3], "release")] {
        let text = text_of(reference);
        assert!(
            text.starts_with(&format!(
                r#"SKILL "{name}" was invoked here, and its text was taken out"#
            )),
            "{text}"
        );
        assert!(!text.contains("TEXT OF"), "{text}");
        let metadata = reference.metadata.as_ref().unwrap();
        assert_eq!(metadata.invoked_skill.as_deref(), Some(name));
        assert_eq!(metadata.history_truncation_token_limit, None);
    }
    assert_eq!(
        kept[1].metadata.as_ref().unwrap().history_sequence,
        Some(7),
        "a reference keeps the id of the result it stands for"
    );
}

#[test]
fn each_skill_stays_as_its_newest_call_with_a_reference() {
    let items = history();
    let mut kept = kept_exchanges(&items);
    kept.sort_by_key(|(position, _)| *position);

    assert_eq!(
        kept.iter()
            .map(|(position, _)| *position)
            .collect::<Vec<_>>(),
        vec![5, 6, 7, 8]
    );
    let kept = kept.into_iter().map(|(_, item)| item).collect::<Vec<_>>();
    assert_references(&kept, &items);
}

#[test]
fn a_new_window_holds_the_references_and_not_the_texts() {
    let items = history();

    let kept = retained_client_items(
        &items,
        &FileAudioDurations::default(),
        ResponseItemEnvelope::is_always_retained,
        /*window_features*/ None,
    );

    assert_references(&kept.into_values().collect::<Vec<_>>(), &items);
}

#[test]
fn a_summary_made_here_keeps_the_references_and_a_second_one_keeps_them_again() {
    let items = history();
    let mut context = ContextManager::default();
    context.replace_annotated(items.clone());
    let skills = |compacted: &[ResponseItemEnvelope]| {
        compacted
            .iter()
            .filter(|envelope| {
                invoked_skill(envelope).is_some()
                    || matches!(&envelope.item, ResponseItem::FunctionCall { name, .. } if name == "Skill")
            })
            .cloned()
            .collect::<Vec<_>>()
    };

    let compacted = crate::compact::build_compacted_history(&context, "the summary");
    assert_references(&skills(&compacted), &items);
    assert!(
        compacted
            .iter()
            .all(|envelope| !matches!(&envelope.item, ResponseItem::FunctionCall { name, .. } if name == "Bash")),
        "other tool work is left to the summary: {compacted:?}"
    );

    context.replace_annotated(compacted.clone());
    let again = crate::compact::build_compacted_history(&context, "the second summary");
    assert_eq!(skills(&again), skills(&compacted));
}

#[test]
fn a_fresh_child_gets_no_reference_to_its_parents_skills() {
    let kept = retained_client_items(
        &history(),
        &FileAudioDurations::default(),
        |item| item.child_retention() == Some(true),
        /*window_features*/ None,
    );

    assert_eq!(kept.into_values().collect::<Vec<_>>(), Vec::new());
}

#[test]
fn a_result_whose_call_is_gone_is_left_out() {
    let mut items = history();
    items.remove(5);

    let mut kept = kept_exchanges(&items);
    kept.sort_by_key(|(position, _)| *position);

    assert_eq!(
        kept.iter()
            .map(|(position, _)| *position)
            .collect::<Vec<_>>(),
        vec![6, 7],
        "only the skill whose call is there"
    );
}
