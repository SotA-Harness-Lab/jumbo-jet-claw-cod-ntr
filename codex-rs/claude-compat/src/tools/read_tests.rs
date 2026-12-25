// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::IMAGES_UNSUPPORTED_MESSAGE;
use super::ImageDetail;
use super::LineSlicer;
use super::MAX_TOKENS;
use super::ReadInput;
use super::TextSlice;
use super::binary_extension;
use super::description;
use super::exceeds_token_limit;
use super::image_message;
use super::is_image;
use super::is_notebook;
use super::is_pdf;
use super::parse_page_range;
use super::pdfinfo_page_count;
use super::pdftoppm_failed_message;
use super::render;
use super::rendered_page_number;
use super::slice_text;
use super::too_large_message;
use super::validate_pages;

#[test]
fn whole_file_is_numbered_from_one() {
    let slice = slice_text("\u{feff}fn main() {\r\n}\n", None, None);
    assert_eq!(
        slice,
        TextSlice {
            content: "fn main() {\n}".to_string(),
            start_line: 1,
            num_lines: 2,
            total_lines: 2,
        }
    );
    assert_eq!(render(&slice), "1\tfn main() {\n2\t}");
}

#[test]
fn a_final_line_break_starts_no_line() {
    assert_eq!(slice_text("a\nb", None, None).total_lines, 2);
    assert_eq!(
        render(&slice_text("a\nb\n\n", None, None)),
        "1\ta\n2\tb\n3\t"
    );
    assert_eq!(render(&slice_text("\n", None, None)), "1\t");
    assert_eq!(
        render(&slice_text("a\nb\n", Some(3), None)),
        "<system-reminder>Warning: the file exists but is shorter than the provided offset (3). The file has 2 lines.</system-reminder>"
    );
}

#[test]
fn offset_and_limit_select_lines() {
    let text = "a\nb\nc\nd\ne";
    let slice = slice_text(text, Some(2), Some(2));
    assert_eq!(slice.content, "b\nc");
    assert_eq!(slice.total_lines, 5);
    assert_eq!(render(&slice), "2\tb\n3\tc");
    assert_eq!(slice_text(text, Some(0), Some(1)).content, "a");
}

#[test]
fn empty_file_and_short_file_get_warnings() {
    assert_eq!(
        render(&slice_text("", None, None)),
        "<system-reminder>Warning: the file exists but the contents are empty.</system-reminder>"
    );
    assert_eq!(
        render(&slice_text("a\nb", Some(10), None)),
        "<system-reminder>Warning: the file exists but is shorter than the provided offset (10). The file has 2 lines.</system-reminder>"
    );
}

#[test]
fn file_kinds_follow_the_extension() {
    assert!(is_image("/tmp/Shot.PNG"));
    assert!(!is_image("/tmp/png"));
    assert_eq!(binary_extension("/a/b.tar.gz"), Some(".gz".to_string()));
    assert_eq!(binary_extension("/a/doc.pdf"), None);
    assert_eq!(binary_extension("/a/.bashrc"), None);
    assert_eq!(binary_extension("/a/main.rs"), None);
    for name in ["t.parquet", "m.XLSM", "b.epub", "p.heic", "w.npz", "d.pkl"] {
        assert!(binary_extension(name).is_some(), "{name}");
    }
}

#[test]
fn limits_and_messages() {
    assert!(!exceeds_token_limit(&"x".repeat(100_000)));
    assert!(exceeds_token_limit(&"x".repeat(100_001)));
    assert!(
        too_large_message(300 * 1024)
            .starts_with("File content (300KB) exceeds maximum allowed size (256KB).")
    );
    assert!(description(true).contains("read images"));
    assert!(!description(false).contains("read images"));
}

#[test]
fn pdfs_and_notebooks_are_recognised_by_extension() {
    assert!(is_pdf("/a/Paper.PDF"));
    assert!(!is_pdf("/a/.pdf"));
    assert!(is_notebook("/a/analysis.ipynb"));
    assert!(!is_notebook("/a/analysis.py"));
}

#[test]
fn page_ranges_are_parsed_as_claude_code_parses_them() {
    assert_eq!(parse_page_range("5"), Some((5, Some(5))));
    assert_eq!(parse_page_range(" 1-10 "), Some((1, Some(10))));
    assert_eq!(parse_page_range("3-"), Some((3, None)));
    assert_eq!(parse_page_range("0"), None);
    assert_eq!(parse_page_range("5-2"), None);
    assert_eq!(parse_page_range("-5"), None);
    assert_eq!(parse_page_range("x"), None);
    assert_eq!(parse_page_range(""), None);
    assert_eq!(parse_page_range(" 3 - 5 "), Some((3, Some(5))));
}

#[test]
fn a_list_of_pages_is_refused_not_cut_to_its_first_entry() {
    assert_eq!(parse_page_range("6,9,15"), None);
    assert_eq!(parse_page_range("3-5,8"), None);
    assert_eq!(parse_page_range("2abc"), None);
    assert_eq!(
        validate_pages("6,9,15"),
        Err("Invalid pages parameter: \"6,9,15\". Use formats like \"1-5\", \"3\", or \"10-20\". Pages are 1-indexed. To read several pages or ranges, read each one in a call of its own.".to_string())
    );
}

#[test]
fn a_read_takes_at_most_twenty_pages() {
    assert_eq!(validate_pages("1-20"), Ok((1, Some(20))));
    assert_eq!(
        validate_pages("1-21"),
        Err("Page range \"1-21\" exceeds maximum of 20 pages per request. Please use a smaller range.".to_string())
    );
    assert!(validate_pages("3-").is_err());
    assert!(
        validate_pages("a")
            .unwrap_err()
            .starts_with("Invalid pages parameter: \"a\".")
    );
}

#[test]
fn poppler_output_is_read() {
    assert_eq!(
        pdfinfo_page_count("Title: x\nPages:          12\nEncrypted: no\n"),
        Some(12)
    );
    assert_eq!(pdfinfo_page_count("Title: x\n"), None);
    assert_eq!(rendered_page_number("page-07.jpg"), Some(7));
    assert_eq!(rendered_page_number("page-120.jpg"), Some(120));
    assert_eq!(rendered_page_number("page-1.png"), None);
    assert_eq!(
        pdftoppm_failed_message("Command Line Error: Incorrect password"),
        "PDF is password-protected. Please provide an unprotected version."
    );
    assert_eq!(
        pdftoppm_failed_message("Syntax Error: Couldn't find trailer dictionary; damaged"),
        "PDF file is corrupted or invalid."
    );
}

/// The slice a [`LineSlicer`] makes of `text` read in chunks of `chunk` bytes.
fn sliced(text: &str, chunk: usize, offset: Option<usize>, limit: Option<usize>) -> TextSlice {
    let mut slicer = LineSlicer::new(offset, limit);
    for part in text.as_bytes().chunks(chunk) {
        slicer.push(part);
    }
    slicer.finish().expect("within the limit")
}

#[test]
fn a_file_read_in_chunks_is_sliced_as_a_whole_file_is() {
    let texts = [
        "",
        "\n",
        "\n\n",
        "a",
        "a\n",
        "\u{feff}fn main() {\r\n}\r\n",
        "one\ntwo\r\nthree\n\nfive",
        "héllo\nwörld\n",
    ];
    let ranges = [
        (None, None),
        (Some(2), Some(2)),
        (Some(0), Some(1)),
        (Some(4), None),
    ];
    for text in texts {
        for (offset, limit) in ranges {
            for chunk in [1, 2, 3, 64] {
                assert_eq!(
                    sliced(text, chunk, offset, limit),
                    slice_text(text, offset, limit),
                    "{text:?} {offset:?} {limit:?} in chunks of {chunk}"
                );
            }
        }
    }
}

#[test]
fn chunked_reads_keep_only_what_may_be_returned() {
    let mut slicer = LineSlicer::new(Some(2), Some(1));
    slicer.push(b"short\n");
    slicer.push("x".repeat(100_001).as_bytes());
    assert!(slicer.too_long());
    assert_eq!(slicer.finish(), Err(100_001));
}

#[test]
fn allow_large_is_read_and_lifts_the_slicer_limit() {
    let input = ReadInput::parse(serde_json::json!({
        "file_path": "/tmp/big.log",
        "allow_large": true,
    }))
    .expect("valid input");
    assert!(input.allow_large);
    assert!(
        !ReadInput::parse(serde_json::json!({"file_path": "/tmp/a"}))
            .expect("valid input")
            .allow_large
    );

    let line = "x".repeat(99);
    let text = format!("{line}\n").repeat(MAX_TOKENS * 4 / 100 + 10);
    let mut usual = LineSlicer::new(None, None);
    usual.push(text.as_bytes());
    assert!(usual.too_long());
    let mut large = LineSlicer::new(None, None).with_max_tokens(MAX_TOKENS * 2);
    large.push(text.as_bytes());
    assert!(!large.too_long());
    assert!(large.finish().is_ok());
}

/// `text` as a UTF-16 little-endian file with its byte-order mark.
fn utf16le_with_mark(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

#[test]
fn a_whole_file_is_decoded_by_its_byte_order_mark() {
    use super::decode_text;

    // UTF-16 with the mark, a surrogate pair and CRLF line ends among it.
    let text = "h\u{e9}llo\r\nw\u{f6}rld \u{1F600}\n";
    assert_eq!(decode_text(&utf16le_with_mark(text)), text);
    // A byte left over at the end, and half a surrogate pair, are not text.
    let mut odd = utf16le_with_mark("ab");
    odd.push(b'c');
    assert_eq!(decode_text(&odd), "ab\u{fffd}");
    assert_eq!(decode_text(&[0xFF, 0xFE, b'a', 0, 0x3D, 0xD8]), "a\u{fffd}");
    // The mark alone is an empty file.
    assert_eq!(decode_text(&[0xFF, 0xFE]), "");
    // Without the mark the bytes are UTF-8, also where UTF-16 was meant.
    assert_eq!(decode_text(b"plain\r\n"), "plain\r\n");
    assert_eq!(decode_text(b"caf\xe9\n"), "caf\u{fffd}\n");
    assert_eq!(decode_text(&[b'a', 0, b'b', 0]), "a\0b\0");
    // UTF-16 big-endian is not recognised by its mark.
    assert_eq!(decode_text(&[0xFE, 0xFF, 0, b'a']), "\u{fffd}\u{fffd}\0a");
}

#[test]
fn utf16_with_a_byte_order_mark_is_decoded_across_chunks() {
    let text = "a\u{1F600}é\n";
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    assert!(super::Utf16LeDecoder::applies_to(&bytes));
    let mut decoder = super::Utf16LeDecoder::default();
    let mut out = Vec::new();
    // Chunks of one byte split every unit and the surrogate pair.
    for byte in &bytes {
        out.extend(decoder.push(std::slice::from_ref(byte)));
    }
    out.extend(decoder.finish());
    assert_eq!(String::from_utf8(out).unwrap(), text);
}

#[test]
fn detail_is_read_for_an_image() {
    let detail = |detail: serde_json::Value| {
        ReadInput::parse(serde_json::json!({"file_path": "/tmp/a.png", "detail": detail}))
            .map(|input| input.detail)
    };
    assert_eq!(
        detail(serde_json::json!("original")),
        Ok(Some(ImageDetail::Original))
    );
    assert_eq!(
        detail(serde_json::json!("high")),
        Ok(Some(ImageDetail::High))
    );
    // A parameter set to `null` is one left out.
    assert_eq!(detail(serde_json::Value::Null), Ok(None));
    assert_eq!(
        ReadInput::parse(serde_json::json!({"file_path": "/tmp/a.png"})).map(|input| input.detail),
        Ok(None)
    );
    assert_eq!(
        detail(serde_json::json!("low")),
        Err(
            "InputValidationError: Read failed due to the following issue:\nThe parameter `detail` is expected as one of \"high\", \"original\""
                .to_string()
        )
    );
    assert_eq!(ImageDetail::Original.as_str(), "original");
    assert_eq!(ImageDetail::High.as_str(), "high");
}

#[test]
fn messages_of_the_image_runtime_name_read() {
    assert_eq!(
        image_message(
            "view_image.detail only supports `high` or `original`; omit `detail` for default high resized behavior, got `low`"
        ),
        "Read.detail only supports `high` or `original`; omit `detail` for default high resized behavior, got `low`"
    );
    assert_eq!(
        image_message("unable to locate image at `/tmp/a.png`: not found"),
        "unable to locate image at `/tmp/a.png`: not found"
    );
    assert!(!IMAGES_UNSUPPORTED_MESSAGE.contains("view_image"));
}
