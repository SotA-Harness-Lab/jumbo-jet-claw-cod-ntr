// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::encoded_content;

#[test]
fn content_is_written_as_given_in_utf8() {
    assert_eq!(encoded_content(None, "a\r\nb"), b"a\r\nb".to_vec());
    // A file that is not UTF-8 is overwritten in UTF-8.
    assert_eq!(
        encoded_content(Some(&b"caf\xe9\n"[..]), "caf\u{e9}\n"),
        "caf\u{e9}\n".as_bytes().to_vec()
    );
}

#[test]
fn a_utf16_file_stays_utf16_with_its_byte_order_mark() {
    let expected = vec![0xFF, 0xFE, b'h', 0, b'i', 0, b'\n', 0];
    assert_eq!(
        encoded_content(Some(&[0xFF, 0xFE, b'x', 0][..]), "hi\n"),
        expected
    );
    // Content that starts with the mark itself does not get a second one.
    assert_eq!(
        encoded_content(Some(&[0xFF, 0xFE][..]), "\u{feff}hi\n"),
        expected
    );
}
