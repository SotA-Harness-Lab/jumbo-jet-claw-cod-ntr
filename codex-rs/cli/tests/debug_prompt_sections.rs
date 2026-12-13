// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use anyhow::Result;
use tempfile::TempDir;

fn run(codex_home: &TempDir, args: &[&str]) -> Result<(bool, String, String)> {
    let output = assert_cmd::Command::new(codex_utils_cargo_bin::cargo_bin("jjcn")?)
        .env("CODEX_HOME", codex_home.path())
        .args(["debug", "prompt-sections", "--model", "gpt-5.5"])
        .args(args)
        .output()?;
    Ok((
        output.status.success(),
        String::from_utf8(output.stdout)?,
        String::from_utf8(output.stderr)?,
    ))
}

#[test]
fn a_printed_section_saved_to_its_file_is_listed_as_replaced() -> Result<()> {
    let codex_home = TempDir::new()?;
    let (ok, list, stderr) = run(&codex_home, &[])?;
    assert!(ok, "{stderr}");
    assert!(list.contains("\npersonality\t-\t# Personality\n"), "{list}");

    let (ok, text, stderr) = run(&codex_home, &["personality"])?;
    assert!(ok, "{stderr}");
    assert!(text.starts_with("# Personality\n"), "{text}");

    let dir = codex_home.path().join("prompt-sections");
    std::fs::create_dir(&dir)?;
    std::fs::write(dir.join("personality.md"), "# Personality\n\nBe brief.\n")?;
    let (ok, list, stderr) = run(&codex_home, &[])?;
    assert!(ok, "{stderr}");
    assert!(
        list.contains("\npersonality\treplaced\t# Personality\n"),
        "{list}"
    );

    let (ok, _, stderr) = run(&codex_home, &["no-such-section"])?;
    assert!(!ok);
    assert!(stderr.contains("no-such-section"), "{stderr}");
    Ok(())
}
