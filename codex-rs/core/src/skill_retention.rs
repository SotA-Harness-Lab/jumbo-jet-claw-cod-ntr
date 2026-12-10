// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! What a new context window keeps of the skills the model invoked. The `Skill` tool gives a
//! skill's text as its result, and a compaction summarizes tool work, so the model would
//! lose even the fact that it was following a skill. Putting the texts back would fill the
//! new window with what the work ahead may not need. A new window therefore starts with a
//! reference to each skill: the call of its newest invocation, in its place, with a line as
//! its result that names the skill (`SKILL "<name>"`, `crate::references`) and says to
//! invoke it again before work it covers. The model judges whether it needs the text back.
//! An older invocation of the same skill goes.
//!
//! Every way to compact chooses what a window keeps through the same selection
//! (`compact_remote_v2::select_retained_items`), which asks [`kept_exchanges`]. A fold that
//! takes a skill's text in names the skill in its header (`history_fold::plan`).

use codex_history::ResponseItemEnvelope;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseItem;

use crate::tools::is_matching_tool_output;

/// The skill `envelope` belongs to, when it is the result of a `Skill` call: the skill's
/// text, or the reference a compaction put in its place.
pub(crate) fn invoked_skill(envelope: &ResponseItemEnvelope) -> Option<&str> {
    envelope.metadata.as_ref()?.invoked_skill.as_deref()
}

/// What a compaction of `items` keeps of the skills invoked, as positions in `items` with
/// the item to keep there: for each skill the call of its newest invocation, and a
/// reference to the skill in place of the result.
pub(crate) fn kept_exchanges(items: &[ResponseItemEnvelope]) -> Vec<(usize, ResponseItemEnvelope)> {
    let mut seen: Vec<&str> = Vec::new();
    let mut kept = Vec::new();
    for (position, result) in items.iter().enumerate().rev() {
        let Some(name) = invoked_skill(result) else {
            continue;
        };
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let Some(call_position) = items[..position]
            .iter()
            .rposition(|call| is_matching_tool_output(&call.item, &result.item))
        else {
            continue;
        };
        kept.push((call_position, items[call_position].clone()));
        kept.push((position, reference(result, name)));
    }
    kept
}

/// `result` with a reference to the skill in place of its text.
fn reference(result: &ResponseItemEnvelope, name: &str) -> ResponseItemEnvelope {
    let mut result = result.clone();
    if let ResponseItem::FunctionCallOutput { output, .. } = &mut result.item {
        *output = FunctionCallOutputPayload::from_text(format!(
            codex_prompt_texts::text!("core/compact/skill_reference.md"),
            skill = crate::references::skill(name)
        ));
    }
    if let Some(metadata) = &mut result.metadata {
        metadata.history_truncation_token_limit = None;
    }
    result
}

#[cfg(test)]
#[path = "skill_retention_tests.rs"]
mod tests;
