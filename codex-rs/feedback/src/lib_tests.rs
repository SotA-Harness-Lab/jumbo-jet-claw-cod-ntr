// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: tests of the log ring and tags only

#![cfg(test)]

//! Unit tests for the crate and its related test suites.

use super::*;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[test]
fn ring_buffer_drops_front_when_full() {
    let fb = CodexFeedback::with_capacity(/*max_bytes*/ 8);
    {
        let mut w = fb.make_writer().make_writer();
        w.write_all(b"abcdefgh").unwrap();
        w.write_all(b"ij").unwrap();
    }
    let snap = fb.snapshot();
    // Capacity 8: after writing 10 bytes, we should keep the last 8.
    pretty_assertions::assert_eq!(std::str::from_utf8(&snap.bytes).unwrap(), "cdefghij");
}

#[test]
fn logger_layer_filters_noisy_trace_payloads() {
    let fb = CodexFeedback::new();
    let _guard = tracing_subscriber::registry()
        // Keep another TRACE subscriber interested so bridged records are
        // emitted; feedback must still reject them with its own filter.
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::sink))
        .with(fb.logger_layer())
        .set_default();

    tracing::trace!(target: "codex_api::responses_websocket_timing", payload = "secret");
    tracing::event!(
        target: "codex_otel.log_only", tracing::Level::INFO,
        event.name = "codex.agent_response", response = "private-agent-response"
    );
    tracing::info!(target: "codex_otel.log_only", rationale = "private-guardian-rationale");
    tracing::trace!(target: "codex_http_client::transport", "transport-trace");
    tracing::trace!(target: "codex_api::sse", "sse-trace");
    tracing::trace!(target: "codex_api::sse::responses", "nested-sse-trace");
    tracing::debug!(target: "codex_http_client::transport", "transport-debug");
    tracing::debug!(target: "codex_api::sse::responses", "sse-debug");
    tracing::debug!(target: "rmcp::transport::auth", "malformed-resource-secret");
    tracing::info!(target: "rmcp::transport::auth", "oauth-info");
    tracing::trace!(target: "codex_feedback_test", "unrelated-trace");
    log::trace!(target: "codex_feedback_test", "unrelated-log-trace");
    log::trace!(
        target: "tungstenite::handshake::client",
        "websocket-handshake-payload"
    );
    log::trace!(target: "tungstenite::protocol", "websocket-frame-payload");
    log::debug!(target: "tungstenite::protocol", "websocket-debug");

    let logs = String::from_utf8(fb.snapshot().bytes).unwrap();
    for excluded in [
        "secret",
        "private-agent-response",
        "private-guardian-rationale",
        "transport-trace",
        "sse-trace",
        "nested-sse-trace",
        "websocket-handshake-payload",
        "websocket-frame-payload",
    ] {
        assert!(!logs.contains(excluded));
    }
    for retained in [
        "oauth-info",
        "transport-debug",
        "sse-debug",
        "unrelated-trace",
        "unrelated-log-trace",
        "websocket-debug",
    ] {
        assert!(logs.contains(retained));
    }
}

#[test]
fn metadata_layer_records_tags_from_feedback_target() {
    let fb = CodexFeedback::new();
    let _guard = tracing_subscriber::registry()
        .with(fb.metadata_layer())
        .set_default();

    tracing::info!(target: FEEDBACK_TAGS_TARGET, model = "gpt-5", cached = true, "tags");

    let snap = fb.snapshot();
    pretty_assertions::assert_eq!(snap.tags.get("model").map(String::as_str), Some("gpt-5"));
    pretty_assertions::assert_eq!(snap.tags.get("cached").map(String::as_str), Some("true"));
}

#[path = "metadata_tests.rs"]
mod metadata_tests;
