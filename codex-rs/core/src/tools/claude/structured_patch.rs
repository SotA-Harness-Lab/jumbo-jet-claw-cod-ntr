// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `structuredPatch` of the `Write` and `Edit` results that `PostToolUse` hooks receive: the
//! change as the hunks of a line diff with three lines of context, as Claude Code builds them
//! with jsdiff's `structuredPatch`.

use serde_json::Value;
use serde_json::json;
use similar::ChangeTag;
use similar::TextDiff;

/// Lines of context around each change, Claude Code's `CONTEXT_LINES`.
const CONTEXT_LINES: usize = 3;

/// The hunks that turn `old` into `new`: `oldStart`, `oldLines`, `newStart`, `newLines` and
/// `lines`, each line led by ` `, `-` or `+` and without its line break. Line numbers start at
/// 1; a side with no lines in the hunk gives the line before it, as jsdiff does.
pub(super) fn structured_patch(old: &str, new: &str) -> Value {
    let diff = TextDiff::from_lines(old, new);
    let hunks = diff
        .grouped_ops(CONTEXT_LINES)
        .iter()
        .filter_map(|group| {
            let first = group.first()?;
            let last = group.last()?;
            let old_range = first.old_range().start..last.old_range().end;
            let new_range = first.new_range().start..last.new_range().end;
            let lines = group
                .iter()
                .flat_map(|op| diff.iter_changes(op))
                .map(|change| {
                    let sign = match change.tag() {
                        ChangeTag::Equal => ' ',
                        ChangeTag::Delete => '-',
                        ChangeTag::Insert => '+',
                    };
                    let text = change.value();
                    let text = text.strip_suffix('\n').unwrap_or(text);
                    let text = text.strip_suffix('\r').unwrap_or(text);
                    format!("{sign}{text}")
                })
                .collect::<Vec<_>>();
            let start = |range: &std::ops::Range<usize>| {
                if range.is_empty() {
                    range.start
                } else {
                    range.start + 1
                }
            };
            Some(json!({
                "oldStart": start(&old_range),
                "oldLines": old_range.len(),
                "newStart": start(&new_range),
                "newLines": new_range.len(),
                "lines": lines,
            }))
        })
        .collect::<Vec<_>>();
    Value::Array(hunks)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::structured_patch;

    #[test]
    fn hunks_have_three_lines_of_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n";
        let new = "1\n2\n3\n4\nfive\n6\n7\n8\n";
        assert_eq!(
            structured_patch(old, new),
            json!([{
                "oldStart": 2, "oldLines": 7, "newStart": 2, "newLines": 7,
                "lines": [" 2", " 3", " 4", "-5", "+five", " 6", " 7", " 8"],
            }])
        );
        assert_eq!(structured_patch(old, old), json!([]));
        assert_eq!(
            structured_patch("", "a\n"),
            json!([{
                "oldStart": 0, "oldLines": 0, "newStart": 1, "newLines": 1, "lines": ["+a"],
            }])
        );
    }
}
