// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_protocol::models::ContentItem;
use codex_protocol::models::ContentItemKind;
use codex_protocol::models::input_text;

use super::ContextualUserFragment;

/// What the language servers reported that the model was not told yet, added before a
/// request to the model as Claude Code adds its diagnostics attachment: a user message of
/// `<new-diagnostics>` in a `<system-reminder>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LspDiagnostics {
    /// Claude Code's summary of the diagnostics, file by file.
    pub(crate) summary: String,
}

impl ContextualUserFragment for LspDiagnostics {
    fn content_kind(&self) -> ContentItemKind {
        ContentItemKind("lsp.diagnostics".to_string())
    }

    fn role(&self) -> &'static str {
        "user"
    }

    fn markers(&self) -> (&'static str, &'static str) {
        Self::type_markers()
    }

    fn type_markers() -> (&'static str, &'static str) {
        (
            "<system-reminder>\n<new-diagnostics>",
            "</new-diagnostics>\n</system-reminder>",
        )
    }

    fn body(&self) -> ContentItem {
        input_text(format!(
            codex_prompt_texts::text!("core/context/lsp_diagnostics/body.md"),
            self.summary
        ))
    }
}

#[cfg(test)]
#[path = "lsp_diagnostics_tests.rs"]
mod tests;
