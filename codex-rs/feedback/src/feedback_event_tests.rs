// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: feedback reports are saved locally only

//! Feedback report contracts for titles, report grouping, and lossless comment bodies.

use crate::CodexFeedback;
use crate::FeedbackReport;
use crate::FeedbackReportLevel;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;

#[test]
fn custom_titles_preserve_comments_and_keep_submissions_separate() {
    let snapshot = CodexFeedback::new().snapshot(/*session_id*/ None);
    let tags = BTreeMap::from([
        (
            "feedback_title".to_string(),
            " \t\u{2003}Workflow  feedback\nwith 🌍 context\r\n ".to_string(),
        ),
        ("entrypoint".to_string(), "task-picker".to_string()),
    ]);
    let title = "Workflow  feedback\nwith 🌍 context";
    for (reason, reason_tag) in [
        (
            Some("  The\n\nworkflow\twas\u{2003}useful 🌍.  "),
            Some("  The  workflow\twas\u{2003}useful 🌍.  "),
        ),
        (Some(""), Some("")),
        (None, None),
    ] {
        let report =
            snapshot.feedback_report("other", reason, Some(&tags), /*session_source*/ None);
        let mut expected_tags = tags.clone();
        expected_tags.extend([
            ("thread_id".to_string(), snapshot.thread_id.clone()),
            ("classification".to_string(), "other".to_string()),
            (
                "cli_version".to_string(),
                env!("CARGO_PKG_VERSION").to_string(),
            ),
        ]);
        if let Some(reason_tag) = reason_tag {
            expected_tags.insert("reason".to_string(), reason_tag.to_string());
        }
        assert_eq!(
            report,
            FeedbackReport {
                event_id: report.event_id.clone(),
                timestamp: report.timestamp,
                level: FeedbackReportLevel::Info,
                title: title.to_string(),
                comment: reason.map(str::to_string),
                fingerprint: Some(report.event_id.clone()),
                tags: expected_tags,
            }
        );
        let next_report =
            snapshot.feedback_report("other", reason, Some(&tags), /*session_source*/ None);
        assert_ne!(report.fingerprint, next_report.fingerprint);
    }
}

#[test]
fn missing_or_blank_titles_preserve_session_titles_and_default_grouping() {
    let snapshot = CodexFeedback::new().snapshot(/*session_id*/ None);
    let reason = "  Feedback\nwith 🌍 context.  ";
    for custom_title in [None, Some(""), Some(" \t\n\u{2003} ")] {
        let tags = custom_title
            .map(|title| BTreeMap::from([("feedback_title".to_string(), title.to_string())]));
        let report = snapshot.feedback_report(
            "bug",
            Some(reason),
            tags.as_ref(),
            /*session_source*/ None,
        );
        let title = format!("[Bug]: Codex session {}", snapshot.thread_id);
        let mut expected_tags = tags.unwrap_or_default();
        expected_tags.extend([
            ("thread_id".to_string(), snapshot.thread_id.clone()),
            ("classification".to_string(), "bug".to_string()),
            (
                "cli_version".to_string(),
                env!("CARGO_PKG_VERSION").to_string(),
            ),
            (
                "reason".to_string(),
                "  Feedback with 🌍 context.  ".to_string(),
            ),
        ]);
        assert_eq!(
            report,
            FeedbackReport {
                event_id: report.event_id.clone(),
                timestamp: report.timestamp,
                level: FeedbackReportLevel::Error,
                title,
                comment: Some(reason.to_string()),
                fingerprint: None,
                tags: expected_tags,
            }
        );
    }
}

#[test]
fn reason_tag_previews_preserve_full_comments_in_the_report() {
    let snapshot = CodexFeedback::new().snapshot(/*session_id*/ None);
    let title = format!("[Bug]: Codex session {}", snapshot.thread_id);
    for (reason, preview) in [
        ("A short comment".to_string(), "A short comment".to_string()),
        (
            "First\r\n\r\nSecond\rThird\n".to_string(),
            "First    Second Third ".to_string(),
        ),
        ("a".repeat(200), "a".repeat(200)),
        ("a".repeat(201), "a".repeat(200)),
        (format!("{}extra", "界🌍".repeat(100)), "界🌍".repeat(100)),
    ] {
        let report = snapshot.feedback_report(
            "bug",
            Some(&reason),
            /*tags*/ None,
            /*session_source*/ None,
        );
        assert_eq!(
            report,
            FeedbackReport {
                event_id: report.event_id.clone(),
                timestamp: report.timestamp,
                level: FeedbackReportLevel::Error,
                title: title.clone(),
                comment: Some(reason),
                fingerprint: None,
                tags: BTreeMap::from([
                    ("thread_id".to_string(), snapshot.thread_id.clone()),
                    ("classification".to_string(), "bug".to_string()),
                    (
                        "cli_version".to_string(),
                        env!("CARGO_PKG_VERSION").to_string()
                    ),
                    ("reason".to_string(), preview),
                ]),
            }
        );
    }
}

#[test]
fn serialized_report_holds_safe_reason_tag_and_full_comment() {
    let snapshot = CodexFeedback::new().snapshot(/*session_id*/ None);
    let reason = format!("first\r\nsecond\n{}tail", "界🌍".repeat(120));
    let tags = BTreeMap::from([("reason".to_string(), "caller override\n".to_string())]);
    let report = snapshot
        .feedback_report(
            "bug",
            Some(&reason),
            Some(&tags),
            /*session_source*/ None,
        )
        .to_json();

    assert_eq!(
        report["tags"]["reason"].as_str().unwrap().chars().count(),
        200
    );
    let title = format!("[Bug]: Codex session {}", snapshot.thread_id);
    let expected_tags = serde_json::json!({
        "thread_id": snapshot.thread_id,
        "classification": "bug",
        "cli_version": env!("CARGO_PKG_VERSION"),
        "reason": format!("first  second {}", "界🌍".repeat(93)),
    });
    let expected_exception = serde_json::json!({
        "values": [{ "type": title, "value": reason }],
    });
    assert_eq!(
        (&report["message"], &report["tags"], &report["exception"]),
        (
            &serde_json::Value::String(title),
            &expected_tags,
            &expected_exception
        )
    );
    assert_eq!(report.get("level"), None);
    assert_eq!(report.get("fingerprint"), None);
    assert_eq!(report["event_id"].as_str().map(str::len), Some(32));
}
