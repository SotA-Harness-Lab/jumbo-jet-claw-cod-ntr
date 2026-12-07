// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `/feedback`: an issue report for jjcn's own repository.
//!
//! The model drafts the issue in a hidden read-only turn from the user's note, the
//! environment, the recent conversation and the log's warnings and errors. The program
//! checks the draft's headings and writes its own skeleton when the model cannot help.
//! The report is a Markdown file in `$CODEX_HOME/feedback/`: the title on the first
//! line, a blank line, then the body. Nothing is sent anywhere.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::LazyLock;

use codex_app_server_client::AppServerPath;
use codex_feedback::FeedbackSnapshot;
use codex_protocol::ThreadId;
use color_eyre::eyre::Result;
use color_eyre::eyre::WrapErr;
use ratatui::style::Stylize;
use ratatui::text::Line;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::App;
use super::thread_events::FeedbackThreadEvent;
use crate::AppServerTarget;
use crate::app_event::AppEvent;
use crate::app_event::FeedbackCategory;
use crate::app_server_session::AppServerSession;
use crate::app_server_session::ThreadSettingsOwner;
use crate::app_server_session::fs::AppServerFileSystem;
use crate::history_cell::PlainHistoryCell;
use crate::status::StatusAccountDisplay;
use crate::temporary_structured_request::TemporaryStructuredThreadOptions;
use crate::temporary_structured_request::TemporaryThreadKind;
use crate::temporary_structured_request::run_temporary_structured_turn;
use crate::temporary_structured_request::start_temporary_thread;
use crate::temporary_structured_request::unsubscribe_temporary_thread;
use crate::thread_transcript::RawReasoningVisibility;

/// The repository the report is written for, as `gh -R` takes it.
pub(crate) const ISSUE_REPOSITORY: &str = "SotA-Harness-Lab/jumbo-jet-claw-cod-ntr";
const FEEDBACK_DIR: &str = "feedback";
const MAX_LOG_LINES: usize = 60;
const MAX_LOG_LINE_CHARS: usize = 300;
/// GitHub refuses issue bodies over 65,536 characters; leave room for edits.
const MAX_BODY_CHARS: usize = 60_000;
const MAX_SLUG_CHARS: usize = 60;
const MAX_FALLBACK_TITLE_NOTE_CHARS: usize = 80;
const LOG_DETAILS_SUMMARY: &str = "Recent warnings and errors";

/// The kind of GitHub issue a feedback category becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IssueType {
    BugReport,
    FeatureRequest,
    Question,
}

impl IssueType {
    fn name(self) -> &'static str {
        match self {
            Self::BugReport => "bug report",
            Self::FeatureRequest => "feature request",
            Self::Question => "question",
        }
    }

    /// The level-two headings a draft must have, in order.
    fn required_headings(self) -> &'static [&'static str] {
        match self {
            Self::BugReport => &[
                "## Description",
                "## Steps to reproduce",
                "## Expected behavior",
                "## Actual behavior",
                "## Environment",
            ],
            Self::FeatureRequest => &["## Problem", "## Proposed solution"],
            Self::Question => &[],
        }
    }
}

impl FeedbackCategory {
    pub(crate) fn issue_type(self) -> IssueType {
        match self {
            Self::Bug | Self::BadResult | Self::SafetyCheck => IssueType::BugReport,
            Self::FeatureRequest => IssueType::FeatureRequest,
            Self::Other => IssueType::Question,
        }
    }

    /// The category's name in the report, which is always English.
    pub(crate) fn report_label(self) -> &'static str {
        match self {
            Self::Bug => "Bug",
            Self::BadResult => "Bad result",
            Self::SafetyCheck => "Safety check",
            Self::FeatureRequest => "Feature request",
            Self::Other => "Other",
        }
    }
}

/// Facts about the program and this computer, written into the report as a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct EnvironmentFacts {
    pub(super) version: String,
    pub(super) os: String,
    pub(super) architecture: String,
    pub(super) model: String,
    pub(super) reasoning_effort: Option<String>,
    pub(super) model_provider: String,
    pub(super) default_base_url: bool,
    pub(super) auth_mode: Option<&'static str>,
    pub(super) approval_policy: String,
    pub(super) permission_profile: Option<String>,
    pub(super) app_server: &'static str,
    pub(super) terminal: String,
    pub(super) proxy_variables: Vec<String>,
    /// Facts the model client recorded about its last request, such as an auth error.
    pub(super) last_request: Vec<(String, String)>,
}

/// Tags of the last model request that help with connection and sign-in problems.
const LAST_REQUEST_TAGS: &[&str] = &[
    "endpoint",
    "auth_header_attached",
    "auth_error",
    "auth_error_code",
];

impl EnvironmentFacts {
    pub(super) fn markdown_list(&self) -> String {
        let mut lines = vec![
            format!("- jjcn version: {}", self.version),
            format!("- OS: {} ({})", self.os, self.architecture),
            format!("- Model: {}", self.model),
            format!(
                "- Reasoning effort: {}",
                self.reasoning_effort.as_deref().unwrap_or("default")
            ),
            format!(
                "- Model provider: {} ({} base URL)",
                self.model_provider,
                if self.default_base_url {
                    "default"
                } else {
                    "custom"
                }
            ),
            format!(
                "- Sign-in: {}",
                self.auth_mode.unwrap_or("not signed in or unknown")
            ),
            format!("- Approval policy: {}", self.approval_policy),
            format!(
                "- Permission profile: {}",
                self.permission_profile.as_deref().unwrap_or("none")
            ),
            format!("- App server: {}", self.app_server),
            format!("- Terminal: {}", self.terminal),
        ];
        if !self.proxy_variables.is_empty() {
            lines.push(format!(
                "- Proxy variables set: {}",
                self.proxy_variables.join(", ")
            ));
        }
        for (key, value) in &self.last_request {
            lines.push(format!("- Last model request {key}: {value}"));
        }
        lines.join("\n")
    }
}

fn app_server_description(target: &AppServerTarget) -> &'static str {
    match target {
        AppServerTarget::Embedded => "in-process",
        AppServerTarget::LocalDaemon { .. } => "background server on this computer",
        AppServerTarget::Remote { .. } => "remote app server",
        AppServerTarget::Cloud => "cloud",
    }
}

fn auth_mode_description(account: Option<&StatusAccountDisplay>) -> Option<&'static str> {
    match account? {
        StatusAccountDisplay::ChatGpt { .. } => Some("ChatGPT"),
        StatusAccountDisplay::ApiKey => Some("API key"),
    }
}

fn last_request_facts(snapshot: &FeedbackSnapshot) -> Vec<(String, String)> {
    let tags = snapshot.tags();
    LAST_REQUEST_TAGS
        .iter()
        .filter_map(|key| {
            let value = tags.get(*key)?.trim_matches('"');
            (!value.is_empty()).then(|| ((*key).to_string(), redact(value)))
        })
        .collect()
}

/// A URL query parameter whose name says it carries a credential, and its value.
static QUERY_SECRET: LazyLock<regex_lite::Regex> = LazyLock::new(|| {
    match regex_lite::Regex::new(
        r"(?i)([?&][a-z0-9_.-]*(?:key|token|secret|password|signature|sig|auth|code)[a-z0-9_.-]*=)[^&\s#'<>]+",
    ) {
        Ok(regex) => regex,
        Err(error) => panic!("invalid query secret regex: {error}"),
    }
});

/// Removes bearer tokens, API keys, secret assignments and secret URL query values.
pub(super) fn redact(text: &str) -> String {
    let text = codex_secrets::redact_secrets(text.to_string());
    QUERY_SECRET
        .replace_all(&text, "${1}[REDACTED_SECRET]")
        .into_owned()
}

/// The last WARN and ERROR lines of the log ring, each redacted and cut short.
pub(super) fn warning_and_error_lines(log: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(log);
    let lines = text
        .lines()
        .filter(|line| {
            // The ring's lines read `<timestamp>  <LEVEL> <message>`.
            line.split_whitespace()
                .nth(1)
                .is_some_and(|level| level == "WARN" || level == "ERROR")
        })
        .collect::<Vec<_>>();
    lines[lines.len().saturating_sub(MAX_LOG_LINES)..]
        .iter()
        .map(|line| cut_chars(&redact(line), MAX_LOG_LINE_CHARS))
        .collect()
}

fn cut_chars(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((index, _)) => text[..index].to_string(),
        None => text.to_string(),
    }
}

/// A code fence longer than any run of backticks in `text`.
fn fence_for(text: &str) -> String {
    let longest = text.split(|ch| ch != '`').map(str::len).max().unwrap_or(0);
    "`".repeat(longest.max(2) + 1)
}

fn log_details(logs: &[String]) -> Option<String> {
    if logs.is_empty() {
        return None;
    }
    let text = logs.join("\n");
    let fence = fence_for(&text);
    Some(format!(
        "<details><summary>{LOG_DETAILS_SUMMARY}</summary>\n\n{fence}text\n{text}\n{fence}\n\n</details>"
    ))
}

pub(super) fn draft_prompt(
    category: FeedbackCategory,
    note: &str,
    environment: &str,
    conversation: &str,
    logs: &[String],
) -> String {
    let none = "(none)";
    let note = if note.trim().is_empty() { none } else { note };
    let conversation = if conversation.trim().is_empty() {
        none
    } else {
        conversation
    };
    let logs = if logs.is_empty() {
        none.to_string()
    } else {
        logs.join("\n")
    };
    format!(
        codex_prompt_texts::text!("tui/app/issue_report/draft_prompt.md"),
        issue_type = category.issue_type().name(),
        category = category.report_label(),
        note = note,
        environment = environment,
        conversation = conversation,
        logs = logs,
    )
}

pub(super) fn draft_output_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "title": { "type": "string", "minLength": 1 },
            "body": { "type": "string", "minLength": 1 },
        },
        "required": ["title", "body"],
        "additionalProperties": false,
    })
}

/// A report's title and Markdown body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IssueDraft {
    pub(super) title: String,
    pub(super) body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GeneratedDraft {
    title: String,
    body: String,
}

/// Accepts the model's draft only when it has a title and the headings its type requires.
pub(super) fn parse_draft(response: &str, issue_type: IssueType) -> Option<IssueDraft> {
    let draft = serde_json::from_str::<GeneratedDraft>(response).ok()?;
    let title = draft
        .title
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?
        .trim_end_matches('.')
        .trim_end()
        .to_string();
    let body = draft.body.trim().to_string();
    (!title.is_empty() && has_required_headings(&body, issue_type))
        .then_some(IssueDraft { title, body })
}

/// Whether `body` is non-empty and has the type's required headings in order.
pub(super) fn has_required_headings(body: &str, issue_type: IssueType) -> bool {
    if body.trim().is_empty() {
        return false;
    }
    let mut headings = body
        .lines()
        .map(str::trim_end)
        .filter(|line| line.starts_with("## "));
    issue_type
        .required_headings()
        .iter()
        .all(|required| headings.any(|heading| heading == *required))
}

fn to_fill_in(what: &str) -> String {
    format!("<To fill in: {what}>")
}

/// The report the program writes itself when the model gives no usable draft.
pub(super) fn fallback_draft(
    category: FeedbackCategory,
    note: &str,
    environment: &str,
    logs: &[String],
) -> IssueDraft {
    let note = note.trim();
    let first_line = note.lines().map(str::trim).find(|line| !line.is_empty());
    let summary = first_line.map_or_else(
        || to_fill_in("a one-sentence summary"),
        |line| {
            cut_chars(line, MAX_FALLBACK_TITLE_NOTE_CHARS)
                .trim_end()
                .to_string()
        },
    );
    let title = format!("{}: {summary}", category.report_label());
    let described = |what: &str| {
        if note.is_empty() {
            to_fill_in(what)
        } else {
            note.to_string()
        }
    };
    let mut sections = match category.issue_type() {
        IssueType::BugReport => vec![
            (
                "Description",
                described("what happens, where, and what still works"),
            ),
            (
                "Steps to reproduce",
                to_fill_in("the exact steps, as a numbered list"),
            ),
            ("Expected behavior", to_fill_in("what should happen")),
            (
                "Actual behavior",
                to_fill_in("what happens instead, with the exact error text in a code block"),
            ),
            ("Environment", environment.to_string()),
        ],
        IssueType::FeatureRequest => vec![
            (
                "Problem",
                described("what cannot be done now, and why it matters"),
            ),
            (
                "Proposed solution",
                to_fill_in("what should be possible, and how it would work"),
            ),
            ("Environment", environment.to_string()),
        ],
        IssueType::Question => vec![
            (
                "Description",
                described("what you are trying to do, what you tried, and the exact question"),
            ),
            ("Environment", environment.to_string()),
        ],
    }
    .into_iter()
    .map(|(heading, text)| format!("## {heading}\n\n{text}"))
    .collect::<Vec<_>>();
    sections.extend(log_details(logs));
    IssueDraft {
        title,
        body: sections.join("\n\n"),
    }
}

/// Puts the conversation into the body when the body stays within GitHub's limit; otherwise
/// returns it as the content of a file beside the report and names that file in the body.
pub(super) fn attach_conversation(
    body: &str,
    conversation: &str,
    conversation_file_name: &str,
) -> (String, Option<String>) {
    let inline = format!(
        "{body}\n\n<details><summary>Conversation</summary>\n\n{conversation}\n\n</details>"
    );
    if inline.chars().count() <= MAX_BODY_CHARS {
        (inline, None)
    } else {
        (
            format!(
                "{body}\n\nThe conversation is too long for the issue; it is attached as `{conversation_file_name}`."
            ),
            Some(conversation.to_string()),
        )
    }
}

/// The title in lowercase ASCII words joined by `-`, at most 60 characters.
pub(super) fn slug(title: &str) -> String {
    let mut slug = String::new();
    for word in title
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        let separator = usize::from(!slug.is_empty());
        if slug.len() + separator + word.len() > MAX_SLUG_CHARS {
            if slug.is_empty() {
                slug.push_str(&word[..MAX_SLUG_CHARS].to_ascii_lowercase());
            }
            break;
        }
        if separator == 1 {
            slug.push('-');
        }
        slug.push_str(&word.to_ascii_lowercase());
    }
    if slug.is_empty() {
        "issue".to_string()
    } else {
        slug
    }
}

/// The report's file name and the name of the conversation file beside it, the first pair
/// that `existing` holds neither of.
pub(super) fn report_file_names(
    timestamp: &str,
    title: &str,
    existing: &HashSet<String>,
) -> (String, String) {
    let base = format!("{timestamp}-{}", slug(title));
    (1..)
        .map(|number| {
            let stem = if number == 1 {
                base.clone()
            } else {
                format!("{base}-{number}")
            };
            (format!("{stem}.md"), format!("{stem}-conversation.md"))
        })
        .find(|(report, conversation)| {
            !existing.contains(report) && !existing.contains(conversation)
        })
        .unwrap_or_else(|| unreachable!("the numbered names never run out"))
}

/// Quotes `text` for a POSIX shell when it holds anything but plain path characters.
fn shell_quote(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "/._-+:@%~".contains(ch))
    {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// The command that opens the report as an issue on GitHub.
pub(super) fn gh_issue_command(path: &str) -> String {
    let path = shell_quote(path);
    format!(
        "gh issue create -R {ISSUE_REPOSITORY} --title \"$(head -n 1 {path})\" --body-file <(tail -n +3 {path})"
    )
}

/// A report on disk, as the history cell describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WrittenIssueReport {
    pub(crate) path: String,
    pub(crate) conversation_path: Option<String>,
    /// False when the program wrote the skeleton itself.
    pub(crate) drafted_by_model: bool,
}

pub(super) fn issue_report_cell(report: &WrittenIssueReport) -> PlainHistoryCell {
    let mut lines: Vec<Line<'static>> = vec![
        vec![
            "• ".dim(),
            tr!("Issue report written to {path}", path = report.path.clone()).into(),
        ]
        .into(),
    ];
    if let Some(path) = &report.conversation_path {
        lines.push(
            vec![
                "  ".into(),
                tr!("The conversation is in {path}", path = path.clone()).into(),
            ]
            .into(),
        );
    }
    if !report.drafted_by_model {
        lines.push(
            vec![
                "  ".into(),
                tr!(
                    "The model could not draft the report: fill in the sections in angle brackets."
                )
                .to_string()
                .into(),
            ]
            .into(),
        );
    }
    lines.push(
        vec![
            "  ".into(),
            tr!("Open it as an issue on GitHub:").to_string().dim(),
        ]
        .into(),
    );
    lines.push(vec!["  ".into(), gh_issue_command(&report.path).cyan()].into());
    PlainHistoryCell::new(lines)
}

/// Where the report goes: through the app server when it runs on this computer, else directly.
pub(super) enum ReportDestination {
    AppServer {
        fs: AppServerFileSystem,
        directory: AppServerPath,
    },
    Local {
        directory: PathBuf,
    },
}

impl ReportDestination {
    async fn prepare(&self) -> Result<HashSet<String>> {
        match self {
            Self::AppServer { fs, directory } => {
                fs.fs_create_directory_all_path(directory).await?;
                Ok(fs
                    .fs_read_directory_names(directory)
                    .await?
                    .into_iter()
                    .collect())
            }
            Self::Local { directory } => {
                tokio::fs::create_dir_all(directory).await?;
                let mut names = HashSet::new();
                let mut entries = tokio::fs::read_dir(directory).await?;
                while let Some(entry) = entries.next_entry().await? {
                    names.insert(entry.file_name().to_string_lossy().into_owned());
                }
                Ok(names)
            }
        }
    }

    async fn write(&self, name: &str, text: String) -> Result<String> {
        match self {
            Self::AppServer { fs, directory } => {
                let path = directory.join(name);
                fs.fs_write_file_path(&path, text.into_bytes()).await?;
                Ok(path.to_string())
            }
            Self::Local { directory } => {
                let path = directory.join(name);
                tokio::fs::write(&path, text).await?;
                Ok(path.display().to_string())
            }
        }
    }

    fn display(&self) -> String {
        match self {
            Self::AppServer { directory, .. } => directory.to_string(),
            Self::Local { directory } => directory.display().to_string(),
        }
    }
}

/// What the report is made from, gathered when the user submits it.
pub(super) struct IssueReportInputs {
    pub(super) category: FeedbackCategory,
    pub(super) note: String,
    pub(super) environment: EnvironmentFacts,
    pub(super) logs: Vec<String>,
    pub(super) history: String,
    /// The exported conversation when the user chose to attach it, or why it could not be.
    pub(super) conversation: Option<std::result::Result<String, String>>,
    pub(super) destination: ReportDestination,
}

impl IssueReportInputs {
    fn prompt(&self) -> String {
        draft_prompt(
            self.category,
            &self.note,
            &self.environment.markdown_list(),
            &self.history,
            &self.logs,
        )
    }

    /// Writes the model's draft, or the program's skeleton when there is none.
    async fn write(self, draft: Option<IssueDraft>) -> Result<WrittenIssueReport> {
        let drafted_by_model = draft.is_some();
        let IssueDraft { title, body } = draft.unwrap_or_else(|| {
            fallback_draft(
                self.category,
                &self.note,
                &self.environment.markdown_list(),
                &self.logs,
            )
        });
        let existing = self.destination.prepare().await.wrap_err_with(|| {
            tr!(
                "Could not create the feedback directory at {directory}",
                directory = self.destination.display()
            )
        })?;
        let timestamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string();
        let (report_name, conversation_name) = report_file_names(&timestamp, &title, &existing);
        let (body, conversation_file) = match &self.conversation {
            None => (body, None),
            Some(Ok(conversation)) => attach_conversation(&body, conversation, &conversation_name),
            Some(Err(error)) => (
                format!("{body}\n\nThe conversation could not be attached: {error}"),
                None,
            ),
        };
        let conversation_path = match conversation_file {
            Some(text) => Some(self.destination.write(&conversation_name, text).await?),
            None => None,
        };
        let path = self
            .destination
            .write(&report_name, format!("{title}\n\n{body}\n"))
            .await?;
        Ok(WrittenIssueReport {
            path,
            conversation_path,
            drafted_by_model,
        })
    }
}

/// How a report request ended.
#[derive(Debug)]
pub(crate) enum IssueReportOutcome {
    Written(WrittenIssueReport),
    Failed(String),
    Cancelled,
}

async fn write_report(
    inputs: IssueReportInputs,
    draft: Option<IssueDraft>,
    cancellation: &CancellationToken,
) -> IssueReportOutcome {
    if cancellation.is_cancelled() {
        return IssueReportOutcome::Cancelled;
    }
    match inputs.write(draft).await {
        Ok(report) => IssueReportOutcome::Written(report),
        Err(error) => IssueReportOutcome::Failed(format!("{error:#}")),
    }
}

/// The report being written; at most one at a time.
pub(super) struct IssueReportState {
    request_id: Uuid,
    origin_thread_id: Option<ThreadId>,
    cancellation: CancellationToken,
    /// Held until the hidden thread has started.
    inputs: Option<IssueReportInputs>,
}

#[cfg(test)]
impl IssueReportState {
    pub(super) fn for_test(request_id: Uuid, origin_thread_id: Option<ThreadId>) -> Self {
        Self {
            request_id,
            origin_thread_id,
            cancellation: CancellationToken::new(),
            inputs: None,
        }
    }
}

impl App {
    pub(super) async fn submit_feedback(
        &mut self,
        app_server: &mut AppServerSession,
        category: FeedbackCategory,
        note: String,
        include_conversation: bool,
    ) {
        if self.issue_report.is_some() {
            self.chat_widget
                .add_error_message(tr!("An issue report is already being written.").to_string());
            return;
        }

        let snapshot = self.feedback.snapshot();
        let environment = self.issue_environment_facts(&snapshot);
        let logs = warning_and_error_lines(snapshot.log_bytes());
        let history = super::recap::recap_history(&self.transcript_cells);
        let conversation = if include_conversation {
            Some(self.issue_report_conversation(app_server).await)
        } else {
            None
        };
        let destination = match app_server.codex_home_path(&self.config.codex_home) {
            Some(home) if !self.app_server_target.uses_remote_workspace() => {
                ReportDestination::AppServer {
                    fs: AppServerFileSystem {
                        request_handle: app_server.request_handle(),
                    },
                    directory: home.join(FEEDBACK_DIR),
                }
            }
            _ => ReportDestination::Local {
                directory: self.config.codex_home.join(FEEDBACK_DIR).to_path_buf(),
            },
        };
        let inputs = IssueReportInputs {
            category,
            note,
            environment,
            logs,
            history,
            conversation,
            destination,
        };

        let request_id = Uuid::new_v4();
        let cancellation = CancellationToken::new();
        self.chat_widget.show_issue_report_loading();
        let app_event_tx = self.app_event_tx.clone();
        let mut state = IssueReportState {
            request_id,
            origin_thread_id: self.chat_widget.thread_id(),
            cancellation: cancellation.clone(),
            inputs: None,
        };

        // Cloud conversations take their settings from the server, which runs no hidden turns.
        if app_server.thread_params_mode().settings_owner() == ThreadSettingsOwner::Server {
            tokio::spawn(async move {
                let outcome = write_report(inputs, /*draft*/ None, &cancellation).await;
                app_event_tx.send(AppEvent::IssueReportFinished {
                    request_id,
                    temporary_thread_id: None,
                    outcome,
                });
            });
            self.issue_report = Some(state);
            return;
        }

        let config = self.chat_widget.config_ref();
        let cwd = if app_server.uses_remote_workspace() {
            app_server
                .remote_cwd_override()
                .map(|cwd| cwd.to_string_lossy().into_owned())
                .unwrap_or_else(|| config.cwd.display().to_string())
        } else {
            config.cwd.display().to_string()
        };
        let options = TemporaryStructuredThreadOptions {
            kind: TemporaryThreadKind::IssueReport,
            model: self.chat_widget.current_model().to_string(),
            model_provider: config.model_provider_id.clone(),
            cwd,
            active_permission_profile: None,
        };
        let request_handle = app_server.request_handle();
        tokio::spawn(async move {
            let result = start_temporary_thread(&request_handle, options)
                .await
                .map(|started| started.thread.id)
                .map_err(|error| error.to_string());
            app_event_tx.send(AppEvent::IssueReportThreadStarted { request_id, result });
        });
        state.inputs = Some(inputs);
        self.issue_report = Some(state);
    }

    pub(super) fn handle_issue_report_thread_started(
        &mut self,
        app_server: &AppServerSession,
        request_id: Uuid,
        result: std::result::Result<String, String>,
    ) {
        let state = self
            .issue_report
            .as_mut()
            .filter(|state| state.request_id == request_id);
        let Some((inputs, cancellation)) = state.and_then(|state| {
            state
                .inputs
                .take()
                .map(|inputs| (inputs, state.cancellation.clone()))
        }) else {
            // The request was cancelled or replaced; release its hidden thread.
            if let Ok(temporary_thread_id) = result {
                let request_handle = app_server.request_handle();
                tokio::spawn(async move {
                    unsubscribe_temporary_thread(&request_handle, temporary_thread_id).await;
                });
            }
            return;
        };

        let app_event_tx = self.app_event_tx.clone();
        let temporary_thread_id = match result.and_then(|id| {
            ThreadId::from_string(&id)
                .map(|thread_id| (thread_id, id))
                .map_err(|error| error.to_string())
        }) {
            Ok(ids) => ids,
            Err(error) => {
                tracing::warn!(%error, "could not start the issue report draft");
                tokio::spawn(async move {
                    let outcome = write_report(inputs, /*draft*/ None, &cancellation).await;
                    app_event_tx.send(AppEvent::IssueReportFinished {
                        request_id,
                        temporary_thread_id: None,
                        outcome,
                    });
                });
                return;
            }
        };
        let (temporary_thread_id, temporary_thread_id_text) = temporary_thread_id;

        let (sender, receiver) = mpsc::unbounded_channel();
        self.threads.temporary_structured_requests.insert(
            temporary_thread_id,
            (TemporaryThreadKind::IssueReport, sender),
        );
        let request_handle = app_server.request_handle();
        let effort = self.chat_widget.current_reasoning_effort();
        tokio::spawn(async move {
            let issue_type = inputs.category.issue_type();
            let result = run_temporary_structured_turn(
                request_handle,
                TemporaryThreadKind::IssueReport,
                TemporaryThreadKind::IssueReport.turn_params(
                    temporary_thread_id_text,
                    inputs.prompt(),
                    draft_output_schema(),
                    effort,
                ),
                receiver,
                cancellation.clone(),
            )
            .await;
            let draft = match result {
                Ok(response) => {
                    let draft = parse_draft(&response, issue_type);
                    if draft.is_none() {
                        tracing::warn!("the issue report draft lacked its required headings");
                    }
                    draft
                }
                Err(error) => {
                    tracing::warn!(%error, "could not draft the issue report");
                    None
                }
            };
            let outcome = write_report(inputs, draft, &cancellation).await;
            app_event_tx.send(AppEvent::IssueReportFinished {
                request_id,
                temporary_thread_id: Some(temporary_thread_id),
                outcome,
            });
        });
    }

    pub(super) async fn handle_issue_report_finished(
        &mut self,
        request_id: Uuid,
        temporary_thread_id: Option<ThreadId>,
        outcome: IssueReportOutcome,
    ) {
        if let Some(temporary_thread_id) = temporary_thread_id {
            self.threads
                .temporary_structured_requests
                .remove(&temporary_thread_id);
        }
        if self
            .issue_report
            .as_ref()
            .is_none_or(|state| state.request_id != request_id)
        {
            return;
        }
        let Some(state) = self.issue_report.take() else {
            return;
        };
        self.chat_widget.clear_issue_report_loading();
        let result = match outcome {
            IssueReportOutcome::Written(report) => Ok(report),
            IssueReportOutcome::Failed(error) => Err(error),
            IssueReportOutcome::Cancelled => {
                self.chat_widget.add_info_message(
                    tr!("Issue report cancelled.").to_string(),
                    /*hint*/ None,
                );
                return;
            }
        };
        let event = FeedbackThreadEvent { result };
        if let Some(thread_id) = state.origin_thread_id {
            self.enqueue_thread_feedback_event(thread_id, event).await;
        } else {
            self.handle_feedback_thread_event(event);
        }
    }

    /// Stops the report being written; nothing is saved.
    pub(super) fn cancel_issue_report(&mut self) {
        let Some(state) = self.issue_report.take() else {
            return;
        };
        state.cancellation.cancel();
        self.chat_widget.clear_issue_report_loading();
        self.chat_widget.add_info_message(
            tr!("Issue report cancelled.").to_string(),
            /*hint*/ None,
        );
    }

    fn issue_environment_facts(&self, snapshot: &FeedbackSnapshot) -> EnvironmentFacts {
        let config = self.chat_widget.config_ref();
        let os = os_info::get();
        EnvironmentFacts {
            version: crate::version::CODEX_CLI_VERSION.to_string(),
            os: format!("{} {}", os.os_type(), os.version()),
            architecture: os
                .architecture()
                .unwrap_or(std::env::consts::ARCH)
                .to_string(),
            model: self.chat_widget.current_model().to_string(),
            reasoning_effort: self
                .chat_widget
                .current_reasoning_effort()
                .as_ref()
                .map(ToString::to_string),
            model_provider: if config.model_provider.name.is_empty() {
                config.model_provider_id.clone()
            } else {
                config.model_provider.name.clone()
            },
            default_base_url: config.model_provider.base_url.is_none(),
            auth_mode: auth_mode_description(self.chat_widget.status_account_display()),
            approval_policy: config.permissions.approval_policy.value().to_string(),
            permission_profile: config
                .permissions
                .active_permission_profile()
                .map(|profile| profile.id),
            app_server: app_server_description(&self.app_server_target),
            terminal: codex_terminal_detection::user_agent(),
            proxy_variables: snapshot
                .feedback_diagnostics()
                .diagnostics()
                .iter()
                .flat_map(|diagnostic| diagnostic.details.iter().cloned())
                .collect(),
            last_request: last_request_facts(snapshot),
        }
    }

    /// The conversation as `/export` renders it.
    async fn issue_report_conversation(
        &mut self,
        app_server: &mut AppServerSession,
    ) -> std::result::Result<String, String> {
        let thread_id = self
            .chat_widget
            .thread_id()
            .ok_or_else(|| "there is no active conversation".to_string())?;
        let visibility = if self.config.show_raw_agent_reasoning {
            RawReasoningVisibility::Visible
        } else {
            RawReasoningVisibility::Hidden
        };
        let cells = super::transcript_export::load_export_transcript(
            app_server,
            thread_id,
            visibility,
            Some(&self.config),
            self.transcript_cells.clone(),
        )
        .await?;
        super::transcript_export::render_markdown_transcript(&cells)
    }
}

#[cfg(test)]
#[path = "issue_report_tests.rs"]
mod tests;
