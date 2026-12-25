// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;
use std::path::PathBuf;

fn encoded(change: &FileUpdateChange) -> Value {
    serde_json::to_value(change_content(change)).expect("content encodes")
}

#[test]
fn hunks_split_old_and_new_text() {
    let diff = "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,3 +1,3 @@\n fn a() {\n-    old();\n+    new();\n }\n@@ -10,2 +10,3 @@\n keep\n+added\n\\ No newline at end of file\n";
    assert_eq!(
        hunks(diff),
        vec![
            Hunk {
                old_text: "fn a() {\n    old();\n}\n".to_string(),
                new_text: "fn a() {\n    new();\n}\n".to_string(),
            },
            Hunk {
                old_text: "keep\n".to_string(),
                new_text: "keep\nadded\n".to_string(),
            },
        ]
    );
}

#[test]
fn move_trailer_is_not_part_of_a_hunk() {
    let diff = "@@ -1 +1 @@\n-a\n+b\n\n\nMoved to: /w/new.rs";
    assert_eq!(
        hunks(diff),
        vec![Hunk {
            old_text: "a\n".to_string(),
            new_text: "b\n".to_string(),
        }]
    );
}

#[test]
fn added_file_has_no_old_text() {
    let change = FileUpdateChange {
        path: "/w/new.rs".to_string(),
        path_uri: None,
        kind: PatchChangeKind::Add,
        diff: "fn main() {}\n".to_string(),
    };
    assert_eq!(
        encoded(&change),
        json!([{ "type": "diff", "path": "/w/new.rs", "newText": "fn main() {}\n" }])
    );
}

#[test]
fn deleted_file_keeps_its_text_as_old_text() {
    let change = FileUpdateChange {
        path: "/w/gone.rs".to_string(),
        path_uri: None,
        kind: PatchChangeKind::Delete,
        diff: "bye\n".to_string(),
    };
    assert_eq!(
        encoded(&change),
        json!([{ "type": "diff", "path": "/w/gone.rs", "oldText": "bye\n", "newText": "" }])
    );
}

#[test]
fn update_yields_one_diff_per_hunk_at_the_destination() {
    let change = FileUpdateChange {
        path: "/w/a.rs".to_string(),
        path_uri: None,
        kind: PatchChangeKind::Update {
            move_path: Some(PathBuf::from("/w/b.rs")),
            move_path_uri: None,
        },
        diff: "@@ -1 +1 @@\n-a\n+b\n@@ -5 +5 @@\n-c\n+d\n\n\nMoved to: /w/b.rs".to_string(),
    };
    assert_eq!(
        encoded(&change),
        json!([
            { "type": "diff", "path": "/w/b.rs", "oldText": "a\n", "newText": "b\n" },
            { "type": "diff", "path": "/w/b.rs", "oldText": "c\n", "newText": "d\n" },
        ])
    );
}

#[test]
fn update_without_hunks_falls_back_to_text() {
    let change = FileUpdateChange {
        path: "/w/a.rs".to_string(),
        path_uri: None,
        kind: PatchChangeKind::Update {
            move_path: None,
            move_path_uri: None,
        },
        diff: "binary files differ".to_string(),
    };
    assert_eq!(
        encoded(&change),
        json!([{
            "type": "content",
            "content": { "type": "text", "text": "binary files differ" },
        }])
    );
}

#[test]
fn locations_name_every_changed_file() {
    let changes = vec![
        FileUpdateChange {
            path: "/w/a.rs".to_string(),
            path_uri: None,
            kind: PatchChangeKind::Add,
            diff: "a".to_string(),
        },
        FileUpdateChange {
            path: "/w/b.rs".to_string(),
            path_uri: None,
            kind: PatchChangeKind::Delete,
            diff: "b".to_string(),
        },
    ];
    let (content, locations) = changes_content(&changes);
    assert_eq!(content.len(), 2);
    assert_eq!(
        serde_json::to_value(locations).expect("locations encode"),
        json!([{ "path": "/w/a.rs" }, { "path": "/w/b.rs" }])
    );
}
