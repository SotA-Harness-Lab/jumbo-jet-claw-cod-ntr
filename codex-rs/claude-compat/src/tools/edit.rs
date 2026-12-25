// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `Edit` tool: description, the exact string replacement and its messages.

use serde_json::Value;

use super::BASH;
use super::EDIT;
use super::READ;
use super::input::Input;

pub const FILE_PATH_PARAM_DESCRIPTION: &str = "The absolute path to the file to modify";
pub const OLD_STRING_PARAM_DESCRIPTION: &str = "The text to replace";
pub const NEW_STRING_PARAM_DESCRIPTION: &str =
    "The text to replace it with (must be different from old_string)";
pub const REPLACE_ALL_PARAM_DESCRIPTION: &str =
    "Replace all occurrences of old_string (default false)";

/// Refusal of an edit or write of an existing file the session has not read.
pub const NOT_READ_MESSAGE: &str =
    "File has not been read yet. Read it first before writing to it.";
/// Refusal of an edit or write of a file changed since the session read it.
pub const MODIFIED_SINCE_READ_MESSAGE: &str = "File has been modified since read, either by the user or by a linter. Read it again before attempting to write it.";

/// An `Edit` call's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditInput {
    pub file_path: String,
    pub old_string: String,
    pub new_string: String,
    pub replace_all: Option<bool>,
}

impl EditInput {
    /// Reads the model's arguments: `replace_all` may come as `"true"` or `"false"`, and
    /// `path` stands for `file_path`; `Err` is Claude Code's input validation message.
    pub fn parse(arguments: Value) -> Result<Self, String> {
        let mut input = Input::ignoring_unknown(EDIT, arguments, &[("path", "file_path")]);
        let file_path = input.required_string("file_path");
        let old_string = input.required_string("old_string");
        let new_string = input.required_string("new_string");
        let replace_all = input.boolean("replace_all");
        input.finish()?;
        Ok(Self {
            file_path,
            old_string,
            new_string,
            replace_all,
        })
    }
}

/// The tool description, after Claude Code's.
pub fn description() -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/edit/description.md"),
        READ = READ
    )
}

/// Why an edit is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// `old_string` and `new_string` are the same.
    NoChange,
    /// The file does not exist and `old_string` is not empty.
    FileMissing,
    /// `old_string` is empty but the file has content.
    FileExists,
    /// `old_string` is not in the file.
    NotFound { old_string: String },
    /// `old_string` is in the file more than once and `replace_all` is false.
    NotUnique { matches: usize, old_string: String },
    /// The replacement leaves the file as it was.
    Unchanged,
}

impl EditError {
    /// Claude Code's message; [`EditError::FileMissing`] needs the working directory and is
    /// written by the caller.
    pub fn message(&self) -> String {
        match self {
            Self::NoChange => {
                "No changes to make: old_string and new_string are exactly the same.".to_string()
            }
            Self::FileMissing => "File does not exist.".to_string(),
            Self::FileExists => "Cannot create new file - file already exists.".to_string(),
            Self::NotFound { old_string } => {
                format!("String to replace not found in file.\nString: {old_string}")
            }
            Self::NotUnique {
                matches,
                old_string,
            } => format!(
                "Found {matches} matches of the string to replace, but replace_all is false. To replace all occurrences, set replace_all to true. To replace only one occurrence, please provide more context to uniquely identify the instance.\nString: {old_string}"
            ),
            Self::Unchanged => {
                "Original and edited file match exactly. Failed to apply edit.".to_string()
            }
        }
    }
}

/// Applies an edit as Claude Code does. `content` is the file with `\r\n` turned into `\n`,
/// or `None` when the file does not exist. An empty `old_string` creates a file, or fills
/// an empty one. Removing text (an empty `new_string`) also removes the line break after
/// it when `old_string` does not end with one.
pub fn apply_edit(
    content: Option<&str>,
    old_string: &str,
    new_string: &str,
    replace_all: bool,
) -> Result<String, EditError> {
    if old_string == new_string {
        return Err(EditError::NoChange);
    }
    let Some(content) = content else {
        return if old_string.is_empty() {
            Ok(new_string.to_string())
        } else {
            Err(EditError::FileMissing)
        };
    };
    if old_string.is_empty() {
        return if content.trim().is_empty() {
            Ok(new_string.to_string())
        } else {
            Err(EditError::FileExists)
        };
    }
    let matches = content.matches(old_string).count();
    if matches == 0 {
        return Err(EditError::NotFound {
            old_string: old_string.to_string(),
        });
    }
    if matches > 1 && !replace_all {
        return Err(EditError::NotUnique {
            matches,
            old_string: old_string.to_string(),
        });
    }
    let search = search_text(content, old_string, new_string);
    let updated = if replace_all {
        content.replace(&search, new_string)
    } else {
        content.replacen(&search, new_string, 1)
    };
    if updated == content {
        return Err(EditError::Unchanged);
    }
    Ok(updated)
}

/// What an edit of `content` replaces: `old_string`, with the line break after it when the
/// edit removes text and `old_string` does not end with one.
fn search_text(content: &str, old_string: &str, new_string: &str) -> String {
    let with_newline = format!("{old_string}\n");
    if new_string.is_empty() && !old_string.ends_with('\n') && content.contains(&with_newline) {
        with_newline
    } else {
        old_string.to_string()
    }
}

/// An existing file after an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditedFile {
    /// The content with `\n` line ends, as the model knows the file: [`apply_edit`]'s result.
    pub updated: String,
    /// The content as the file is to hold it, in the file's own line endings.
    pub written: String,
}

/// Applies an edit to the file whose text is `raw`, as [`apply_edit`] applies it to the text
/// with `\r\n` read as `\n`, and gives the file back with its line endings: every line the
/// edit leaves alone keeps its own, in a file that mixes `\r\n` and `\n` too, as Claude Code
/// keeps them. A line break of `new_string` takes the ending of the line break it stands for
/// in the text it replaces, in order; one more than the replaced text had takes the ending of
/// the line the change ends in, or of the line before it at the end of the file. A `\r\n`
/// that `new_string` spells out stays.
pub fn edit_file(
    raw: &str,
    old_string: &str,
    new_string: &str,
    replace_all: bool,
) -> Result<EditedFile, EditError> {
    let normalized = raw.replace("\r\n", "\n");
    let updated = apply_edit(Some(&normalized), old_string, new_string, replace_all)?;
    let written = if old_string.is_empty() {
        // The file held nothing but white space: its content is new.
        written_back(raw, &updated)
    } else {
        let search = search_text(&normalized, old_string, new_string);
        with_line_endings_kept(raw, &normalized, &search, new_string, replace_all)
    };
    Ok(EditedFile { updated, written })
}

/// `raw` with `search` replaced by `new` where `normalized` (`raw` with `\r\n` as `\n`) has it,
/// once or everywhere, the line endings as [`edit_file`] says. Only what differs between
/// `search` and `new` is replaced, so that the lines around the change stay byte for byte.
fn with_line_endings_kept(
    raw: &str,
    normalized: &str,
    search: &str,
    new: &str,
    replace_all: bool,
) -> String {
    // Where `normalized` has a `\n` that is `\r\n` in `raw`, in order.
    let mut collapsed = Vec::new();
    let raw_bytes = raw.as_bytes();
    for (index, byte) in raw_bytes.iter().enumerate() {
        if *byte == b'\n' && index > 0 && raw_bytes[index - 1] == b'\r' {
            collapsed.push(index - collapsed.len() - 1);
        }
    }
    let raw_at = |position: usize| position + collapsed.partition_point(|at| *at < position);
    let is_crlf = |position: usize| collapsed.binary_search(&position).is_ok();

    // What `search` and `new` share at their start and end is left in the file as it is.
    let prefix = search
        .char_indices()
        .zip(new.chars())
        .take_while(|((_, old), added)| old == added)
        .last()
        .map_or(0, |((index, old), _)| index + old.len_utf8());
    let mut suffix: usize = search[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(old, added)| old == added)
        .map(|(old, _)| old.len_utf8())
        .sum();
    // A `\r\n` that `new` spells out is not split between what is added and what is kept.
    if new[prefix..new.len() - suffix].ends_with('\r')
        && search[search.len() - suffix..].starts_with('\n')
    {
        suffix -= 1;
    }
    let added = &new[prefix..new.len() - suffix];
    let before_added = new[..prefix].chars().next_back();
    let normalized_bytes = normalized.as_bytes();

    let mut written = String::with_capacity(raw.len() + new.len());
    let mut cursor = 0;
    let matches = if replace_all { usize::MAX } else { 1 };
    for (start, _) in normalized.match_indices(search).take(matches) {
        let (from, to) = (start + prefix, start + search.len() - suffix);
        written.push_str(&raw[cursor..raw_at(from)]);
        cursor = raw_at(to);
        // The endings of the line breaks the change replaces, then that of the line it
        // ends in, or of the line before where the file ends without a line break.
        let mut replaced = (from..to)
            .filter(|position| normalized_bytes[*position] == b'\n')
            .map(is_crlf);
        let around = || {
            normalized_bytes[to..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map(|offset| to + offset)
                .or_else(|| {
                    normalized_bytes[..from]
                        .iter()
                        .rposition(|byte| *byte == b'\n')
                })
                .is_some_and(is_crlf)
        };
        let mut previous = before_added;
        for ch in added.chars() {
            if ch == '\n' {
                let crlf = replaced.next().unwrap_or_else(&around);
                if crlf && previous != Some('\r') {
                    written.push('\r');
                }
            }
            written.push(ch);
            previous = Some(ch);
        }
    }
    written.push_str(&raw[cursor..]);
    written
}

/// The text the model receives after a successful edit.
pub fn success_message(file_path: &str, replace_all: bool) -> String {
    if replace_all {
        format!(
            "The file {file_path} has been updated. All occurrences were successfully replaced."
        )
    } else {
        format!("The file {file_path} has been updated successfully.")
    }
}

pub fn directory_message(file_path: &str) -> String {
    format!(
        "Cannot edit '{file_path}': the specified path is an existing directory. Use {BASH} ls to list files in this directory, or specify a filename path to edit a specific file."
    )
}

/// The encoding `Edit` reads a file in and writes it back in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    /// UTF-16 little-endian, for a file that starts with its byte-order mark (`FF FE`), as
    /// Claude Code detects it.
    Utf16Le,
}

/// Why a file's bytes are not text `Edit` can change and write back as they were.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotEditable {
    /// Not UTF-8, and without UTF-16's byte-order mark.
    NotUtf8,
    /// UTF-16 by its mark, with a byte left over at the end: Claude Code refuses it too.
    OddUtf16,
    /// UTF-16 by its mark, with half a surrogate pair somewhere.
    InvalidUtf16,
}

impl NotEditable {
    /// What the model is told, for the file at `path`.
    pub fn message(self, path: &str) -> String {
        match self {
            Self::NotUtf8 => format!("{path} is not a UTF-8 text file and cannot be edited."),
            Self::OddUtf16 => format!(
                "{path} is UTF-16 with an odd number of bytes and cannot be edited without losing its last byte."
            ),
            Self::InvalidUtf16 => {
                format!("{path} is not valid UTF-16 text and cannot be edited.")
            }
        }
    }
}

/// UTF-16's byte-order mark, little-endian, as a file starts with it.
const UTF16_LE_BOM: [u8; 2] = [0xFF, 0xFE];

/// A file's bytes as the text `Edit` works on, with the encoding to write it back in. A
/// UTF-16 file's text is without its byte-order mark, which [`encode`] puts back. Text that
/// would not come back byte for byte from [`encode`] is refused, so that an edit changes
/// nothing but what it replaces.
pub fn decode(bytes: &[u8]) -> Result<(String, TextEncoding), NotEditable> {
    let Some(body) = bytes.strip_prefix(&UTF16_LE_BOM) else {
        return match std::str::from_utf8(bytes) {
            Ok(text) => Ok((text.to_string(), TextEncoding::Utf8)),
            Err(_) => Err(NotEditable::NotUtf8),
        };
    };
    let (units, rest) = body.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(NotEditable::OddUtf16);
    }
    char::decode_utf16(units.iter().map(|unit| u16::from_le_bytes(*unit)))
        .collect::<Result<String, _>>()
        .map(|text| (text, TextEncoding::Utf16Le))
        .map_err(|_| NotEditable::InvalidUtf16)
}

/// `text` as the bytes of a file in `encoding`: what [`decode`] read, after the edit.
pub fn encode(text: &str, encoding: TextEncoding) -> Vec<u8> {
    match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf16Le => UTF16_LE_BOM
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
    }
}

/// How many characters of a file Claude Code looks at for its line ending.
const LINE_ENDING_SAMPLE_CHARS: usize = 4096;

/// New content for a file that held `original`, in the line ending Claude Code finds in a
/// file: `updated` with every line ending `\r\n` when the first 4096 characters of `original`
/// hold more `\r\n` than `\n` line ends, and as it is otherwise.
pub fn written_back(original: &str, updated: &str) -> String {
    let mut crlf = 0usize;
    let mut lf = 0usize;
    let mut previous = None;
    for ch in original.chars().take(LINE_ENDING_SAMPLE_CHARS) {
        if ch == '\n' {
            if previous == Some('\r') {
                crlf += 1;
            } else {
                lf += 1;
            }
        }
        previous = Some(ch);
    }
    if crlf > lf {
        updated.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        updated.to_string()
    }
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;
