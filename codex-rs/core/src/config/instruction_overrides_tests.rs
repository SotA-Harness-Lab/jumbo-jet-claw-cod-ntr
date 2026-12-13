// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;

#[test]
fn files_are_read_by_section_id() {
    let home = tempfile::tempdir().expect("tempdir");
    let mut warnings = Vec::new();
    assert!(load(home.path(), &mut warnings).is_empty());

    let dir = home.path().join(PROMPT_SECTIONS_DIR);
    std::fs::create_dir_all(dir.join("broken.md")).expect("directory");
    std::fs::write(dir.join("personality.md"), "# Personality\n\nBe brief.\n").expect("write");
    std::fs::write(dir.join("notes.txt"), "not a section").expect("write");
    let overrides = load(home.path(), &mut warnings);

    assert_eq!(overrides.ids().collect::<Vec<_>>(), vec!["personality"]);
    assert_eq!(
        overrides.apply("# Personality\n\nBe kind.\n"),
        "# Personality\n\nBe brief.\n"
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("broken.md"), "{warnings:?}");
}
