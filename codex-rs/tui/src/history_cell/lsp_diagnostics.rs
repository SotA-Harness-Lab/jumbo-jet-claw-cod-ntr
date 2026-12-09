// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The notice that the model was told what the language servers reported, as Claude Code
//! shows `Found N new diagnostic issues`: one line in the chat, the diagnostics themselves in
//! the transcript.

use super::*;

#[derive(Debug)]
pub(crate) struct LspDiagnosticsCell {
    issues: u32,
    files: u32,
    /// The diagnostics as the model got them, file by file.
    summary: String,
}

impl LspDiagnosticsCell {
    pub(crate) fn new(issues: u32, files: u32, summary: String) -> Self {
        Self {
            issues,
            files,
            summary,
        }
    }

    fn header(&self) -> Line<'static> {
        let issues = self.issues;
        let files = self.files;
        let text = match (issues == 1, files == 1) {
            (true, true) => tr!(
                "Found {issues} new diagnostic issue in {files} file",
                issues,
                files
            ),
            (true, false) => {
                tr!(
                    "Found {issues} new diagnostic issue in {files} files",
                    issues,
                    files
                )
            }
            (false, true) => {
                tr!(
                    "Found {issues} new diagnostic issues in {files} file",
                    issues,
                    files
                )
            }
            (false, false) => {
                tr!(
                    "Found {issues} new diagnostic issues in {files} files",
                    issues,
                    files
                )
            }
        };
        vec!["• ".dim(), text.into()].into()
    }
}

impl HistoryCell for LspDiagnosticsCell {
    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        vec![self.header()]
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        self.transcript_lines(u16::MAX)
    }

    fn transcript_lines(&self, _width: u16) -> Vec<Line<'static>> {
        let mut lines = vec![self.header()];
        lines.extend(
            self.summary
                .lines()
                .map(|line| Line::from(format!("  {line}")).dim()),
        );
        lines
    }
}

#[cfg(test)]
#[path = "lsp_diagnostics_tests.rs"]
mod tests;
