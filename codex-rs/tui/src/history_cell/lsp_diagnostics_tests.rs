// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::*;

fn text(lines: Vec<Line<'static>>) -> Vec<String> {
    lines.iter().map(ToString::to_string).collect()
}

#[test]
fn one_line_in_the_chat_and_the_diagnostics_in_the_transcript() {
    let cell = LspDiagnosticsCell::new(
        2,
        1,
        "a.rs:\n  ✘ [Line 3:5] mismatched types\n  ⚠ [Line 9:1] unused".to_string(),
    );
    assert_eq!(
        text(cell.display_lines(80)),
        vec!["• Found 2 new diagnostic issues in 1 file"]
    );
    assert_eq!(
        text(cell.transcript_lines(80)),
        vec![
            "• Found 2 new diagnostic issues in 1 file",
            "  a.rs:",
            "    ✘ [Line 3:5] mismatched types",
            "    ⚠ [Line 9:1] unused",
        ]
    );
    assert_eq!(
        text(LspDiagnosticsCell::new(1, 3, String::new()).display_lines(80)),
        vec!["• Found 1 new diagnostic issue in 3 files"]
    );
}
