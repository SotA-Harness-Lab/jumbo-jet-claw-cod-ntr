// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_protocol::models::ContentItem;
use codex_protocol::models::ResponseItem;
use pretty_assertions::assert_eq;

use super::*;

#[test]
fn renders_as_claude_codes_diagnostics_reminder() {
    let fragment = LspDiagnostics {
        summary: "a.rs:\n  ✘ [Line 1:1] oops".to_string(),
    };
    let item = ContextualUserFragment::into(fragment);
    let ResponseItem::Message { role, content, .. } = item else {
        panic!("a message");
    };
    assert_eq!(role, "user");
    let text = match content.as_slice() {
        [ContentItem::InputText { text }] => text.clone(),
        other => panic!("one text item, got {other:?}"),
    };
    assert_eq!(
        text,
        "<system-reminder>\n<new-diagnostics>The following new diagnostic issues were detected:\n\na.rs:\n  ✘ [Line 1:1] oops</new-diagnostics>\n</system-reminder>"
    );
    assert!(LspDiagnostics::matches_text(&text));
}
