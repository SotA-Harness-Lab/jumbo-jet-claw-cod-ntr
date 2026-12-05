// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::history_cell::HistoryCell;
use pretty_assertions::assert_eq;

fn facts() -> EnvironmentFacts {
    EnvironmentFacts {
        version: "0.1.0".to_string(),
        os: "Ubuntu 24.04".to_string(),
        architecture: "x86_64".to_string(),
        model: "gpt-5.5".to_string(),
        reasoning_effort: Some("high".to_string()),
        model_provider: "OpenAI".to_string(),
        default_base_url: true,
        auth_mode: Some("API key"),
        approval_policy: "on-request".to_string(),
        permission_profile: Some(":workspace".to_string()),
        app_server: "in-process",
        terminal: "WezTerm/20240203".to_string(),
        proxy_variables: vec!["HTTPS_PROXY".to_string()],
        last_request: vec![("auth_error".to_string(), "401 Unauthorized".to_string())],
    }
}

fn cell_text(report: &WrittenIssueReport) -> String {
    issue_report_cell(report)
        .display_lines(/*width*/ 200)
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn categories_map_to_issue_types() {
    assert_eq!(
        [
            FeedbackCategory::Bug,
            FeedbackCategory::BadResult,
            FeedbackCategory::SafetyCheck,
            FeedbackCategory::FeatureRequest,
            FeedbackCategory::Other,
        ]
        .map(|category| (category.report_label(), category.issue_type())),
        [
            ("Bug", IssueType::BugReport),
            ("Bad result", IssueType::BugReport),
            ("Safety check", IssueType::BugReport),
            ("Feature request", IssueType::FeatureRequest),
            ("Other", IssueType::Question),
        ]
    );
}

#[test]
fn slug_keeps_lowercase_ascii_words_within_sixty_characters() {
    assert_eq!(
        slug("Esc in `/resume` picker leaves the TUI frozen on Linux"),
        "esc-in-resume-picker-leaves-the-tui-frozen-on-linux"
    );
    assert_eq!(slug("Überprüfung — 日本語 only"), "berpr-fung-only");
    assert_eq!(slug("日本語"), "issue");
    let long = slug(
        "The status line shows the wrong model after switching profiles with the picker twice",
    );
    assert_eq!(
        long,
        "the-status-line-shows-the-wrong-model-after-switching"
    );
    assert!(long.len() <= MAX_SLUG_CHARS);
    assert_eq!(slug(&"x".repeat(80)), "x".repeat(MAX_SLUG_CHARS));
}

#[test]
fn file_names_take_a_numeric_suffix_when_taken() {
    let timestamp = "2026-12-04-101500";
    let title = "Startup hangs";
    let mut existing = HashSet::new();
    assert_eq!(
        report_file_names(timestamp, title, &existing),
        (
            "2026-12-04-101500-startup-hangs.md".to_string(),
            "2026-12-04-101500-startup-hangs-conversation.md".to_string(),
        )
    );

    existing.insert("2026-12-04-101500-startup-hangs.md".to_string());
    existing.insert("2026-12-04-101500-startup-hangs-2-conversation.md".to_string());
    assert_eq!(
        report_file_names(timestamp, title, &existing),
        (
            "2026-12-04-101500-startup-hangs-3.md".to_string(),
            "2026-12-04-101500-startup-hangs-3-conversation.md".to_string(),
        )
    );
}

#[test]
fn conversation_goes_inline_only_while_the_body_stays_within_the_limit() {
    let (body, beside) =
        attach_conversation("## Description\n\nHangs.", "# Codex conversation\n", "c.md");
    assert_eq!(
        body,
        "## Description\n\nHangs.\n\n<details><summary>Conversation</summary>\n\n# Codex conversation\n\n\n</details>"
    );
    assert_eq!(beside, None);

    let overhead = "x\n\n<details><summary>Conversation</summary>\n\n\n\n</details>"
        .chars()
        .count();
    let fits = "é".repeat(MAX_BODY_CHARS - overhead);
    let (body, beside) = attach_conversation("x", &fits, "c.md");
    assert_eq!(body.chars().count(), MAX_BODY_CHARS);
    assert_eq!(beside, None);

    let too_long = format!("{fits}é");
    let (body, beside) = attach_conversation("x", &too_long, "c.md");
    assert_eq!(
        body,
        "x\n\nThe conversation is too long for the issue; it is attached as `c.md`."
    );
    assert_eq!(beside, Some(too_long));
}

#[test]
fn heading_check_requires_each_types_sections_in_order() {
    let bug = "## Description\n\nHangs.\n\n## Steps to reproduce\n\n1. Run.\n\n## Expected behavior\n\nRuns.\n\n## Actual behavior\n\n```\nhang\n```\n\n## Environment\n\n- OS: Linux\n\n## Workaround\n\nNone known.";
    assert!(has_required_headings(bug, IssueType::BugReport));
    let missing = bug.replace("## Expected behavior", "## Expected");
    assert!(!has_required_headings(&missing, IssueType::BugReport));
    let reordered = "## Environment\n\n## Description\n\n## Steps to reproduce\n\n## Expected behavior\n\n## Actual behavior";
    assert!(!has_required_headings(reordered, IssueType::BugReport));

    assert!(has_required_headings(
        "## Problem\n\nNo HTML.\n\n## Proposed solution\n\nAdd it.",
        IssueType::FeatureRequest
    ));
    assert!(!has_required_headings(
        "## Problem\n\nNo HTML.",
        IssueType::FeatureRequest
    ));
    assert!(has_required_headings(
        "How do I resume?",
        IssueType::Question
    ));
    assert!(!has_required_headings("  \n", IssueType::Question));
}

#[test]
fn parse_draft_normalizes_the_title_and_rejects_incomplete_drafts() {
    let response = serde_json::json!({
        "title": "\nAllow exporting the conversation as HTML.\nsecond line",
        "body": "## Problem\n\nNo HTML.\n\n## Proposed solution\n\nAdd it.\n",
    })
    .to_string();
    assert_eq!(
        parse_draft(&response, IssueType::FeatureRequest),
        Some(IssueDraft {
            title: "Allow exporting the conversation as HTML".to_string(),
            body: "## Problem\n\nNo HTML.\n\n## Proposed solution\n\nAdd it.".to_string(),
        })
    );
    assert_eq!(parse_draft(&response, IssueType::BugReport), None);
    assert_eq!(parse_draft("not json", IssueType::Question), None);
    let blank_title = serde_json::json!({ "title": " . ", "body": "Why?" }).to_string();
    assert_eq!(parse_draft(&blank_title, IssueType::Question), None);
}

#[test]
fn fallback_draft_marks_every_section_it_cannot_fill() {
    let environment = facts().markdown_list();
    let logs = vec!["2026-12-04T10:15:00Z ERROR stream disconnected".to_string()];
    let note = "Startup hangs after the splash screen when the network is down and nothing else happens at all\nIt waits forever.";
    let draft = fallback_draft(FeedbackCategory::Bug, note, &environment, &logs);
    assert_eq!(
        draft.title,
        "Bug: Startup hangs after the splash screen when the network is down and nothing else"
    );
    assert_eq!(
        draft.body,
        format!(
            "## Description\n\n{note}\n\n## Steps to reproduce\n\n<To fill in: the exact steps, as a numbered list>\n\n## Expected behavior\n\n<To fill in: what should happen>\n\n## Actual behavior\n\n<To fill in: what happens instead, with the exact error text in a code block>\n\n## Environment\n\n{environment}\n\n<details><summary>Recent warnings and errors</summary>\n\n```text\n2026-12-04T10:15:00Z ERROR stream disconnected\n```\n\n</details>"
        )
    );
    assert!(has_required_headings(&draft.body, IssueType::BugReport));

    let feature = fallback_draft(FeedbackCategory::FeatureRequest, "", &environment, &[]);
    assert_eq!(
        feature.title,
        "Feature request: <To fill in: a one-sentence summary>"
    );
    assert_eq!(
        feature.body,
        format!(
            "## Problem\n\n<To fill in: what cannot be done now, and why it matters>\n\n## Proposed solution\n\n<To fill in: what should be possible, and how it would work>\n\n## Environment\n\n{environment}"
        )
    );
    assert!(has_required_headings(
        &feature.body,
        IssueType::FeatureRequest
    ));

    let question = fallback_draft(
        FeedbackCategory::Other,
        "How do I resume?",
        &environment,
        &[],
    );
    assert_eq!(question.title, "Other: How do I resume?");
    assert_eq!(
        question.body,
        format!("## Description\n\nHow do I resume?\n\n## Environment\n\n{environment}")
    );
}

#[test]
fn log_details_fence_outlasts_backticks_in_the_log() {
    let details = log_details(&["a ```` b".to_string()]).expect("details");
    assert!(details.contains("`````text\na ```` b\n`````"));
    assert_eq!(log_details(&[]), None);
}

#[test]
fn log_filter_keeps_the_last_warnings_and_errors_redacted_and_cut() {
    let mut log = String::new();
    for index in 0..70 {
        log.push_str(&format!(
            "2026-12-04T10:15:{index:02}Z  WARN warning {index}\n"
        ));
    }
    log.push_str("2026-12-04T10:16:00Z  INFO not kept\n");
    log.push_str("2026-12-04T10:16:01Z DEBUG not kept\n");
    log.push_str("a continuation line ERROR\n");
    log.push_str(
        "2026-12-04T10:16:02Z ERROR request failed: Authorization: Bearer abcdefghijklmnopqrstuvwxyz0123\n",
    );
    log.push_str(&format!("2026-12-04T10:16:03Z ERROR {}\n", "y".repeat(400)));

    let lines = warning_and_error_lines(log.as_bytes());

    assert_eq!(lines.len(), MAX_LOG_LINES);
    assert_eq!(lines[0], "2026-12-04T10:15:12Z  WARN warning 12");
    assert_eq!(
        lines[58],
        "2026-12-04T10:16:02Z ERROR request failed: Authorization: Bearer [REDACTED_SECRET]"
    );
    assert_eq!(lines[59].chars().count(), MAX_LOG_LINE_CHARS);
    assert!(lines.iter().all(|line| !line.contains("not kept")));
    assert!(lines.iter().all(|line| !line.starts_with("a continuation")));
}

#[test]
fn redact_removes_keys_tokens_and_secret_query_values() {
    assert_eq!(
        redact("key sk-abcdefghijklmnopqrstuvwxyz used"),
        "key [REDACTED_SECRET] used"
    );
    assert_eq!(
        redact("GET https://example.com/v1/models?key=AIzaSyA1b2C3&alt=json failed"),
        "GET https://example.com/v1/models?key=[REDACTED_SECRET]&alt=json failed"
    );
    assert_eq!(
        redact("https://example.com/cb?state=1&access_token=abc.def#x"),
        "https://example.com/cb?state=1&access_token=[REDACTED_SECRET]#x"
    );
    assert_eq!(
        redact("token=abcdefgh1234 in config"),
        "token=[REDACTED_SECRET] in config"
    );
    assert_eq!(
        redact("https://example.com/?page=2&q=rust"),
        "https://example.com/?page=2&q=rust"
    );
}

#[test]
fn environment_facts_are_a_markdown_list() {
    assert_eq!(
        facts().markdown_list(),
        "- jjcn version: 0.1.0\n\
         - OS: Ubuntu 24.04 (x86_64)\n\
         - Model: gpt-5.5\n\
         - Reasoning effort: high\n\
         - Model provider: OpenAI (default base URL)\n\
         - Sign-in: API key\n\
         - Approval policy: on-request\n\
         - Permission profile: :workspace\n\
         - App server: in-process\n\
         - Terminal: WezTerm/20240203\n\
         - Proxy variables set: HTTPS_PROXY\n\
         - Last model request auth_error: 401 Unauthorized"
    );
}

#[test]
fn draft_prompt_carries_the_note_and_the_sources() {
    let prompt = draft_prompt(
        FeedbackCategory::SafetyCheck,
        "It refused `git status`.",
        "- OS: Linux",
        "",
        &["ERROR denied".to_string()],
    );
    assert!(prompt.contains("as a bug report."));
    assert!(prompt.contains("under the category \"Safety check\""));
    assert!(prompt.contains("<note>\nIt refused `git status`.\n</note>"));
    assert!(prompt.contains("<environment>\n- OS: Linux\n</environment>"));
    assert!(prompt.contains("<conversation>\n(none)\n</conversation>"));
    assert!(prompt.contains("<log>\nERROR denied\n</log>"));
}

#[test]
fn gh_command_quotes_paths_that_need_it() {
    assert_eq!(
        gh_issue_command("/home/dev/.codex/feedback/a.md"),
        "gh issue create -R SotA-Harness-Lab/jumbo-jet-claw-cod-ntr --title \"$(head -n 1 /home/dev/.codex/feedback/a.md)\" --body-file <(tail -n +3 /home/dev/.codex/feedback/a.md)"
    );
    assert_eq!(
        gh_issue_command("/home/O'Neil/my reports/a.md"),
        "gh issue create -R SotA-Harness-Lab/jumbo-jet-claw-cod-ntr --title \"$(head -n 1 '/home/O'\\''Neil/my reports/a.md')\" --body-file <(tail -n +3 '/home/O'\\''Neil/my reports/a.md')"
    );
}

#[test]
fn issue_report_cell_drafted() {
    insta::assert_snapshot!(
        "issue_report_cell_drafted",
        cell_text(&WrittenIssueReport {
            path: "/home/dev/.codex/feedback/2026-12-04-101500-startup-hangs.md".to_string(),
            conversation_path: None,
            drafted_by_model: true,
        })
    );
}

#[test]
fn issue_report_cell_fallback() {
    insta::assert_snapshot!(
        "issue_report_cell_fallback",
        cell_text(&WrittenIssueReport {
            path: "/home/dev/.codex/feedback/2026-12-04-101500-bug-startup-hangs.md".to_string(),
            conversation_path: Some(
                "/home/dev/.codex/feedback/2026-12-04-101500-bug-startup-hangs-conversation.md"
                    .to_string()
            ),
            drafted_by_model: false,
        })
    );
}
