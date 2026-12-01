// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::format_file_size;
use super::tool_use_error;

#[test]
fn file_sizes_read_as_in_claude_code() {
    assert_eq!(format_file_size(512), "512 bytes");
    assert_eq!(format_file_size(256 * 1024), "256KB");
    assert_eq!(format_file_size(1536), "1.5KB");
    assert_eq!(format_file_size(3 * 1024 * 1024), "3MB");
    assert_eq!(format_file_size(5 * 1024 * 1024 * 1024 / 2), "2.5GB");
}

#[test]
fn rejected_input_is_wrapped() {
    assert_eq!(
        tool_use_error("No changes"),
        "<tool_use_error>No changes</tool_use_error>"
    );
}

#[test]
fn a_missing_path_suggests_the_folder_left_out_then_another_extension() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = std::fs::canonicalize(tmp.path()).expect("canonical");
    let cwd = root.join("repo");
    std::fs::create_dir_all(cwd.join("src")).expect("create");
    std::fs::write(cwd.join("src/main.rs"), "").expect("write");
    std::fs::write(cwd.join("src/lib.ts"), "").expect("write");

    // The model wrote the path without the repository's folder.
    assert_eq!(
        super::path_suggestion(&root.join("src/main.rs"), &cwd, true),
        Some(cwd.join("src/main.rs").display().to_string())
    );
    // Inside the working directory: a file of the same name with another extension.
    assert_eq!(
        super::path_suggestion(&cwd.join("src/lib.rs"), &cwd, true),
        Some("lib.ts".to_string())
    );
    assert_eq!(
        super::path_suggestion(&cwd.join("src/lib.rs"), &cwd, false),
        None
    );
    assert_eq!(
        super::path_suggestion(&cwd.join("src/none.rs"), &cwd, true),
        None
    );
    assert_eq!(
        super::with_suggestion(
            "File does not exist.".to_string(),
            Some("lib.ts".to_string())
        ),
        "File does not exist. Did you mean lib.ts?"
    );
}
