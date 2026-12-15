// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Questions the agent asks the user in the middle of a turn. ACP has no request for them
//! that clients implement, so the questions are shown as agent text, the prompt ends, and
//! the user's next prompt is read as the answers.

use codex_app_server_protocol::ToolRequestUserInputAnswer;
use codex_app_server_protocol::ToolRequestUserInputQuestion;
use codex_app_server_protocol::ToolRequestUserInputResponse;
use std::collections::HashMap;

/// The questions as Markdown for the user: each with its header, text and numbered options, and
/// a question that takes several choices says so.
pub(crate) fn render(questions: &[ToolRequestUserInputQuestion]) -> String {
    let mut out = String::new();
    for question in questions {
        if !out.is_empty() {
            out.push('\n');
        }
        if question.header.is_empty() {
            out.push_str(&question.question);
        } else {
            out.push_str(&format!("**{}**: {}", question.header, question.question));
        }
        if question.multi_select {
            out.push_str(" (one or more, separated by commas)");
        }
        out.push('\n');
        for (index, option) in question.options.iter().flatten().enumerate() {
            let number = index + 1;
            if option.description.is_empty() {
                out.push_str(&format!("{number}. {}\n", option.label));
            } else {
                out.push_str(&format!(
                    "{number}. {} ({})\n",
                    option.label, option.description
                ));
            }
        }
    }
    out
}

/// One answer: an option's number or its label (case ignored) stands for the option, and
/// anything else is the user's own words. For a question that takes several choices, a list
/// separated by commas that names only options stands for those options.
fn answer(question: &ToolRequestUserInputQuestion, text: &str) -> Vec<String> {
    let text = text.trim();
    if question.multi_select && text.contains(',') {
        let labels = text
            .split(',')
            .map(|part| option_label(question, part.trim()))
            .collect::<Option<Vec<_>>>();
        if let Some(labels) = labels {
            return labels;
        }
    }
    vec![option_label(question, text).unwrap_or_else(|| text.to_string())]
}

/// The label of the option `text` names by its number or its label (case ignored).
fn option_label(question: &ToolRequestUserInputQuestion, text: &str) -> Option<String> {
    let options = question.options.as_deref().unwrap_or_default();
    let by_number = text
        .trim_end_matches('.')
        .parse::<usize>()
        .ok()
        .and_then(|number| number.checked_sub(1))
        .and_then(|index| options.get(index));
    let by_label = options
        .iter()
        .find(|option| option.label.eq_ignore_ascii_case(text));
    by_number.or(by_label).map(|option| option.label.clone())
}

/// Reads the user's reply as answers. One question takes the whole reply. Several questions
/// take one non-empty line each, in order; when the reply has fewer lines than questions, the
/// whole reply answers each of them, so nothing the user wrote is dropped.
pub(crate) fn answers(
    questions: &[ToolRequestUserInputQuestion],
    reply: &str,
) -> ToolRequestUserInputResponse {
    let lines: Vec<&str> = reply
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let per_line = questions.len() > 1 && lines.len() >= questions.len();
    let last = questions.len().saturating_sub(1);
    let answers = questions
        .iter()
        .enumerate()
        .map(|(index, question)| {
            let text = if !per_line {
                reply.to_string()
            } else if index == last {
                // The last question takes every remaining line.
                lines[index..].join("\n")
            } else {
                lines[index].to_string()
            };
            (
                question.id.clone(),
                ToolRequestUserInputAnswer {
                    answers: answer(question, &text),
                },
            )
        })
        .collect::<HashMap<_, _>>();
    ToolRequestUserInputResponse { answers }
}

#[cfg(test)]
#[path = "questions_tests.rs"]
mod tests;
