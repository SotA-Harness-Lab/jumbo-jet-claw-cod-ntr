// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use pretty_assertions::assert_eq;
use tempfile::TempDir;

use super::RuleFile;
use super::glob_matches;
use super::load_rules;
use super::rule_globs;
use crate::source::LocalFiles;

fn globs(frontmatter: &str) -> Option<Vec<String>> {
    rule_globs(frontmatter)
}

#[test]
fn reads_paths_in_every_accepted_form() {
    assert_eq!(
        globs("paths: [\"**/*.ipynb\"]\n"),
        Some(vec!["**/*.ipynb".into()])
    );
    assert_eq!(
        globs("paths: src/**, docs/*.md\n"),
        Some(vec!["src".into(), "docs/*.md".into()])
    );
    assert_eq!(
        globs("paths:\n  - \"src/**/*.{ts,tsx}\"\n  - lib/{a,b}/**\n"),
        Some(vec![
            "src/**/*.ts".into(),
            "src/**/*.tsx".into(),
            "lib/a".into(),
            "lib/b".into(),
        ])
    );
    // Unquoted globs are not valid YAML and are still read.
    assert_eq!(
        globs("paths: **/*.rs, *.md\n"),
        Some(vec!["**/*.rs".into(), "*.md".into()])
    );
}

#[test]
fn too_many_brace_groups_are_left_to_the_glob_matcher() {
    let pattern = "{a,b}".repeat(30);
    let globs = globs(&format!("paths: \"{pattern}.rs\"\n"));

    assert_eq!(globs, Some(vec![format!("{pattern}.rs")]));
    let globs = globs.unwrap_or_default();
    let file = format!("/repo/{}.rs", "ab".repeat(15));
    assert!(glob_matches(&globs, Path::new("/repo"), Path::new(&file)));
    assert!(!glob_matches(
        &globs,
        Path::new("/repo"),
        Path::new("/repo/c.rs")
    ));
}

#[test]
fn a_rule_without_real_globs_is_unconditional() {
    assert_eq!(globs("description: x\n"), None);
    assert_eq!(globs("paths: \"**\"\n"), None);
    assert_eq!(globs("paths: []\n"), None);
}

#[test]
fn matches_globs_like_gitignore_patterns() {
    let base = Path::new("/repo");
    let notebook = vec!["**/*.ipynb".to_string()];
    assert!(glob_matches(
        &notebook,
        base,
        Path::new("/repo/a/b/x.ipynb")
    ));
    assert!(glob_matches(&notebook, base, Path::new("/repo/x.ipynb")));
    assert!(!glob_matches(&notebook, base, Path::new("/repo/x.py")));
    assert!(!glob_matches(
        &notebook,
        base,
        Path::new("/elsewhere/x.ipynb")
    ));

    // A directory pattern covers everything below it.
    let source = vec!["src".to_string()];
    assert!(glob_matches(
        &source,
        base,
        Path::new("/repo/src/deep/main.rs")
    ));
    assert!(!glob_matches(
        &source,
        base,
        Path::new("/repo/tests/main.rs")
    ));
}

#[test]
fn a_malformed_glob_leaves_the_others_working() {
    let base = Path::new("/repo");
    let globs = vec![
        "src/**/*.rs".to_string(),
        "docs/{draft".to_string(),
        "[z-a]".to_string(),
    ];
    assert!(glob_matches(&globs, base, Path::new("/repo/src/a.rs")));
    assert!(!glob_matches(&globs, base, Path::new("/repo/docs/x.md")));
}

#[tokio::test]
async fn loads_rules_by_name_with_their_globs() {
    let dir = TempDir::new().expect("temp dir");
    let rules = dir.path().join("rules");
    std::fs::create_dir_all(rules.join("nested")).expect("create rules");
    std::fs::write(rules.join("b.md"), "---\npaths: \"*.py\"\n---\n\npython\n").expect("write");
    std::fs::write(rules.join("a.md"), "<!-- note -->\nalways\n").expect("write");
    std::fs::write(rules.join("nested/c.md"), "nested").expect("write");
    std::fs::write(rules.join("empty.md"), "---\npaths: x\n---\n\n").expect("write");
    std::fs::write(rules.join("notes.txt"), "not a rule").expect("write");

    assert_eq!(
        load_rules(&LocalFiles, &rules).await.expect("load rules"),
        vec![
            RuleFile {
                path: rules.join("a.md"),
                globs: None,
                content: "always".to_string(),
            },
            RuleFile {
                path: rules.join("b.md"),
                globs: Some(vec!["*.py".to_string()]),
                content: "python".to_string(),
            },
            RuleFile {
                path: rules.join("nested/c.md"),
                globs: None,
                content: "nested".to_string(),
            },
        ]
    );
    assert_eq!(
        load_rules(&LocalFiles, &dir.path().join("missing"))
            .await
            .expect("missing directory"),
        Vec::new()
    );
}

/// Files listed in a fixed order, which the loader sorts by name.
struct Listed(Vec<(&'static str, Vec<(&'static str, bool)>)>);

impl crate::FileSource for Listed {
    fn read<'a>(&'a self, path: &'a Path) -> crate::source::SourceFuture<'a, Option<String>> {
        let name = path.display().to_string();
        Box::pin(async move { Ok(Some(format!("rule {name}"))) })
    }

    fn list<'a>(
        &'a self,
        dir: &'a Path,
    ) -> crate::source::SourceFuture<'a, Vec<(std::path::PathBuf, bool)>> {
        let entries = self
            .0
            .iter()
            .find(|(listed, _)| Path::new(listed) == dir)
            .map(|(_, entries)| {
                entries
                    .iter()
                    .map(|(name, is_dir)| (dir.join(name), *is_dir))
                    .collect()
            })
            .unwrap_or_default();
        Box::pin(async move { Ok(entries) })
    }
}

#[tokio::test]
async fn a_subfolder_s_rules_come_in_its_place() {
    let source = Listed(vec![
        ("/r", vec![("z.md", false), ("sub", true), ("a.md", false)]),
        ("/r/sub", vec![("y.md", false), ("b.md", false)]),
    ]);
    let order = load_rules(&source, Path::new("/r"))
        .await
        .expect("load rules")
        .into_iter()
        .map(|rule| rule.path)
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        ["/r/a.md", "/r/sub/b.md", "/r/sub/y.md", "/r/z.md"]
            .map(std::path::PathBuf::from)
            .to_vec()
    );
}
