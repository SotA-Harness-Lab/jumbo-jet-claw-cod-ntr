// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::EditError;
use super::apply_edit;
use super::success_message;

#[test]
fn replaces_a_unique_string() {
    assert_eq!(
        apply_edit(Some("let a = 1;\nlet b = 2;\n"), "a = 1", "a = 3", false),
        Ok("let a = 3;\nlet b = 2;\n".to_string())
    );
}

#[test]
fn refuses_a_string_found_more_than_once_unless_replace_all() {
    let content = "x\nx\n";
    assert_eq!(
        apply_edit(Some(content), "x", "y", false),
        Err(EditError::NotUnique {
            matches: 2,
            old_string: "x".to_string()
        })
    );
    assert_eq!(
        apply_edit(Some(content), "x", "y", true),
        Ok("y\ny\n".to_string())
    );
}

#[test]
fn refuses_missing_and_identical_strings() {
    assert_eq!(
        apply_edit(Some("abc"), "zzz", "y", false),
        Err(EditError::NotFound {
            old_string: "zzz".to_string()
        })
    );
    assert_eq!(
        apply_edit(Some("abc"), "a", "a", false),
        Err(EditError::NoChange)
    );
    assert_eq!(
        EditError::NotFound {
            old_string: "zzz".to_string()
        }
        .message(),
        "String to replace not found in file.\nString: zzz"
    );
}

#[test]
fn empty_old_string_creates_or_fills_a_file() {
    assert_eq!(apply_edit(None, "", "new", false), Ok("new".to_string()));
    assert_eq!(
        apply_edit(Some("  \n"), "", "new", false),
        Ok("new".to_string())
    );
    assert_eq!(
        apply_edit(Some("content"), "", "new", false),
        Err(EditError::FileExists)
    );
    assert_eq!(
        apply_edit(None, "a", "b", false),
        Err(EditError::FileMissing)
    );
}

#[test]
fn deleting_a_line_takes_its_line_break() {
    assert_eq!(
        apply_edit(Some("keep\ndrop\nkeep\n"), "drop", "", false),
        Ok("keep\nkeep\n".to_string())
    );
}

#[test]
fn replacement_text_is_literal() {
    assert_eq!(
        apply_edit(Some("a"), "a", "$& $1", false),
        Ok("$& $1".to_string())
    );
}

#[test]
fn success_messages() {
    assert_eq!(
        success_message("/p/f.rs", false),
        "The file /p/f.rs has been updated successfully."
    );
    assert_eq!(
        success_message("/p/f.rs", true),
        "The file /p/f.rs has been updated. All occurrences were successfully replaced."
    );
}

/// `text` as a UTF-16 little-endian file with its byte-order mark.
fn utf16le_with_mark(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

#[test]
fn a_file_is_decoded_and_written_back_in_its_encoding() {
    use super::NotEditable;
    use super::TextEncoding;
    use super::decode;
    use super::encode;

    // UTF-8, a byte-order mark of its own kept as text.
    let utf8 = "\u{feff}caf\u{e9}\r\n".as_bytes();
    assert_eq!(
        decode(utf8),
        Ok(("\u{feff}caf\u{e9}\r\n".to_string(), TextEncoding::Utf8))
    );
    assert_eq!(encode("\u{feff}caf\u{e9}\r\n", TextEncoding::Utf8), utf8);
    assert_eq!(decode(b""), Ok((String::new(), TextEncoding::Utf8)));

    // UTF-16 by its mark: the text is without the mark, and the bytes come back with it.
    let text = "h\u{e9}llo \u{1F600}\r\nbye\n";
    let utf16 = utf16le_with_mark(text);
    assert_eq!(
        decode(&utf16),
        Ok((text.to_string(), TextEncoding::Utf16Le))
    );
    assert_eq!(encode(text, TextEncoding::Utf16Le), utf16);
    assert_eq!(
        decode(&[0xFF, 0xFE]),
        Ok((String::new(), TextEncoding::Utf16Le))
    );
    assert_eq!(
        encode("a", TextEncoding::Utf16Le),
        vec![0xFF, 0xFE, b'a', 0]
    );

    // What would not come back as it was is refused.
    assert_eq!(decode(b"caf\xe9\n"), Err(NotEditable::NotUtf8));
    assert_eq!(decode(&[0xFE, 0xFF, 0, b'a']), Err(NotEditable::NotUtf8));
    let mut odd = utf16le_with_mark("ab");
    odd.push(b'c');
    assert_eq!(decode(&odd), Err(NotEditable::OddUtf16));
    assert_eq!(
        decode(&[0xFF, 0xFE, b'a', 0, 0x3D, 0xD8, b'b', 0]),
        Err(NotEditable::InvalidUtf16)
    );
    assert_eq!(
        NotEditable::NotUtf8.message("/p/f"),
        "/p/f is not a UTF-8 text file and cannot be edited."
    );
}

/// What an edit of the file `raw` writes back.
fn edited(raw: &str, old_string: &str, new_string: &str, replace_all: bool) -> String {
    super::edit_file(raw, old_string, new_string, replace_all)
        .expect("the edit applies")
        .written
}

#[test]
fn an_edit_keeps_each_line_in_its_own_ending() {
    // A file that mixes the two, mostly CRLF at its start: only the edited text changes.
    let mixed = "a\r\nb\r\nc\nd\ne";
    assert_eq!(edited(mixed, "b", "B", false), "a\r\nB\r\nc\nd\ne");
    assert_eq!(edited(mixed, "d", "D", false), "a\r\nb\r\nc\nD\ne");
    // Replaced lines keep their endings in order, each its own.
    assert_eq!(
        edited(mixed, "b\nc\nd", "B\nC\nD", false),
        "a\r\nB\r\nC\nD\ne"
    );
    // A line break the edit adds takes the ending of the line the change ends in.
    assert_eq!(edited(mixed, "b", "b\nx", false), "a\r\nb\r\nx\r\nc\nd\ne");
    assert_eq!(edited(mixed, "c", "c\nx", false), "a\r\nb\r\nc\nx\nd\ne");
    // At the end of a file without a last line break, that of the line before.
    assert_eq!(edited(mixed, "e", "e\nf", false), "a\r\nb\r\nc\nd\ne\nf");
    assert_eq!(edited("a\r\nb", "b", "b\nc", false), "a\r\nb\r\nc");
    // Every occurrence, each among its own lines.
    assert_eq!(
        edited("x\r\ny\r\nx\ny\n", "x\ny", "x\n1\ny", true),
        "x\r\n1\r\ny\r\nx\n1\ny\n"
    );
    // Removing a line takes its line break, whichever it is.
    assert_eq!(edited(mixed, "b", "", false), "a\r\nc\nd\ne");
    assert_eq!(edited(mixed, "c", "", false), "a\r\nb\r\nd\ne");
}

#[test]
fn an_edit_of_a_file_in_one_line_ending_stays_in_it() {
    assert_eq!(
        edited("one\r\ntwo\r\nthree", "two", "2\nmore", false),
        "one\r\n2\r\nmore\r\nthree"
    );
    assert_eq!(
        edited("one\ntwo\n", "two", "2\nmore", false),
        "one\n2\nmore\n"
    );
    // A file without a line break takes the edit as it is.
    assert_eq!(edited("one", "one", "1\n2", false), "1\n2");
    // A CRLF the edit spells out is neither doubled nor undone.
    assert_eq!(edited("a\r\n", "a\n", "a\r\nb\n", false), "a\r\nb\r\n");
    assert_eq!(edited("a\nb\n", "a\nb", "a\r\nb", false), "a\r\nb\n");
    // Text beyond ASCII around the change is left as it is.
    assert_eq!(
        edited(
            "caf\u{e9} \u{1F600}\r\nth\u{e9}\r\n",
            "\u{1F600}\nth\u{e9}",
            "\u{1F600}\nt\u{e9}",
            false
        ),
        "caf\u{e9} \u{1F600}\r\nt\u{e9}\r\n"
    );
}

#[test]
fn an_edit_of_a_file_gives_the_text_the_model_knows_too() {
    use super::EditedFile;
    use super::edit_file;

    assert_eq!(
        edit_file("a\r\nb\n", "b", "c", false),
        Ok(EditedFile {
            updated: "a\nc\n".to_string(),
            written: "a\r\nc\n".to_string(),
        })
    );
    // A file of white space is filled, in the line ending it had.
    assert_eq!(
        edit_file("\r\n", "", "x\ny\n", false),
        Ok(EditedFile {
            updated: "x\ny\n".to_string(),
            written: "x\r\ny\r\n".to_string(),
        })
    );
    assert_eq!(
        edit_file("a\r\nb\n", "z", "c", false),
        Err(EditError::NotFound {
            old_string: "z".to_string()
        })
    );
}

#[test]
fn an_edited_file_is_written_back_in_the_line_ending_it_had() {
    use super::written_back;

    // Mostly CRLF: every line ends with CRLF, and a file without a last line break keeps
    // none.
    assert_eq!(
        written_back("a\r\nb\r\nc\nd", "a\nB\nc\nd"),
        "a\r\nB\r\nc\r\nd"
    );
    // Mostly LF: the edit as it is.
    assert_eq!(written_back("a\nb\r\nc\n", "a\nB\nc\n"), "a\nB\nc\n");
    // A file without line ends, or a new one, takes the edit as it is.
    assert_eq!(written_back("", "x\n"), "x\n");
    // A line end the edit wrote as CRLF is not doubled.
    assert_eq!(written_back("a\r\n", "a\r\nb\n"), "a\r\nb\r\n");
}
