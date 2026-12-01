// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `NotebookEdit` tool: its description, input, the edit of a Jupyter
//! notebook's cells and its messages. The notebook is written back as Claude Code writes it:
//! the JSON indented by one space, its keys in their order, its line endings kept.

use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::NOTEBOOK_EDIT;
use super::input::Input;

pub const DESCRIPTION: &str = "Completely replaces the contents of a specific cell in a Jupyter notebook (.ipynb file) with new source. Jupyter notebooks are interactive documents that combine code, text, and visualizations, commonly used for data analysis and scientific computing. The notebook_path parameter must be an absolute path, not a relative path. The cell_number is 0-indexed. Use edit_mode=insert to add a new cell at the index specified by cell_number. Use edit_mode=delete to delete the cell at the index specified by cell_number.";
pub const NOTEBOOK_PATH_PARAM_DESCRIPTION: &str =
    "The absolute path to the Jupyter notebook file to edit (must be absolute, not relative)";
pub const CELL_ID_PARAM_DESCRIPTION: &str = "The ID of the cell to edit. When inserting a new cell, the new cell will be inserted after the cell with this ID, or at the beginning if not specified.";
pub const NEW_SOURCE_PARAM_DESCRIPTION: &str = "The new source for the cell";
pub const CELL_TYPE_PARAM_DESCRIPTION: &str = "The type of the cell (code or markdown). If not specified, it defaults to the current cell type. If using edit_mode=insert, this is required.";
pub const EDIT_MODE_PARAM_DESCRIPTION: &str =
    "The type of edit to make (replace, insert, delete). Defaults to replace.";

const PARAMETERS: &[&str] = &[
    "notebook_path",
    "cell_id",
    "new_source",
    "cell_type",
    "edit_mode",
];
pub const CELL_TYPES: &[&str] = &["code", "markdown"];
pub const EDIT_MODES: &[&str] = &["replace", "insert", "delete"];

/// A `NotebookEdit` call's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotebookEditInput {
    pub notebook_path: String,
    pub cell_id: Option<String>,
    pub new_source: String,
    pub cell_type: Option<String>,
    /// `replace`, `insert` or `delete`; `replace` when not given.
    pub edit_mode: String,
}

impl NotebookEditInput {
    /// Reads the model's arguments; `Err` is Claude Code's input validation message.
    pub fn parse(arguments: Value) -> Result<Self, String> {
        let mut input = Input::new(NOTEBOOK_EDIT, arguments, PARAMETERS);
        let notebook_path = input.required_string("notebook_path");
        let cell_id = input.string("cell_id");
        let new_source = input.required_string("new_source");
        let cell_type = input.one_of("cell_type", CELL_TYPES);
        let edit_mode = input
            .one_of("edit_mode", EDIT_MODES)
            .unwrap_or_else(|| "replace".to_string());
        input.finish()?;
        Ok(Self {
            notebook_path,
            cell_id,
            new_source,
            cell_type,
            edit_mode,
        })
    }

    /// Claude Code's checks of the input before the notebook is read: the file's extension
    /// and a cell type for an insert. `Err` is its message.
    pub fn validate(&self) -> Result<(), String> {
        if !self.notebook_path.ends_with(".ipynb") {
            return Err("File must be a Jupyter notebook (.ipynb file). For editing other file types, use the FileEdit tool.".to_string());
        }
        if self.edit_mode == "insert" && self.cell_type.is_none() {
            return Err("Cell type is required when using edit_mode=insert.".to_string());
        }
        Ok(())
    }
}

/// The message for `Edit` on a notebook, which Claude Code refuses.
pub fn use_notebook_edit_message() -> String {
    format!("File is a Jupyter Notebook. Use the {NOTEBOOK_EDIT} to edit this file.")
}

pub const NOT_FOUND_MESSAGE: &str = "Notebook file does not exist.";
pub const INVALID_JSON_MESSAGE: &str = "Notebook is not valid JSON.";

/// A notebook after an edit.
#[derive(Debug, Clone, PartialEq)]
pub struct EditedNotebook {
    /// The notebook's new text.
    pub content: String,
    /// The edit made (`replace` past the last cell becomes `insert`).
    pub edit_mode: String,
    /// The cell's ID, given to a new cell where the notebook's format has IDs.
    pub cell_id: Option<String>,
    pub cell_type: String,
    pub language: String,
}

impl EditedNotebook {
    /// The text the model receives.
    pub fn result_text(&self, new_source: &str) -> String {
        let cell_id = self.cell_id.as_deref().unwrap_or("undefined");
        match self.edit_mode.as_str() {
            "replace" => format!("Updated cell {cell_id} with {new_source}"),
            "insert" => format!("Inserted cell {cell_id} with {new_source}"),
            "delete" => format!("Deleted cell {cell_id}"),
            _ => "Unknown edit mode".to_string(),
        }
    }
}

/// `cell-N`: a cell's position, for a notebook whose cells have no IDs.
fn parse_cell_id(cell_id: &str) -> Option<usize> {
    cell_id.strip_prefix("cell-")?.parse().ok()
}

/// Edits `content`, the notebook's text, as Claude Code does; `new_id` gives a new cell its
/// ID. `Err` is Claude Code's message for an edit it refuses.
pub fn edit_notebook(
    content: &str,
    input: &NotebookEditInput,
    new_id: impl FnOnce() -> String,
) -> Result<EditedNotebook, String> {
    let mut notebook: Value =
        serde_json::from_str(content).map_err(|_| INVALID_JSON_MESSAGE.to_string())?;
    let cells_len = notebook
        .get("cells")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let found = |notebook: &Value, id: &str| {
        notebook
            .get("cells")
            .and_then(Value::as_array)?
            .iter()
            .position(|cell| cell.get("id").and_then(Value::as_str) == Some(id))
    };
    let mut index = match &input.cell_id {
        None if input.edit_mode != "insert" => {
            return Err("Cell ID must be specified when not inserting a new cell.".to_string());
        }
        None => 0,
        Some(id) => {
            let index = match (found(&notebook, id), parse_cell_id(id)) {
                (Some(index), _) => index,
                (None, Some(index)) if index < cells_len => index,
                (None, Some(index)) => {
                    return Err(format!(
                        "Cell with index {index} does not exist in notebook."
                    ));
                }
                (None, None) => {
                    return Err(format!("Cell with ID \"{id}\" not found in notebook."));
                }
            };
            if input.edit_mode == "insert" {
                index + 1
            } else {
                index
            }
        }
    };
    let mut edit_mode = input.edit_mode.clone();
    let mut cell_type = input.cell_type.clone();
    if edit_mode == "replace" && index == cells_len {
        edit_mode = "insert".to_string();
        cell_type.get_or_insert_with(|| "code".to_string());
    }
    let language = notebook
        .pointer("/metadata/language_info/name")
        .and_then(Value::as_str)
        .unwrap_or("python")
        .to_string();
    let nbformat = notebook
        .get("nbformat")
        .and_then(Value::as_u64)
        .unwrap_or(4);
    let minor = notebook
        .get("nbformat_minor")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let has_ids = nbformat > 4 || (nbformat == 4 && minor >= 5);
    let cell_id = if !has_ids {
        None
    } else if edit_mode == "insert" {
        Some(new_id())
    } else {
        input.cell_id.clone()
    };

    let cells = notebook
        .get_mut("cells")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| INVALID_JSON_MESSAGE.to_string())?;
    index = index.min(cells.len());
    match edit_mode.as_str() {
        "delete" => {
            if index < cells.len() {
                cells.remove(index);
            }
        }
        "insert" => {
            let mut cell = Map::new();
            let markdown = cell_type.as_deref() == Some("markdown");
            cell.insert(
                "cell_type".to_string(),
                json!(if markdown { "markdown" } else { "code" }),
            );
            if let Some(id) = &cell_id {
                cell.insert("id".to_string(), json!(id));
            }
            cell.insert("source".to_string(), json!(input.new_source));
            cell.insert("metadata".to_string(), json!({}));
            if !markdown {
                cell.insert("execution_count".to_string(), Value::Null);
                cell.insert("outputs".to_string(), json!([]));
            }
            cells.insert(index, Value::Object(cell));
        }
        _ => {
            let cell = cells
                .get_mut(index)
                .and_then(Value::as_object_mut)
                .ok_or_else(|| format!("Cell with index {index} does not exist in notebook."))?;
            cell.insert("source".to_string(), json!(input.new_source));
            if cell.get("cell_type").and_then(Value::as_str) == Some("code") {
                cell.insert("execution_count".to_string(), Value::Null);
                cell.insert("outputs".to_string(), json!([]));
            }
            if let Some(new_type) = &cell_type
                && cell.get("cell_type").and_then(Value::as_str) != Some(new_type.as_str())
            {
                cell.insert("cell_type".to_string(), json!(new_type));
            }
        }
    }
    let mut text = to_json_indented_by_one(&notebook);
    if content.contains("\r\n") {
        text = text.replace('\n', "\r\n");
    }
    Ok(EditedNotebook {
        content: text,
        edit_mode,
        cell_id,
        cell_type: cell_type.unwrap_or_else(|| "code".to_string()),
        language,
    })
}

/// `value` as `JSON.stringify(value, null, 1)` writes it.
fn to_json_indented_by_one(value: &Value) -> String {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    if serde::Serialize::serialize(value, &mut serializer).is_err() {
        return value.to_string();
    }
    String::from_utf8(out).unwrap_or_else(|_| value.to_string())
}

#[cfg(test)]
#[path = "notebook_edit_tests.rs"]
mod tests;
