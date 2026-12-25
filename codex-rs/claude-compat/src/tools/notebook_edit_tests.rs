// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::ATTACHMENTS_IN_CODE_CELL_MESSAGE;
use super::NotebookEditInput;
use super::edit_notebook;

fn input(cell_id: Option<&str>, edit_mode: &str, cell_type: Option<&str>) -> NotebookEditInput {
    NotebookEditInput {
        notebook_path: "/w/n.ipynb".to_string(),
        cell_id: cell_id.map(str::to_string),
        new_source: "print(2)".to_string(),
        cell_type: cell_type.map(str::to_string),
        edit_mode: edit_mode.to_string(),
    }
}

fn notebook(minor: u64) -> String {
    let text = json!({
        "cells": [
            {"cell_type": "code", "execution_count": 3, "id": "a1", "metadata": {},
             "outputs": [{"output_type": "stream", "text": "1"}], "source": "print(1)"},
            {"cell_type": "markdown", "id": "b2", "metadata": {}, "source": "# Title"}
        ],
        "metadata": {"language_info": {"name": "julia"}},
        "nbformat": 4,
        "nbformat_minor": minor
    });
    serde_json::to_string_pretty(&text).expect("json")
}

fn cells(content: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(content).expect("json")["cells"]
        .as_array()
        .expect("cells")
        .clone()
}

#[test]
fn replace_clears_a_code_cell_s_outputs_and_keeps_its_id() {
    let edited = edit_notebook(&notebook(5), &input(Some("a1"), "replace", None), || {
        unreachable!("no new cell")
    })
    .expect("edited");
    let replaced = cells(&edited.content);
    assert_eq!(replaced[0]["source"], "print(2)");
    assert_eq!(replaced[0]["execution_count"], Value::Null);
    assert_eq!(replaced[0]["outputs"], json!([]));
    assert_eq!(edited.language, "julia");
    assert_eq!(
        edited.result_text("print(2)"),
        "Updated cell a1 with print(2)"
    );
    // Written as `JSON.stringify(notebook, null, 1)`, keys in their order.
    assert!(
        edited
            .content
            .starts_with("{\n \"cells\": [\n  {\n   \"cell_type\": \"code\",")
    );
}

#[test]
fn a_cell_changed_to_another_type_keeps_only_the_fields_of_that_type() {
    // A code cell turned into markdown loses its outputs and execution count.
    let edited = edit_notebook(
        &notebook(5),
        &input(Some("a1"), "replace", Some("markdown")),
        || unreachable!("no new cell"),
    )
    .expect("edited");
    assert_eq!(
        cells(&edited.content)[0],
        json!({"cell_type": "markdown", "id": "a1", "metadata": {}, "source": "print(2)"})
    );
    assert_eq!(edited.cell_type, "markdown");

    // A markdown cell turned into code gets both, empty.
    let edited = edit_notebook(
        &notebook(5),
        &input(Some("b2"), "replace", Some("code")),
        || unreachable!("no new cell"),
    )
    .expect("edited");
    assert_eq!(
        cells(&edited.content)[1],
        json!({"cell_type": "code", "id": "b2", "metadata": {}, "source": "print(2)",
               "execution_count": null, "outputs": []})
    );

    // Its own type named again changes nothing else.
    let edited = edit_notebook(
        &notebook(5),
        &input(Some("b2"), "replace", Some("markdown")),
        || unreachable!("no new cell"),
    )
    .expect("edited");
    assert_eq!(
        cells(&edited.content)[1],
        json!({"cell_type": "markdown", "id": "b2", "metadata": {}, "source": "print(2)"})
    );
}

#[test]
fn a_cell_with_attachments_is_not_turned_into_code() {
    let with_attachments = |attachments: Value| {
        json!({
            "cells": [{"cell_type": "markdown", "id": "b2", "metadata": {},
                       "attachments": attachments, "source": "![a](attachment:a.png)"}],
            "metadata": {},
            "nbformat": 4,
            "nbformat_minor": 5
        })
        .to_string()
    };
    let attached = with_attachments(json!({"a.png": {"image/png": "aGk="}}));
    assert_eq!(
        edit_notebook(
            &attached,
            &input(Some("b2"), "replace", Some("code")),
            || unreachable!("no new cell")
        ),
        Err(ATTACHMENTS_IN_CODE_CELL_MESSAGE.to_string())
    );
    // As markdown it is edited, its attachments kept.
    let edited = edit_notebook(&attached, &input(Some("b2"), "replace", None), || {
        unreachable!("no new cell")
    })
    .expect("edited");
    assert_eq!(
        cells(&edited.content)[0]["attachments"],
        json!({"a.png": {"image/png": "aGk="}})
    );
    assert_eq!(edited.cell_type, "markdown");
    // An empty set of attachments is dropped with the change.
    let edited = edit_notebook(
        &with_attachments(json!({})),
        &input(Some("b2"), "replace", Some("code")),
        || unreachable!("no new cell"),
    )
    .expect("edited");
    assert_eq!(
        cells(&edited.content)[0],
        json!({"cell_type": "code", "id": "b2", "metadata": {}, "source": "print(2)",
               "execution_count": null, "outputs": []})
    );
}

#[test]
fn insert_goes_after_the_cell_and_gets_an_id_in_format_4_5() {
    let edited = edit_notebook(
        &notebook(5),
        &input(Some("a1"), "insert", Some("markdown")),
        || "newid".to_string(),
    )
    .expect("edited");
    let inserted = cells(&edited.content);
    assert_eq!(inserted.len(), 3);
    assert_eq!(
        inserted[1],
        json!({"cell_type": "markdown", "id": "newid", "source": "print(2)", "metadata": {}})
    );
    assert_eq!(
        edited.result_text("print(2)"),
        "Inserted cell newid with print(2)"
    );

    // Older formats have no IDs; without a cell ID the cell goes first.
    let edited = edit_notebook(&notebook(4), &input(None, "insert", Some("code")), || {
        unreachable!("no IDs in format 4.4")
    })
    .expect("edited");
    assert_eq!(
        cells(&edited.content)[0],
        json!({"cell_type": "code", "source": "print(2)", "metadata": {},
               "execution_count": null, "outputs": []})
    );
}

#[test]
fn cells_are_found_by_position_and_replace_past_the_end_inserts() {
    let edited = edit_notebook(
        &notebook(4),
        &input(Some("cell-1"), "delete", None),
        || unreachable!(),
    )
    .expect("edited");
    assert_eq!(cells(&edited.content).len(), 1);
    assert_eq!(edited.result_text(""), "Deleted cell undefined");

    let edited = edit_notebook(
        &notebook(5),
        &input(Some("cell-1"), "insert", Some("code")),
        || "x".to_string(),
    )
    .expect("edited");
    assert_eq!(cells(&edited.content).len(), 3);

    assert_eq!(
        edit_notebook(
            &notebook(5),
            &input(Some("cell-7"), "replace", None),
            || unreachable!()
        )
        .unwrap_err(),
        "Cell with index 7 does not exist in notebook."
    );
    assert_eq!(
        edit_notebook(
            &notebook(5),
            &input(Some("zz"), "replace", None),
            || unreachable!()
        )
        .unwrap_err(),
        "Cell with ID \"zz\" not found in notebook."
    );
    assert_eq!(
        edit_notebook(
            &notebook(5),
            &input(None, "replace", None),
            || unreachable!()
        )
        .unwrap_err(),
        "Cell ID must be specified when not inserting a new cell."
    );
    assert_eq!(
        edit_notebook("{", &input(Some("a1"), "replace", None), || unreachable!()).unwrap_err(),
        "Notebook is not valid JSON."
    );
}

#[test]
fn input_is_read_and_checked_as_claude_code_does() {
    let parsed = NotebookEditInput::parse(json!({
        "notebook_path": "/w/n.ipynb",
        "new_source": "x",
        "edit_mode": "insert",
    }))
    .expect("parsed");
    assert_eq!(
        parsed.validate().unwrap_err(),
        "Cell type is required when using edit_mode=insert."
    );
    assert!(
        NotebookEditInput::parse(json!({"notebook_path": "/w/a.py", "new_source": "x"}))
            .expect("parsed")
            .validate()
            .unwrap_err()
            .starts_with("File must be a Jupyter notebook")
    );
    assert!(
        NotebookEditInput::parse(json!({
            "notebook_path": "/w/n.ipynb", "new_source": "x", "edit_mode": "append"
        }))
        .unwrap_err()
        .contains("`edit_mode` is expected as one of \"replace\", \"insert\", \"delete\"")
    );
}
