// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: made the interface translatable; /feedback writes an issue report

//! The pickers of `/feedback`: the report's category, then whether to attach the conversation.

use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::widgets::Wrap;

use crate::app_event::AppEvent;
use crate::app_event::FeedbackCategory;
use crate::app_event_sender::AppEventSender;

use super::popup_consts::standard_popup_hint_line;

/// Build the selection popup params for feedback categories.
pub(crate) fn feedback_selection_params(
    app_event_tx: AppEventSender,
) -> super::SelectionViewParams {
    super::SelectionViewParams {
        title: Some(tr!("What do you want to report?").to_string()),
        items: vec![
            make_feedback_item(
                app_event_tx.clone(),
                tr!("bug"),
                tr!("Crash, error message, hang, or broken UI/behavior"),
                FeedbackCategory::Bug,
            ),
            make_feedback_item(
                app_event_tx.clone(),
                tr!("bad result"),
                tr!("Output was off-target, incorrect, incomplete, or unhelpful"),
                FeedbackCategory::BadResult,
            ),
            make_feedback_item(
                app_event_tx.clone(),
                tr!("safety check"),
                tr!("Benign usage blocked due to safety checks or refusals"),
                FeedbackCategory::SafetyCheck,
            ),
            make_feedback_item(
                app_event_tx.clone(),
                tr!("feature request"),
                tr!("Something jjcn should be able to do"),
                FeedbackCategory::FeatureRequest,
            ),
            make_feedback_item(
                app_event_tx,
                tr!("other"),
                tr!("A question, slowness, or anything else"),
                FeedbackCategory::Other,
            ),
        ],
        ..super::SelectionViewParams::picker()
    }
}

fn make_feedback_item(
    app_event_tx: AppEventSender,
    name: &str,
    description: &str,
    category: FeedbackCategory,
) -> super::SelectionItem {
    let action: super::SelectionAction = Box::new(move |_sender: &AppEventSender| {
        app_event_tx.send(AppEvent::OpenFeedbackNote { category });
    });
    super::SelectionItem {
        name: name.to_string(),
        description: Some(description.to_string()),
        actions: vec![action],
        dismiss_on_select: true,
        ..Default::default()
    }
}

/// Ask whether the conversation goes into the report; "No" is preselected.
pub(crate) fn feedback_conversation_params(
    app_event_tx: AppEventSender,
    category: FeedbackCategory,
    note: String,
) -> super::SelectionViewParams {
    let submit = |include_conversation: bool| -> super::SelectionAction {
        let tx = app_event_tx.clone();
        let note = note.clone();
        Box::new(move |_sender: &AppEventSender| {
            tx.send(AppEvent::SubmitFeedback {
                category,
                note: note.clone(),
                include_conversation,
            });
        })
    };

    let header_lines: Vec<Box<dyn crate::render::renderable::Renderable>> = vec![
        Line::from(tr!("Attach the conversation to the report?").bold()).into(),
        Line::from("").into(),
        Paragraph::new(tr!(
            "The model drafts the issue from your note, the recent conversation, and the program's recent warnings and errors. Yes also copies the whole conversation into the report."
        ))
        .dim()
        .wrap(Wrap { trim: false })
        .into(),
    ];

    super::SelectionViewParams {
        footer_hint: Some(standard_popup_hint_line()),
        items: vec![
            super::SelectionItem {
                name: tr!("Yes").to_string(),
                description: Some(tr!("Include the whole conversation").to_string()),
                actions: vec![submit(true)],
                dismiss_on_select: true,
                ..Default::default()
            },
            super::SelectionItem {
                name: tr!("No").to_string(),
                description: Some(tr!("Only the draft and its sources").to_string()),
                actions: vec![submit(false)],
                dismiss_on_select: true,
                ..Default::default()
            },
        ],
        header: Box::new(crate::render::renderable::ColumnRenderable::with(
            header_lines,
        )),
        initial_selected_idx: Some(1),
        ..super::SelectionViewParams::confirmation()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_event::AppEvent;
    use crate::app_event_sender::AppEventSender;
    use crate::render::renderable::Renderable;
    use pretty_assertions::assert_eq;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    fn render_renderable(renderable: &dyn Renderable, width: u16) -> String {
        let height = renderable.desired_height(width);
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        renderable.render(area, &mut buf);
        let mut lines: Vec<String> = (0..area.height)
            .map(|row| {
                let mut line = String::new();
                for col in 0..area.width {
                    let symbol = buf[(area.x + col, area.y + row)].symbol();
                    if symbol.is_empty() {
                        line.push(' ');
                    } else {
                        line.push_str(&crate::terminal_hyperlinks::strip_osc8(symbol));
                    }
                }
                line.trim_end().to_string()
            })
            .collect();
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        lines.join("\n")
    }

    #[test]
    fn feedback_conversation_choice_header() {
        let (tx_raw, _rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
        let params = feedback_conversation_params(
            AppEventSender::new(tx_raw),
            FeedbackCategory::Bug,
            "It hangs.".to_string(),
        );

        let rendered = render_renderable(params.header.as_ref(), /*width*/ 60);

        insta::assert_snapshot!("feedback_conversation_choice_header", rendered);
    }

    #[test]
    fn feedback_conversation_choice_defaults_to_no_and_submits_the_note() {
        for (index, include_conversation) in [(0, true), (1, false)] {
            let (tx_raw, mut rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
            let tx = AppEventSender::new(tx_raw);
            let params = feedback_conversation_params(
                tx.clone(),
                FeedbackCategory::FeatureRequest,
                "Allow exporting to HTML".to_string(),
            );
            assert_eq!(params.initial_selected_idx, Some(1));
            assert_eq!(params.items[1].name, "No");

            for action in &params.items[index].actions {
                action(&tx);
            }

            let Ok(AppEvent::SubmitFeedback {
                category,
                note,
                include_conversation: submitted,
            }) = rx.try_recv()
            else {
                panic!("expected a feedback submission");
            };
            assert_eq!(
                (category, note.as_str(), submitted),
                (
                    FeedbackCategory::FeatureRequest,
                    "Allow exporting to HTML",
                    include_conversation
                )
            );
        }
    }

    #[test]
    fn categories_open_the_note_view() {
        let (tx_raw, mut rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
        let tx = AppEventSender::new(tx_raw);
        let params = feedback_selection_params(tx.clone());
        let expected = [
            FeedbackCategory::Bug,
            FeedbackCategory::BadResult,
            FeedbackCategory::SafetyCheck,
            FeedbackCategory::FeatureRequest,
            FeedbackCategory::Other,
        ];
        assert_eq!(params.items.len(), expected.len());
        for (item, expected) in params.items.iter().zip(expected) {
            for action in &item.actions {
                action(&tx);
            }
            assert!(matches!(
                rx.try_recv(),
                Ok(AppEvent::OpenFeedbackNote { category }) if category == expected
            ));
        }
    }
}
