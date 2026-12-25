// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: made the interface translatable

//! Render file-change approval descriptions and cross-platform destinations.

use super::approval_overlay::ApplyPatchApprovalRequest;
use crate::render::renderable::Renderable;
use crate::terminal_hyperlinks::HyperlinkText;
use codex_utils_path_uri::LegacyAppPathString;
use ratatui::style::Stylize;
use ratatui::text::Line;

pub(super) fn build_header(request: &ApplyPatchApprovalRequest) -> Box<dyn Renderable> {
    let mut header = Vec::new();
    if let Some(thread_label) = &request.thread_label {
        header.push(Line::from(vec![
            tr!("Thread: ").into(),
            thread_label.clone().bold(),
        ]));
    }

    if !header.is_empty() {
        header.push(Line::from(""));
    }

    let description = request
        .reason
        .as_deref()
        .filter(|reason| !reason.is_empty())
        .unwrap_or(tr!("Apply proposed file edits"));
    header.push(Line::from_iter([
        tr!("Description: ").into(),
        description.to_string().italic(),
    ]));

    // The chat directory gives context for old relative paths. It may be on
    // a different machine, so keep it separate from the actual destination.
    let mut unqualified = request
        .changes
        .iter()
        .filter(|change| change.path_uri.is_none() && change.move_path_uri().is_none())
        .flat_map(|change| {
            std::iter::once(std::path::Path::new(&change.path)).chain(change.move_path())
        });
    if let Some(cwd) = &request.cwd
        && unqualified.any(|path| {
            LegacyAppPathString::from_path(path)
                .infer_absolute_path_convention()
                .is_none()
        })
    {
        let cwd = cwd.to_string_lossy().replace(char::is_control, "�");
        header.push(format!("Chat directory: {cwd}").into());
    }
    if request.changes.is_empty() {
        header.push(Line::from(vec![
            tr!("Destination: ").into(),
            tr!("unavailable").bold(),
        ]));
    }
    for change in &request.changes {
        let destination = change.display_label(/*cwd*/ None);
        header.push(Line::from_iter([
            tr!("Destination: ").into(),
            destination.bold(),
        ]));
    }
    Box::new(HyperlinkText::new(header))
}
