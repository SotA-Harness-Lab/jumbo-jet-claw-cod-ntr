// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

fn take_summary(diagnostics: &Diagnostics) -> Option<String> {
    diagnostics.take_report().map(|report| report.summary)
}

fn report(message: &str, severity: u64, line: u64) -> Value {
    json!({
        "message": message,
        "severity": severity,
        "range": {"start": {"line": line, "character": 4}, "end": {"line": line, "character": 9}},
    })
}

fn publish(diagnostics: &Diagnostics, file: &str, reported: Vec<Value>) {
    diagnostics.publish(&json!({"uri": format!("file://{file}"), "diagnostics": reported}));
}

#[test]
fn tells_new_diagnostics_once_the_most_severe_first() {
    let diagnostics = Diagnostics::default();
    assert_eq!(take_summary(&diagnostics), None);
    let mut typed = report("mismatched types", 1, 41);
    typed["code"] = json!("E0308");
    typed["source"] = json!("rustc");
    publish(
        &diagnostics,
        "/w/src/a.rs",
        vec![report("unused variable", 2, 2), typed.clone()],
    );
    publish(
        &diagnostics,
        "/w/src/b.rs",
        vec![json!({"message": "no severity"})],
    );
    // The same report again, as servers send it, adds nothing.
    publish(
        &diagnostics,
        "/w/src/a.rs",
        vec![typed.clone(), report("a hint", 4, 0)],
    );
    publish(&diagnostics, "/w/src/c.rs", vec![]);
    assert_eq!(
        take_summary(&diagnostics).as_deref(),
        Some(
            "a.rs:\n  ✘ [Line 42:5] mismatched types [E0308] (rustc)\n  ⚠ [Line 3:5] unused variable\n  ★ [Line 1:5] a hint\n\nb.rs:\n  ✘ [Line 1:1] no severity"
        )
    );
    assert_eq!(take_summary(&diagnostics), None);

    // What was told is not told again, until the file is edited.
    publish(
        &diagnostics,
        "/w/src/a.rs",
        vec![typed.clone(), report("new one", 3, 7)],
    );
    assert_eq!(
        take_summary(&diagnostics).as_deref(),
        Some("a.rs:\n  ℹ [Line 8:5] new one")
    );
    diagnostics.file_edited("/w/src/a.rs");
    publish(&diagnostics, "/w/src/a.rs", vec![typed]);
    assert_eq!(
        take_summary(&diagnostics).as_deref(),
        Some("a.rs:\n  ✘ [Line 42:5] mismatched types [E0308] (rustc)")
    );
}

#[test]
fn limits_how_much_is_told() {
    let diagnostics = Diagnostics::default();
    for file in ["a", "b", "c", "d"] {
        let reported = (0..12)
            .map(|line| report(&format!("warning {line}"), 2, line))
            .chain([report("the error", 1, 99)])
            .collect();
        publish(&diagnostics, &format!("/w/{file}.rs"), reported);
    }
    let summary = take_summary(&diagnostics).expect("a summary");
    assert_eq!(summary.matches("[Line ").count(), 30);
    assert_eq!(summary.matches("the error").count(), 3);
    assert!(!summary.contains("d.rs"));

    let long = "x".repeat(600);
    publish(
        &diagnostics,
        "/w/long.rs",
        (0..10).map(|line| report(&long, 1, line)).collect(),
    );
    let summary = take_summary(&diagnostics).expect("a summary");
    assert_eq!(summary.chars().count(), 4000);
    assert!(summary.ends_with("…[truncated]"));
}

#[test]
fn a_report_counts_what_it_lists() {
    let diagnostics = Diagnostics::default();
    publish(
        &diagnostics,
        "/w/a.rs",
        vec![report("one", 1, 0), report("two", 2, 1)],
    );
    publish(&diagnostics, "/w/b.rs", vec![report("three", 1, 0)]);
    let report = diagnostics.take_report().expect("a report");
    assert_eq!((report.issues, report.files), (3, 2));
}
