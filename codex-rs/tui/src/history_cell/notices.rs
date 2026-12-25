// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: made the interface translatable; progress line of the issue report

//! Informational, warning, update, and policy notice history cells.

use super::*;
use crate::style::accent_color;
use crate::terminal_hyperlinks::LineWrapPolicy;
use crate::terminal_hyperlinks::remap_source_wrapped_line;
use crate::wrapping::adaptive_wrap_line_to_width;
use codex_utils_cli::sanitize_terminal_text;

#[cfg_attr(not(test), allow(dead_code))]
fn recap_heading() -> &'static str {
    tr!("Conversation recap")
}

#[cfg_attr(debug_assertions, allow(dead_code))]
#[derive(Debug)]
pub(crate) struct UpdateAvailableHistoryCell {
    latest_version: String,
    update_action: Option<UpdateAction>,
}

#[cfg_attr(debug_assertions, allow(dead_code))]
impl UpdateAvailableHistoryCell {
    pub(crate) fn new(latest_version: String, update_action: Option<UpdateAction>) -> Self {
        Self {
            latest_version,
            update_action,
        }
    }
}

impl HistoryCell for UpdateAvailableHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        use ratatui_macros::line;
        use ratatui_macros::text;
        let update_instruction = if let Some(update_action) = self.update_action {
            line![
                tr!("Run "),
                update_action.command_str().fg(accent_color()),
                tr!(" to update.")
            ]
        } else {
            line![
                tr!("See "),
                "https://github.com/lutianyu2001/claw-cod-ntr"
                    .fg(accent_color())
                    .underlined(),
                tr!(" for installation options.")
            ]
        };

        let content = text![
            line![
                "✨\u{200A}".bold().fg(accent_color()),
                tr!("Update available!").bold().fg(accent_color()),
                " ",
                format!("{CODEX_CLI_VERSION} -> {}", self.latest_version).bold(),
            ],
            update_instruction,
            "",
            tr!("See full release notes:"),
            "https://github.com/lutianyu2001/claw-cod-ntr/releases/latest"
                .fg(accent_color())
                .underlined(),
        ];

        let inner_width = content
            .width()
            .min(usize::from(width.saturating_sub(4)))
            .max(1);
        let lines = adaptive_wrap_lines(content.lines, RtOptions::new(inner_width));
        with_border_with_inner_width(lines, inner_width)
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        let update_instruction = if let Some(update_action) = self.update_action {
            format!(
                "{}{}{}",
                tr!("Run "),
                update_action.command_str(),
                tr!(" to update.")
            )
        } else {
            tr!("See https://github.com/lutianyu2001/claw-cod-ntr for installation options.")
                .to_string()
        };
        vec![
            Line::from(tr!("Update available!")),
            Line::from(format!("{CODEX_CLI_VERSION} -> {}", self.latest_version)),
            Line::from(update_instruction),
            Line::from(""),
            Line::from(tr!("See full release notes:")),
            Line::from("https://github.com/lutianyu2001/claw-cod-ntr/releases/latest"),
        ]
    }

    fn display_hyperlink_lines(&self, width: u16) -> Vec<HyperlinkLine> {
        crate::terminal_hyperlinks::annotate_web_urls(self.display_lines(width))
    }

    fn transcript_hyperlink_lines(&self, width: u16) -> Vec<HyperlinkLine> {
        self.display_hyperlink_lines(width)
    }
}
pub(crate) fn new_warning_event(message: String) -> WarningHistoryCell {
    let style = crate::style::status_style(crate::style::StatusTone::Attention);
    WarningHistoryCell {
        server_version_notice: false,
        visible_in_transcript: false,
        key: message.clone(),
        diagnostic: message.clone(),
        details: PrefixedWrappedHistoryCell::new(
            message.set_style(style),
            "⚠ ".set_style(style),
            "  ",
        ),
    }
}

pub(crate) fn new_visible_warning_event(message: String) -> WarningHistoryCell {
    WarningHistoryCell {
        visible_in_transcript: true,
        ..new_warning_event(message)
    }
}

pub(crate) fn new_server_version_warning(
    notice: crate::status::remote_connection::ServerVersionNotice,
) -> WarningHistoryCell {
    let key = notice.message.clone();
    let style = crate::style::status_style(crate::style::StatusTone::Attention);
    let mut lines = vec![Line::from(notice.message.set_style(style))];
    if notice.offer_update {
        lines.push(Line::from(
            tr!("Use /daemon to manage the local background server.").fg(accent_color()),
        ));
        lines.push(Line::from(
            tr!("Updating may interrupt active or queued work.").set_style(style),
        ));
    }
    WarningHistoryCell {
        server_version_notice: true,
        visible_in_transcript: false,
        key,
        diagnostic: lines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        details: PrefixedWrappedHistoryCell::new(Text::from(lines), "⚠ ".set_style(style), "  "),
    }
}

#[derive(Debug)]
pub(crate) struct SafetyAccessBlockCell {
    title: &'static str,
    pub(crate) explanation: Option<String>,
    body: &'static str,
    actions: Vec<(&'static str, &'static str)>,
}

const SAFETY_ACCESS_BLOCK_LEARN_MORE_URL: &str = "https://help.openai.com/en/articles/20001326";

pub(crate) fn new_safety_access_block_event() -> SafetyAccessBlockCell {
    SafetyAccessBlockCell {
        title: "This content can't be shown",
        explanation: Some(tr!("We take extra caution with requests involving biological research and applications that could pose safety risks.").into()),
        body: tr!("Eligible researchers can apply for Trusted Access."),
        actions: vec![
            (
                tr!("Trusted Access"),
                "https://chatgpt.com/r/b749fb02595e04c3007a54375f3f4374",
            ),
            (
                tr!("Learn more"),
                SAFETY_ACCESS_BLOCK_LEARN_MORE_URL,
            ),
        ],
    }
}

pub(crate) fn new_cyber_policy_error_event(
    notice: crate::daybreak::Notice,
) -> SafetyAccessBlockCell {
    use crate::daybreak::Notice;
    let (body, actions): (_, Vec<(&'static str, &'static str)>) = match notice {
        Notice::Apply => (
            tr!(
                "If you’re doing authorized security work, apply for Daybreak to get broader access."
            ),
            vec![
                (tr!("Learn more"), SAFETY_ACCESS_BLOCK_LEARN_MORE_URL),
                (
                    tr!("Apply for Daybreak"),
                    "https://chatgpt.com/admin/status-and-access",
                ),
            ],
        ),
        Notice::Disabled => (
            tr!(
                "Daybreak is currently off. If you’re doing authorized security work, turn it on and try your request again."
            ),
            vec![(tr!("Learn more"), SAFETY_ACCESS_BLOCK_LEARN_MORE_URL)],
        ),
        Notice::SwitchModel(_) => (
            tr!(
                "This model doesn’t support Daybreak Blue. You can switch models for authorized security work. Some limits still apply."
            ),
            vec![(tr!("Learn more"), SAFETY_ACCESS_BLOCK_LEARN_MORE_URL)],
        ),
        Notice::Astra => (
            tr!(
                "Daybreak isn’t available for Astra. Some cybersecurity requests may still be limited."
            ),
            vec![(
                tr!("Learn more"),
                "https://help.openai.com/en/articles/20001258-openai-daybreak-trusted-access-for-cyber-overview#reduced-refusals-behavior-by-model",
            )],
        ),
        Notice::Enabled => (
            tr!("Some cybersecurity requests are still limited, even when Daybreak is on."),
            vec![(tr!("Learn more"), SAFETY_ACCESS_BLOCK_LEARN_MORE_URL)],
        ),
    };
    SafetyAccessBlockCell {
        title: "This content can’t be shown",
        explanation: (notice == Notice::Apply)
            .then(|| tr!("We take extra care with some cybersecurity requests.").into()),
        body,
        actions,
    }
}

impl SafetyAccessBlockCell {
    fn message(&self) -> String {
        match &self.explanation {
            Some(explanation) => format!("{explanation} {}", self.body),
            None => self.body.to_owned(),
        }
    }
}

impl HistoryCell for SafetyAccessBlockCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        visible_lines(self.display_hyperlink_lines(width))
    }

    fn display_hyperlink_lines(&self, width: u16) -> Vec<HyperlinkLine> {
        let mut lines = vec![HyperlinkLine::new(
            vec![
                "ⓘ ".fg(accent_color()),
                crate::i18n::translate_in("history-notice-title", self.title).bold(),
            ]
            .into(),
        )];
        let body = Line::from(vec!["  ".into(), self.message().dim()]);
        let wrap_width = width.saturating_sub(2).max(1) as usize;
        let wrapped = adaptive_wrap_line(
            &body,
            RtOptions::new(wrap_width).subsequent_indent("  ".into()),
        );
        let mut wrapped_body = Vec::new();
        push_owned_lines(&wrapped, &mut wrapped_body);
        lines.extend(plain_hyperlink_lines(wrapped_body));

        for &(label, url) in &self.actions {
            let source = crate::terminal_hyperlinks::annotate_web_urls_in_line(
                vec![
                    format!("  {label}: ").dim(),
                    url.fg(accent_color()).underlined(),
                ]
                .into(),
            );
            let wrapped = crate::wrapping::word_wrap_line(
                &source.line,
                RtOptions::new(wrap_width).subsequent_indent("  ".into()),
            );
            let mut wrapped_links = Vec::new();
            push_owned_lines(&wrapped, &mut wrapped_links);
            lines.extend(crate::terminal_hyperlinks::remap_wrapped_line(
                &source,
                wrapped_links,
            ));
        }
        lines
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::from(crate::i18n::translate_in(
                "history-notice-title",
                self.title,
            )),
            Line::from(self.message()),
        ];
        lines.extend(
            self.actions
                .iter()
                .map(|(label, target)| Line::from(format!("{label}: {target}"))),
        );
        lines
    }

    fn transcript_hyperlink_lines(&self, width: u16) -> Vec<HyperlinkLine> {
        self.display_hyperlink_lines(width)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct DeprecationNoticeCell {
    summary: String,
    details: Option<String>,
}

pub(crate) fn new_deprecation_notice(
    summary: String,
    details: Option<String>,
) -> DeprecationNoticeCell {
    DeprecationNoticeCell { summary, details }
}

impl HistoryCell for DeprecationNoticeCell {
    fn warning_entries(&self) -> Vec<WarningEntry> {
        vec![WarningEntry {
            id: WarningId::Message(self.summary.clone()),
            source: tr!("Deprecation").into(),
            details: self
                .raw_lines()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        }]
    }

    fn live_raw_lines(&self) -> Vec<Line<'static>> {
        Vec::new()
    }

    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        Vec::new()
    }

    fn warning_keys(&self) -> Vec<WarningKey<'_>> {
        vec![WarningKey::Message(&self.summary)]
    }

    fn transcript_lines(&self, width: u16) -> Vec<Line<'static>> {
        let mut lines: Vec<Line<'static>> = Vec::new();
        lines.push(vec!["⚠ ".red().bold(), self.summary.clone().red()].into());

        let wrap_width = width.saturating_sub(4).max(1) as usize;

        if let Some(details) = &self.details {
            let detail_line = Line::from(details.clone().dim());
            let wrapped = adaptive_wrap_line(&detail_line, RtOptions::new(wrap_width));
            push_owned_lines(&wrapped, &mut lines);
        }

        lines
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        let mut lines = vec![Line::from(self.summary.clone())];
        if let Some(details) = &self.details {
            lines.extend(raw_lines_from_source(details));
        }
        lines
    }
}
pub(crate) fn new_info_event(message: String, hint: Option<String>) -> PlainHistoryCell {
    let mut line = vec!["• ".dim(), message.into()];
    if let Some(hint) = hint {
        line.push(" ".into());
        line.push(hint.dark_gray());
    }
    let lines: Vec<Line<'static>> = vec![line.into()];
    PlainHistoryCell { lines }
}

#[derive(Debug)]
pub(crate) struct InterruptionNotice(pub(crate) Option<String>);

impl HistoryCell for InterruptionNotice {
    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        vec![
            Line::from(tr!("■ Conversation interrupted"))
                .style(crate::style::secondary_text_style()),
        ]
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        plain_lines(self.display_lines(/*width*/ u16::MAX))
    }
}

pub(crate) fn new_error_event(message: String) -> PlainHistoryCell {
    let message = sanitize_terminal_text(message.into());
    let lines = prefix_lines(Text::from(message).lines, "■ ".into(), "".into())
        .into_iter()
        .map(Line::red)
        .collect();
    PlainHistoryCell { lines }
}

#[derive(Debug)]
pub(crate) struct ThreadRecapLoadingCell {
    start_time: Instant,
    animations_enabled: bool,
}

impl ThreadRecapLoadingCell {
    pub(crate) fn new(animations_enabled: bool) -> Self {
        Self {
            start_time: Instant::now(),
            animations_enabled,
        }
    }
}

impl HistoryCell for ThreadRecapLoadingCell {
    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        vec![
            vec![
                activity_indicator(
                    Some(self.start_time),
                    MotionMode::from_animations_enabled(self.animations_enabled),
                    ReducedMotionIndicator::StaticBullet,
                )
                .unwrap_or_else(|| "•".dim()),
                " ".into(),
                tr!("Generating conversation recap").bold(),
                "…".dim(),
            ]
            .into(),
        ]
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        vec![Line::from(tr!("Generating conversation recap..."))]
    }

    fn transcript_animation_tick(&self) -> Option<u64> {
        if !self.animations_enabled {
            return None;
        }

        Some((self.start_time.elapsed().as_millis() / 50) as u64)
    }
}

/// Progress line while `/feedback` drafts and writes its issue report.
#[derive(Debug)]
pub(crate) struct IssueReportLoadingCell {
    start_time: Instant,
    animations_enabled: bool,
}

impl IssueReportLoadingCell {
    pub(crate) fn new(animations_enabled: bool) -> Self {
        Self {
            start_time: Instant::now(),
            animations_enabled,
        }
    }
}

impl HistoryCell for IssueReportLoadingCell {
    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        vec![
            vec![
                activity_indicator(
                    Some(self.start_time),
                    MotionMode::from_animations_enabled(self.animations_enabled),
                    ReducedMotionIndicator::StaticBullet,
                )
                .unwrap_or_else(|| "•".dim()),
                " ".into(),
                tr!("Writing the issue report").bold(),
                "…".dim(),
                " ".into(),
                tr!("(esc to cancel)").dim(),
            ]
            .into(),
        ]
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        vec![Line::from(tr!("Writing the issue report..."))]
    }

    fn transcript_animation_tick(&self) -> Option<u64> {
        if !self.animations_enabled {
            return None;
        }

        Some((self.start_time.elapsed().as_millis() / 50) as u64)
    }
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug)]
pub(crate) struct ThreadRecapHistoryCell {
    recap: String,
    next_action: Option<String>,
}

#[cfg_attr(not(test), allow(dead_code))]
impl ThreadRecapHistoryCell {
    pub(crate) fn new(recap: String) -> Self {
        Self {
            recap,
            next_action: None,
        }
    }

    pub(crate) fn with_next_action(mut self, next_action: Option<String>) -> Self {
        self.next_action = next_action;
        self
    }
}

impl HistoryCell for ThreadRecapHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        visible_lines(self.display_hyperlink_lines(width))
    }

    fn display_hyperlink_lines(&self, width: u16) -> Vec<HyperlinkLine> {
        if width == 0 {
            return Vec::new();
        }

        let wrap_width = usize::from(width.saturating_sub(/*rhs*/ 2).max(/*other*/ 1));
        let mut body = raw_lines_from_source(&self.recap);
        if let Some(action) = &self.next_action {
            body.extend(prefix_lines(
                raw_lines_from_source(action),
                tr!("Next: ").bold().fg(accent_color()),
                "".into(),
            ));
        }
        let mut body = body.into_iter().map(Line::italic).collect::<Vec<_>>();
        let prefix = Line::from(vec!["  ".into(), "↳ ".dim(), tr!("Recap: ").bold()]).italic();
        let mut options = if wrap_width <= prefix.width() {
            // Keep the text readable when the terminal cannot fit the hanging indent.
            body.insert(
                /*index*/ 0,
                Line::from(vec!["↳ ".dim(), tr!("Recap:").bold()]).italic(),
            );
            RtOptions::new(wrap_width)
        } else {
            RtOptions::new(wrap_width)
                .subsequent_indent(" ".repeat(prefix.width()).into())
                .initial_indent(prefix)
        };
        let mut lines = Vec::new();
        for line in body {
            let line = HyperlinkLine::new(line);
            let mut wrapped = remap_source_wrapped_line(
                &line,
                adaptive_wrap_line_to_width(&line.line, options.clone()),
            );
            for source in wrapped.iter_mut().filter_map(|line| line.source.as_mut()) {
                source.wrap_policy = LineWrapPolicy::UrlAware;
                source.continuation_indent = options.subsequent_indent.clone();
                source.right_reserve = 2;
            }
            lines.extend(wrapped);
            options.initial_indent = options.subsequent_indent.clone();
        }
        for line in &mut lines {
            let style = line.line.style.dim();
            *line = std::mem::take(line).style(style);
        }
        lines
    }

    fn transcript_hyperlink_lines(&self, width: u16) -> Vec<HyperlinkLine> {
        self.display_hyperlink_lines(width)
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        let mut lines = vec![Line::from(recap_heading())];
        lines.extend(raw_lines_from_source(&self.recap));
        if let Some(action) = &self.next_action {
            lines.extend(raw_lines_from_source(&tr!(
                "Next: {action}",
                action = action.as_str()
            )));
        }
        lines
    }
}
