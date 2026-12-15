// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_protocol::models::ContentItem;
use codex_protocol::models::ContentItemKind;
use codex_protocol::models::input_text;

use super::ContextualUserFragment;

/// What a hook run with `asyncRewake` wrote when it exited with code 2, given to the model in
/// a `<system-reminder>` as Claude Code gives it, so that the model can react to a failure of
/// long-running background work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AsyncHookRewake {
    /// The event and, for a tool's events, the tool: `PostToolUse:Write`.
    pub(crate) hook_name: String,
    pub(crate) command: String,
    /// The hook's stderr, or its stdout where stderr is empty.
    pub(crate) output: String,
}

impl From<codex_hooks::AsyncRewake> for AsyncHookRewake {
    fn from(rewake: codex_hooks::AsyncRewake) -> Self {
        Self {
            hook_name: rewake.hook_name,
            command: rewake.command,
            output: rewake.output,
        }
    }
}

impl ContextualUserFragment for AsyncHookRewake {
    fn content_kind(&self) -> ContentItemKind {
        ContentItemKind("hooks.async_rewake".to_string())
    }

    fn role(&self) -> &'static str {
        "user"
    }

    fn markers(&self) -> (&'static str, &'static str) {
        Self::type_markers()
    }

    fn type_markers() -> (&'static str, &'static str) {
        ("<system-reminder>\n", "\n</system-reminder>")
    }

    fn body(&self) -> ContentItem {
        input_text(format!(
            codex_prompt_texts::text!("core/context/async_hook_rewake/body.md"),
            hook_name = self.hook_name,
            command = self.command,
            output = self.output,
        ))
    }
}

#[cfg(test)]
#[path = "async_hook_rewake_tests.rs"]
mod tests;
