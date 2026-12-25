// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::PermissionRewriteOffer;
use super::PermissionRewrites;

#[test]
fn a_call_takes_a_hooks_updated_input_once() {
    let rewrites = PermissionRewrites::default();
    rewrites.accept("call-1", "Bash");

    assert_eq!(rewrites.take("call-1"), None, "no hook gave an input yet");
    assert_eq!(
        rewrites.offer("call-1", "Bash", json!({"command": "npm run lint"})),
        PermissionRewriteOffer::Taken
    );
    assert_eq!(
        rewrites.take("call-1"),
        Some(json!({"command": "npm run lint"}))
    );
    assert_eq!(rewrites.take("call-1"), None);

    // The call runs with the hook's input now: another one is not taken.
    assert_eq!(
        rewrites.offer("call-1", "Bash", json!({"command": "npm test"})),
        PermissionRewriteOffer::AlreadyRewritten
    );
    assert_eq!(rewrites.take("call-1"), None);
}

#[test]
fn an_input_for_another_call_or_tool_is_not_taken() {
    let rewrites = PermissionRewrites::default();
    rewrites.accept("call-1", "Write");

    assert_eq!(
        rewrites.offer("call-2", "Write", json!({"file_path": "/tmp/a"})),
        PermissionRewriteOffer::NotApplicable
    );
    // The approval was asked for a command the call runs, not for the call itself.
    assert_eq!(
        rewrites.offer("call-1", "Bash", json!({"command": "true"})),
        PermissionRewriteOffer::NotApplicable
    );
    assert_eq!(rewrites.take("call-1"), None);
}
