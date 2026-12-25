// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_protocol::models::ContentItem;
use codex_protocol::models::ResponseItem;
use pretty_assertions::assert_eq;

use super::*;

#[test]
fn renders_as_claude_codes_rewake_reminder() {
    let fragment = AsyncHookRewake::from(codex_hooks::AsyncRewake {
        hook_name: "PostToolUse:Write".to_string(),
        command: "./run-tests.sh".to_string(),
        output: "2 tests failed".to_string(),
        wake: true,
    });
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
        "<system-reminder>\nPostToolUse:Write hook blocking error from command \"./run-tests.sh\": 2 tests failed\n</system-reminder>"
    );
    assert!(AsyncHookRewake::matches_text(&text));
}
