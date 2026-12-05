// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: the note becomes an issue report

use super::*;
use pretty_assertions::assert_eq;
use std::time::Duration;

fn render(view: &FeedbackNoteView, width: u16) -> String {
    let height = view.desired_height(width);
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    view.render(area, &mut buf);
    render_buffer(area, &buf)
}

fn render_buffer(area: Rect, buf: &Buffer) -> String {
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

    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

fn make_view(category: FeedbackCategory) -> FeedbackNoteView {
    let (tx_raw, _rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
    let tx = AppEventSender::new(tx_raw);
    FeedbackNoteView::new(category, tx)
}

#[test]
fn feedback_category_titles() {
    for (category, title) in [
        (FeedbackCategory::Bug, "▌ Describe the problem (bug)"),
        (
            FeedbackCategory::BadResult,
            "▌ Describe the problem (bad result)",
        ),
        (
            FeedbackCategory::SafetyCheck,
            "▌ Describe the problem (safety check)",
        ),
        (
            FeedbackCategory::FeatureRequest,
            "▌ Describe the request (feature request)",
        ),
        (FeedbackCategory::Other, "▌ Describe the question (other)"),
    ] {
        let rendered = render(&make_view(category), /*width*/ 60);
        assert_eq!(rendered.lines().next(), Some(title));
    }
}

#[test]
fn feedback_view_bug() {
    let view = make_view(FeedbackCategory::Bug);
    let rendered = render(&view, /*width*/ 60);
    insta::assert_snapshot!("feedback_view_bug", rendered);
}

#[test]
fn feedback_view_safety_check() {
    let view = make_view(FeedbackCategory::SafetyCheck);
    let rendered = render(&view, /*width*/ 60);
    insta::assert_snapshot!("feedback_view_safety_check", rendered);
}

#[test]
fn feedback_view_feature_request() {
    let view = make_view(FeedbackCategory::FeatureRequest);
    let rendered = render(&view, /*width*/ 60);
    insta::assert_snapshot!("feedback_view_feature_request", rendered);
}

#[test]
fn feedback_note_wraps_at_normal_and_narrow_widths() {
    let view = make_view(FeedbackCategory::Bug);
    let rendered = [80, 40]
        .map(|width| format!("{width} columns\n{}", render(&view, width)))
        .join("\n\n");
    insta::assert_snapshot!("feedback_note_widths", rendered);
}

#[test]
fn feedback_disclosure_scrolls_without_hiding_input_in_short_panes() {
    let mut rendered = Vec::new();
    for (width, height) in [(24, 6), (40, 5)] {
        let mut view = make_view(FeedbackCategory::Bug);
        view.handle_paste("A visible note.".to_string());
        let area = Rect::new(/*x*/ 0, /*y*/ 0, width, height);
        let mut initial = String::new();
        for (stage, key) in [
            ("initial", None),
            ("scrolled", Some(KeyCode::PageDown)),
            ("restored", Some(KeyCode::PageUp)),
        ] {
            if let Some(key) = key {
                view.handle_key_event(KeyEvent::from(key));
            }
            let mut buf = Buffer::empty(area);
            view.render(area, &mut buf);
            let text = render_buffer(area, &buf);
            assert!(text.contains("A visible note."));
            assert!(text.contains("enter "));
            assert!(
                view.cursor_pos(area)
                    .is_some_and(|(x, y)| x < width && y < height)
            );
            assert_eq!(view.is_complete(), false);
            match stage {
                "initial" => initial = text.clone(),
                "scrolled" => assert_ne!(text, initial),
                _ => assert_eq!(text, initial),
            }
            rendered.push(format!("{width}x{height} {stage}\n{text}"));
        }
    }
    insta::assert_snapshot!("feedback_disclosure_short_panes", rendered.join("\n\n"));
}

#[test]
fn feedback_disclosure_keeps_editor_visible_in_four_rows() {
    let mut view = make_view(FeedbackCategory::Bug);
    view.handle_paste("A visible note.".to_string());
    let area = Rect::new(
        /*x*/ 0, /*y*/ 0, /*width*/ 80, /*height*/ 4,
    );
    let mut buf = Buffer::empty(area);
    view.render(area, &mut buf);

    assert!(
        view.cursor_pos(area)
            .is_some_and(|(x, y)| area.contains((x, y).into()))
    );
    let initial = render_buffer(area, &buf);
    assert!(initial.contains("The report is written as an issue into"));
    assert!(initial.contains("A visible note."));
    assert!(initial.contains("enter continue"));

    let narrow_area = Rect::new(
        /*x*/ 0, /*y*/ 0, /*width*/ 24, /*height*/ 4,
    );
    let mut view = make_view(FeedbackCategory::SafetyCheck);
    let mut saw_disclosure_end = false;
    for _ in view.intro_lines(narrow_area.width, IntroContent::Full) {
        let mut buf = Buffer::empty(narrow_area);
        view.render(narrow_area, &mut buf);
        let text = render_buffer(narrow_area, &buf);
        assert!(text.contains("enter "));
        saw_disclosure_end |= text.contains("anywhere.");
        view.handle_key_event(KeyEvent::from(KeyCode::PageDown));
    }
    assert!(saw_disclosure_end);
}

#[test]
fn feedback_paste_burst_preserves_multiline_note_until_submit() {
    for note in ["x\nrest", "id\n\nbody", "foo\nbar", "x\t\nrest"] {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut view = FeedbackNoteView::new(FeedbackCategory::Bug, AppEventSender::new(tx));
        let now = Instant::now();
        for (index, ch) in note.chars().enumerate() {
            let code = match ch {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                ch => KeyCode::Char(ch),
            };
            view.handle_key_event_at(
                KeyEvent::from(code),
                now + Duration::from_millis(index as u64),
            );
            assert!(!view.is_complete());
            assert!(rx.try_recv().is_err());
        }
        let expected_note = note.replace('\t', "");
        assert_eq!(view.textarea.text(), expected_note);
        if note == "foo\nbar" {
            insta::assert_snapshot!("feedback_multiline_paste", render(&view, /*width*/ 60));
        }

        view.handle_key_event_at(
            KeyEvent::from(KeyCode::Enter),
            now + Duration::from_millis(200),
        );

        let AppEvent::OpenFeedbackConversationChoice {
            category,
            note: submitted,
        } = rx.try_recv().expect("conversation choice event")
        else {
            panic!("expected the conversation choice");
        };
        assert_eq!(
            (category, submitted),
            (FeedbackCategory::Bug, expected_note)
        );
        assert!(view.is_complete());
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn feedback_bracketed_paste_does_not_reach_chat_composer() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let tx = AppEventSender::new(tx);
    let mut pane = super::super::tests::test_pane(tx.clone());
    pane.show_view(Box::new(FeedbackNoteView::new(FeedbackCategory::Bug, tx)));
    // An explicit paste ends any preceding keystroke burst.
    pane.handle_key_event(KeyEvent::from(KeyCode::Char('x')));
    pane.handle_paste("\nrest".to_string());
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        pane.handle_key_event(KeyEvent::from(KeyCode::Enter)),
        super::super::InputResult::None
    ));
    let AppEvent::OpenFeedbackConversationChoice { note, .. } =
        rx.try_recv().expect("conversation choice event")
    else {
        panic!("expected the conversation choice");
    };
    assert_eq!(note, "x\nrest");
    assert!(pane.composer_is_empty());
    assert!(rx.try_recv().is_err());
}

#[test]
fn enter_continues_with_the_trimmed_note() {
    let (tx_raw, mut rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
    let tx = AppEventSender::new(tx_raw);
    let mut view = FeedbackNoteView::new(FeedbackCategory::Bug, tx);
    view.textarea.insert_str("  something broke  ");

    view.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    let event = rx.try_recv().expect("conversation choice event");
    assert!(matches!(
        event,
        AppEvent::OpenFeedbackConversationChoice {
            category: FeedbackCategory::Bug,
            note,
        } if note == "something broke"
    ));
    assert_eq!(view.is_complete(), true);
}

#[test]
fn enter_continues_with_an_empty_note() {
    let (tx_raw, mut rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
    let tx = AppEventSender::new(tx_raw);
    let mut view = FeedbackNoteView::new(FeedbackCategory::Other, tx);

    view.handle_key_event(KeyCode::Enter.into());

    let event = rx.try_recv().expect("conversation choice event");
    assert!(matches!(
        event,
        AppEvent::OpenFeedbackConversationChoice {
            category: FeedbackCategory::Other,
            note,
        } if note.is_empty()
    ));
}

#[test]
fn feedback_note_cancel_does_not_submit() {
    let (tx_raw, mut rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
    let mut view = FeedbackNoteView::new(FeedbackCategory::Bug, AppEventSender::new(tx_raw));
    view.textarea.insert_str("unfinished feedback");

    view.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert_eq!(view.is_complete(), true);
    assert!(rx.try_recv().is_err());
}
