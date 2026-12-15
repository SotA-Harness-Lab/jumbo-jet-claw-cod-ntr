// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `AskUserQuestion` tool: description, the checks on its questions, their
//! translation to Codex's `request_user_input` and the result text built from its answers.

use std::collections::HashSet;

use serde_json::Value;
use serde_json::json;

pub const QUESTIONS_PARAM_DESCRIPTION: &str = "Questions to ask the user (1-4 questions)";
pub const QUESTION_PARAM_DESCRIPTION: &str = codex_prompt_texts::text!(
    "claude-compat/tools/ask_user_question/question_param_description.md"
);
pub const HEADER_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/ask_user_question/header_param_description.md");
pub const OPTIONS_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/ask_user_question/options_param_description.md");
pub const LABEL_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/ask_user_question/label_param_description.md");
pub const OPTION_DESCRIPTION_PARAM_DESCRIPTION: &str = codex_prompt_texts::text!(
    "claude-compat/tools/ask_user_question/option_description_param_description.md"
);
pub const MULTI_SELECT_PARAM_DESCRIPTION: &str = codex_prompt_texts::text!(
    "claude-compat/tools/ask_user_question/multi_select_param_description.md"
);
pub const PREVIEW_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/ask_user_question/preview_param_description.md");

/// What Codex's answer list marks as the user's own words.
const USER_NOTE_PREFIX: &str = "user_note: ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
    /// What the question panel shows while the option is highlighted.
    pub preview: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub question: String,
    pub header: String,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
}

/// One answered question, as Claude Code reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub question: String,
    /// The chosen labels (joined by `, ` for several), or the user's own text.
    pub answer: String,
    /// The preview of the chosen option, when it has one.
    pub preview: Option<String>,
    /// What the user wrote beside a chosen option.
    pub notes: Option<String>,
}

/// The tool description, after Claude Code's (without its note on plan mode, which Codex does
/// not have), with its notes on previews as the question panel shows them.
pub fn description() -> String {
    let mut description =
        codex_prompt_texts::text!("claude-compat/tools/ask_user_question/description.md")
            .to_string();
    description.push_str(PREVIEW_FEATURE_DESCRIPTION);
    description
}

const PREVIEW_FEATURE_DESCRIPTION: &str = codex_prompt_texts::text!(
    "claude-compat/tools/ask_user_question/preview_feature_description.md"
);

/// Claude Code's checks beyond the types: 1 to 4 questions of 2 to 4 options, question texts
/// unique and option labels unique within a question.
pub fn validate(questions: &[Question]) -> Result<(), String> {
    if questions.is_empty() || questions.len() > 4 {
        return Err("questions: must contain between 1 and 4 questions".to_string());
    }
    for question in questions {
        if question.options.len() < 2 || question.options.len() > 4 {
            return Err(format!(
                "questions: \"{}\" must have between 2 and 4 options",
                question.question
            ));
        }
    }
    let mut texts = HashSet::new();
    let unique = questions.iter().all(|question| {
        let mut labels = HashSet::new();
        texts.insert(question.question.as_str())
            && question
                .options
                .iter()
                .all(|option| labels.insert(option.label.as_str()))
    });
    if !unique {
        return Err(
            "Question texts must be unique, option labels must be unique within each question"
                .to_string(),
        );
    }
    Ok(())
}

/// The id of the `request_user_input` question standing for the question at `index`.
pub fn question_id(index: usize) -> String {
    format!("question_{}", index + 1)
}

/// The `request_user_input` arguments for the questions. A question that takes several
/// choices shows no previews, as in Claude Code.
pub fn request_user_input_arguments(questions: &[Question]) -> Value {
    let questions = questions
        .iter()
        .enumerate()
        .map(|(index, question)| {
            let options = question
                .options
                .iter()
                .map(|option| {
                    let mut value =
                        json!({ "label": option.label, "description": option.description });
                    if let Some(preview) =
                        option.preview.as_ref().filter(|_| !question.multi_select)
                    {
                        value["preview"] = Value::String(preview.clone());
                    }
                    value
                })
                .collect::<Vec<_>>();
            let mut value = json!({
                "id": question_id(index),
                "header": question.header,
                "question": question.question,
                "options": options,
            });
            if question.multi_select {
                value["multiSelect"] = Value::Bool(true);
            }
            value
        })
        .collect::<Vec<_>>();
    json!({ "questions": questions })
}

/// The answers in Codex's `request_user_input` response, question by question. A question
/// left without an answer is left out, as Claude Code leaves it out.
pub fn answers(questions: &[Question], response: &Value) -> Vec<Answer> {
    questions
        .iter()
        .enumerate()
        .filter_map(|(index, question)| {
            let given = response
                .get("answers")?
                .get(question_id(index))?
                .get("answers")?
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            let notes = given
                .iter()
                .filter_map(|answer| answer.strip_prefix(USER_NOTE_PREFIX))
                .map(str::trim)
                .filter(|note| !note.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            let notes = (!notes.is_empty()).then_some(notes);
            let labels = given
                .iter()
                .filter(|answer| {
                    question
                        .options
                        .iter()
                        .any(|option| option.label == **answer)
                })
                .copied()
                .collect::<Vec<_>>();
            // Claude Code reports the preview of the option whose label is the whole answer.
            let preview = match labels.as_slice() {
                [label] => question
                    .options
                    .iter()
                    .find(|option| option.label == *label)
                    .and_then(|option| option.preview.clone()),
                _ => None,
            };
            let (answer, notes) = if !labels.is_empty() {
                (labels.join(", "), notes)
            } else if let Some(notes) = notes {
                (notes, None)
            } else {
                let other = given
                    .iter()
                    .filter(|answer| !answer.starts_with(USER_NOTE_PREFIX))
                    .copied()
                    .collect::<Vec<_>>();
                if other.is_empty() {
                    return None;
                }
                (other.join(", "), None)
            };
            Some(Answer {
                question: question.question.clone(),
                answer,
                preview,
                notes,
            })
        })
        .collect()
}

/// The text the model receives, as Claude Code writes it.
pub fn result_text(answers: &[Answer]) -> String {
    let answers = answers
        .iter()
        .map(|answer| {
            let mut text = format!("\"{}\"=\"{}\"", answer.question, answer.answer);
            if let Some(preview) = &answer.preview {
                text.push_str(&format!(" selected preview:\n{preview}"));
            }
            if let Some(notes) = &answer.notes {
                text.push_str(&format!(" user notes: {notes}"));
            }
            text
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "User has answered your questions: {answers}. You can now continue with the user's answers in mind."
    )
}

/// The answers as Claude Code reports them to hooks: question text to answer.
pub fn answers_json(answers: &[Answer]) -> Value {
    Value::Object(
        answers
            .iter()
            .map(|answer| {
                (
                    answer.question.clone(),
                    Value::String(answer.answer.clone()),
                )
            })
            .collect(),
    )
}

/// Claude Code's `annotations`: the selected preview and the notes of each answer that has
/// either, keyed by question text; `None` when no answer has one.
pub fn annotations_json(answers: &[Answer]) -> Option<Value> {
    let annotations = answers
        .iter()
        .filter(|answer| answer.preview.is_some() || answer.notes.is_some())
        .map(|answer| {
            let mut annotation = serde_json::Map::new();
            if let Some(preview) = &answer.preview {
                annotation.insert("preview".to_string(), Value::String(preview.clone()));
            }
            if let Some(notes) = &answer.notes {
                annotation.insert("notes".to_string(), Value::String(notes.clone()));
            }
            (answer.question.clone(), Value::Object(annotation))
        })
        .collect::<serde_json::Map<_, _>>();
    (!annotations.is_empty()).then_some(Value::Object(annotations))
}

#[cfg(test)]
#[path = "ask_user_question_tests.rs"]
mod tests;
