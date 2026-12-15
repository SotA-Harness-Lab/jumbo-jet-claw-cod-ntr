// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use codex_app_server_protocol::ToolRequestUserInputOption;
use pretty_assertions::assert_eq;

fn question(id: &str, header: &str, text: &str, options: &[&str]) -> ToolRequestUserInputQuestion {
    ToolRequestUserInputQuestion {
        id: id.to_string(),
        header: header.to_string(),
        question: text.to_string(),
        is_other: true,
        is_secret: false,
        options: (!options.is_empty()).then(|| {
            options
                .iter()
                .map(|label| ToolRequestUserInputOption {
                    label: (*label).to_string(),
                    description: String::new(),
                    preview: None,
                })
                .collect()
        }),
        multi_select: false,
    }
}

fn answered(response: &ToolRequestUserInputResponse, id: &str) -> Vec<String> {
    response.answers[id].answers.clone()
}

#[test]
fn questions_render_with_numbered_options() {
    let questions = [
        question("q1", "Database", "Which one?", &["SQLite", "Postgres"]),
        question("q2", "", "What should the table be called?", &[]),
    ];
    assert_eq!(
        render(&questions),
        "**Database**: Which one?\n1. SQLite\n2. Postgres\n\nWhat should the table be called?\n"
    );
}

#[test]
fn a_number_or_a_label_selects_the_option() {
    let questions = [question(
        "q1",
        "Database",
        "Which one?",
        &["SQLite", "Postgres"],
    )];
    assert_eq!(answered(&answers(&questions, "2"), "q1"), vec!["Postgres"]);
    assert_eq!(answered(&answers(&questions, " 1. "), "q1"), vec!["SQLite"]);
    assert_eq!(
        answered(&answers(&questions, "postgres"), "q1"),
        vec!["Postgres"]
    );
    // Out of range and free text stay the user's words.
    assert_eq!(answered(&answers(&questions, "3"), "q1"), vec!["3"]);
    assert_eq!(
        answered(&answers(&questions, "Neither, use a flat file"), "q1"),
        vec!["Neither, use a flat file"]
    );
}

#[test]
fn a_question_with_several_choices_takes_a_list() {
    let mut several = question(
        "q1",
        "Features",
        "Which ones?",
        &["Auth", "Search", "Export"],
    );
    several.multi_select = true;
    let questions = [several];
    assert_eq!(
        render(&questions),
        "**Features**: Which ones? (one or more, separated by commas)\n1. Auth\n2. Search\n3. Export\n"
    );
    assert_eq!(
        answered(&answers(&questions, "1, export"), "q1"),
        vec!["Auth", "Export"]
    );
    assert_eq!(answered(&answers(&questions, "2"), "q1"), vec!["Search"]);
    // A list that names something else stays the user's words.
    assert_eq!(
        answered(&answers(&questions, "Auth, and more"), "q1"),
        vec!["Auth, and more"]
    );
}

#[test]
fn several_questions_take_one_line_each() {
    let questions = [
        question("q1", "Database", "Which one?", &["SQLite", "Postgres"]),
        question("q2", "Name", "Table name?", &[]),
    ];
    let response = answers(&questions, "1\n\nusers\nand an index on email");
    assert_eq!(answered(&response, "q1"), vec!["SQLite"]);
    assert_eq!(
        answered(&response, "q2"),
        vec!["users\nand an index on email"]
    );

    // Too few lines: the whole reply answers every question.
    let response = answers(&questions, "SQLite, call it users");
    assert_eq!(answered(&response, "q1"), vec!["SQLite, call it users"]);
    assert_eq!(answered(&response, "q2"), vec!["SQLite, call it users"]);
}
