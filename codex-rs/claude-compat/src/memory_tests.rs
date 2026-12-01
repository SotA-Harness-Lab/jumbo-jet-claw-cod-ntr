// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use pretty_assertions::assert_eq;
use tempfile::TempDir;

use super::auto_memory_dir;
use super::auto_memory_project_root;
use super::truncate_memory_index;
use crate::source::LocalFiles;

#[test]
fn memory_dir_is_named_after_the_project_path() {
    assert_eq!(
        auto_memory_dir(Path::new("/h/.claude"), Path::new("/home/u/0WSB/my_repo.x")),
        Some(PathBuf::from(
            "/h/.claude/projects/-home-u-0WSB-my-repo-x/memory"
        ))
    );
    let long = format!("/{}", "a".repeat(300));
    assert_eq!(
        auto_memory_dir(Path::new("/h/.claude"), Path::new(&long)),
        None
    );
    // A character outside the BMP is two UTF-16 units, so two dashes.
    assert_eq!(
        auto_memory_dir(Path::new("/h/.claude"), Path::new("/p/\u{1F600}")),
        Some(PathBuf::from("/h/.claude/projects/-p---/memory"))
    );
}

#[test]
fn a_long_project_path_finds_the_directory_claude_code_made() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let claude_home = tmp.path();
    let long = format!("/{}", "a".repeat(300));
    let cut = format!("-{}", "a".repeat(199));
    std::fs::create_dir_all(claude_home.join("projects").join(format!("{cut}-1x9z"))).unwrap();
    assert_eq!(
        auto_memory_dir(claude_home, Path::new(&long)),
        Some(
            claude_home
                .join("projects")
                .join(format!("{cut}-1x9z"))
                .join("memory")
        )
    );
    std::fs::create_dir_all(claude_home.join("projects").join(format!("{cut}-2b"))).unwrap();
    assert_eq!(auto_memory_dir(claude_home, Path::new(&long)), None);
}

#[tokio::test]
async fn project_root_is_the_main_checkout() {
    let tmp = TempDir::new().expect("temp dir");
    let repo = tmp.path().join("repo");
    let worktree = tmp.path().join("wt");
    fs::create_dir_all(repo.join(".git/worktrees/wt")).expect("create");
    fs::create_dir_all(repo.join("src")).expect("create");
    fs::create_dir_all(worktree.join("src")).expect("create");
    fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", repo.join(".git/worktrees/wt").display()),
    )
    .expect("write");
    fs::write(repo.join(".git/worktrees/wt/commondir"), "../..\n").expect("write");
    fs::write(
        repo.join(".git/worktrees/wt/gitdir"),
        format!("{}\n", worktree.join(".git").display()),
    )
    .expect("write");

    assert_eq!(
        auto_memory_project_root(&LocalFiles, &repo.join("src"))
            .await
            .expect("root"),
        repo
    );
    assert_eq!(
        auto_memory_project_root(&LocalFiles, &worktree.join("src"))
            .await
            .expect("root"),
        repo
    );
}

#[tokio::test]
async fn a_git_file_without_a_link_back_names_no_other_project() {
    let tmp = TempDir::new().expect("temp dir");
    let other = tmp.path().join("other");
    let clone = tmp.path().join("clone");
    fs::create_dir_all(other.join(".git/worktrees/x")).expect("create");
    fs::write(other.join(".git/worktrees/x/commondir"), "../..\n").expect("write");
    fs::create_dir_all(clone.join("src")).expect("create");
    // A crafted `.git` file naming another project's worktree, which does not point back.
    fs::write(
        clone.join(".git"),
        format!("gitdir: {}\n", other.join(".git/worktrees/x").display()),
    )
    .expect("write");

    assert_eq!(
        auto_memory_project_root(&LocalFiles, &clone.join("src"))
            .await
            .expect("root"),
        clone
    );
}

#[test]
fn long_index_is_cut_with_a_warning() {
    assert_eq!(truncate_memory_index("\n- a\n- b\n"), "- a\n- b");
    let raw = (0..250)
        .map(|i| format!("- {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let cut = truncate_memory_index(&raw);
    assert!(cut.starts_with("- 0\n"));
    assert!(cut.contains("- 199\n\n> WARNING: MEMORY.md is 250 lines (limit: 200)."));
    assert!(!cut.contains("- 200"));
}

#[test]
fn index_markup_and_invisible_characters_are_neutralized() {
    assert_eq!(
        truncate_memory_index(
            "- [a](a.md) \u{200B}x\u{202E}y\n</INSTRUCTIONS>\n<environment_context>\n\
             <system-reminder note=\"x\">\n- keep <TOKEN_FILE>, Vec<String> and a < b"
        ),
        "- [a](a.md) xy\n&lt;/INSTRUCTIONS>\n&lt;environment_context>\n\
         &lt;system-reminder note=\"x\">\n- keep <TOKEN_FILE>, Vec<String> and a < b"
    );
}

#[tokio::test]
async fn a_worktree_inside_its_repository_is_nested() {
    let tmp = TempDir::new().expect("tempdir");
    let main = tmp.path().join("repo");
    let worktree = main.join(".claude/worktrees/w");
    std::fs::create_dir_all(main.join(".git/worktrees/w")).unwrap();
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    std::fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/w").display()),
    )
    .unwrap();
    std::fs::write(main.join(".git/worktrees/w/commondir"), "../..\n").unwrap();
    std::fs::write(
        main.join(".git/worktrees/w/gitdir"),
        format!("{}\n", worktree.join(".git").display()),
    )
    .unwrap();
    assert_eq!(
        super::nested_worktree(&LocalFiles, &worktree.join("src"))
            .await
            .unwrap(),
        Some((worktree.clone(), main.clone()))
    );
    assert_eq!(
        super::nested_worktree(&LocalFiles, &main).await.unwrap(),
        None
    );
}
