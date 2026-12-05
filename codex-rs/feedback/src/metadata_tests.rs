// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: tags are read from the snapshot directly

//! Exercise dynamic tag collection and bounded updates.

use crate::CodexFeedback;
use crate::*;
use pretty_assertions::assert_eq;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[test]
fn dynamic_tags_survive_alongside_static_fields() {
    let feedback = CodexFeedback::new();
    let _guard = tracing_subscriber::registry()
        .with(feedback.metadata_layer())
        .set_default();
    let mut expected: BTreeMap<_, _> = (0..200)
        .map(|index| {
            (
                format!("feature.test_{index}"),
                (index % 2 == 0).to_string(),
            )
        })
        .collect();
    expected.insert("model_context_window".to_string(), "872000".to_string());
    tracing::info!(
        target: FEEDBACK_TAGS_TARGET,
        model = "test-model",
        tags_json = ?tracing::field::display(serde_json::json!(expected)),
    );
    expected.insert("model".to_string(), "test-model".to_string());
    assert_eq!(feedback.snapshot().tags(), &expected);
}

#[test]
fn bounded_dynamic_tags_still_update_existing_values() {
    let feedback = CodexFeedback::new();
    let _guard = tracing_subscriber::registry()
        .with(feedback.metadata_layer())
        .set_default();
    let mut expected: BTreeMap<_, _> = (0..MAX_FEEDBACK_TAGS)
        .map(|index| (format!("feature.test_{index}"), "false".to_string()))
        .collect();
    tracing::info!(target: FEEDBACK_TAGS_TARGET, tags_json = %serde_json::json!(expected));
    tracing::info!(
        target: FEEDBACK_TAGS_TARGET,
        tags_json = %serde_json::json!({
            "feature.overflow": "true",
            "feature.test_0": "true",
        }),
    );
    expected.insert("feature.test_0".to_string(), "true".to_string());
    assert_eq!(feedback.snapshot().tags(), &expected);
    tracing::info!(
        target: FEEDBACK_TAGS_TARGET,
        tags_json = %serde_json::json!({"feature.test_0": "false"}),
    );
    expected.insert("feature.test_0".to_string(), "false".to_string());
    assert_eq!(feedback.snapshot().tags(), &expected);
}
