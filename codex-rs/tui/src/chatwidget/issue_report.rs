// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Progress of `/feedback`'s issue report in the chat history.

use super::*;

impl ChatWidget {
    pub(crate) fn show_issue_report_loading(&mut self) {
        self.flush_answer_stream_with_separator();
        self.flush_active_cell();
        self.transcript.active_cell = Some(Box::new(history_cell::IssueReportLoadingCell::new(
            self.local_settings.tui.animations && self.local_settings.tui.effects.progress,
        )));
        self.bump_active_cell_revision();
        self.request_redraw();
    }

    pub(crate) fn clear_issue_report_loading(&mut self) {
        if !self.issue_report_loading_active() {
            return;
        }

        self.transcript.active_cell = None;
        self.bump_active_cell_revision();
        self.request_redraw();
    }

    /// Whether the progress line is the active cell, where Esc cancels the report.
    pub(super) fn issue_report_loading_active(&self) -> bool {
        self.transcript
            .active_cell
            .as_ref()
            .is_some_and(|active| active.as_any().is::<history_cell::IssueReportLoadingCell>())
    }
}
