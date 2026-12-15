// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `Write` tool: description, messages and the bytes it writes.

use serde_json::Value;

use super::BASH;
use super::EDIT;
use super::READ;
use super::WRITE;
use super::input::Input;

pub const FILE_PATH_PARAM_DESCRIPTION: &str =
    "The absolute path to the file to write (must be absolute, not relative)";
pub const CONTENT_PARAM_DESCRIPTION: &str = "The content to write to the file";

/// A `Write` call's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteInput {
    pub file_path: String,
    pub content: String,
}

impl WriteInput {
    /// Reads the model's arguments, taking `path` for `file_path` and `file_text` or
    /// `file_content` for `content`, as Claude Code does; `Err` is Claude Code's input
    /// validation message.
    pub fn parse(arguments: Value) -> Result<Self, String> {
        let mut input = Input::ignoring_unknown(
            WRITE,
            arguments,
            &[
                ("path", "file_path"),
                ("file_text", "content"),
                ("file_content", "content"),
            ],
        );
        let file_path = input.required_string("file_path");
        let content = input.required_string("content");
        input.finish()?;
        Ok(Self { file_path, content })
    }
}

/// The tool description, after Claude Code's.
pub fn description() -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/write/description.md"),
        READ = READ,
        EDIT = EDIT
    )
}

/// The text the model receives after a file was created.
pub fn created_message(file_path: &str) -> String {
    format!("File created successfully at: {file_path}")
}

/// The text the model receives after an existing file was overwritten.
pub fn updated_message(file_path: &str) -> String {
    format!("The file {file_path} has been updated successfully.")
}

pub fn directory_message(file_path: &str) -> String {
    format!(
        "Cannot write to '{file_path}': the specified path is an existing directory. To write a file inside this directory, use a path that includes a filename with extension, e.g. '{file_path}/<filename>.md'. Use {BASH} ls to list existing files in this directory."
    )
}

/// UTF-16's byte-order mark, little-endian, as a file starts with it.
const UTF16_LE_BOM: [u8; 2] = [0xFF, 0xFE];

/// The bytes `Write` puts in a file that now holds `existing` (`None` for a new file):
/// `content` as given, in UTF-16 when the file is UTF-16 with a byte-order mark, as Claude
/// Code keeps such a file's encoding, and in UTF-8 otherwise, whatever the file was. The
/// byte-order mark stays, so that the file is still read as UTF-16.
pub fn encoded_content(existing: Option<&[u8]>, content: &str) -> Vec<u8> {
    if !existing.is_some_and(|bytes| bytes.starts_with(&UTF16_LE_BOM)) {
        return content.as_bytes().to_vec();
    }
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    UTF16_LE_BOM
        .into_iter()
        .chain(body.encode_utf16().flat_map(u16::to_le_bytes))
        .collect()
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
