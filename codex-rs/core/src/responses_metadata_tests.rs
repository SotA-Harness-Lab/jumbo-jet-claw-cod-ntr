// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: request metadata carries no Git, installation or attribution data

#![cfg(test)]

use super::*;
use pretty_assertions::assert_eq;
use serde_json::json;

fn turn_metadata() -> CodexResponsesMetadata {
    let mut metadata =
        CodexResponsesMetadata::new("session".into(), "thread".into(), "window".into());
    metadata.request_kind = Some(CodexResponsesRequestKind::Turn);
    metadata.turn_id = Some("turn".into());
    metadata
}

#[test]
fn client_metadata_carries_request_identity_without_installation_or_attribution() {
    let metadata = turn_metadata();
    let body = metadata.client_metadata("test");
    assert_eq!(body[SESSION_ID_KEY], "session");
    assert_eq!(body[THREAD_ID_KEY], "thread");
    assert_eq!(body[TURN_ID_KEY], "turn");
    assert_eq!(body[X_CODEX_WINDOW_ID_HEADER], "window");
    assert!(!body.contains_key("x-codex-installation-id"));
    assert!(!body.contains_key("installation_id"));
    assert!(!body.contains_key("mcp_attribution"));

    let canonical: Value = serde_json::from_str(&body[X_CODEX_TURN_METADATA_HEADER]).unwrap();
    assert_eq!(
        canonical,
        json!({
            "session_id": "session",
            "thread_id": "thread",
            "turn_id": "turn",
            "window_id": "window",
            "request_kind": "turn",
        })
    );
}

#[test]
fn compatibility_header_matches_client_metadata_without_tool_inventory() {
    let mut metadata = turn_metadata();
    metadata
        .extra
        .insert("custom".into(), "retained-東京".into());
    metadata.tool_namespaces_info = Some(BTreeMap::from([(
        "shell".into(),
        TurnToolNamespaceInfo {
            name: "shell".into(),
            functions: BTreeMap::new(),
        },
    )]));
    let body = metadata.client_metadata("test");
    let canonical = &body[X_CODEX_TURN_METADATA_HEADER];
    assert!(canonical.is_ascii());
    let actual: Value = serde_json::from_str(canonical).unwrap();
    assert_eq!(actual, metadata.turn_metadata_value().unwrap());
    assert_eq!(actual["custom"], "retained-東京");
    assert!(actual.get("tool_namespaces_info").is_some());

    let header = metadata.compatibility_headers();
    let header: Value =
        serde_json::from_str(header[X_CODEX_TURN_METADATA_HEADER].to_str().unwrap()).unwrap();
    let mut expected = actual;
    expected
        .as_object_mut()
        .unwrap()
        .remove("tool_namespaces_info");
    assert_eq!(header, expected);
}
