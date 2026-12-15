// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use codex_claude_compat::LocalFiles;
use codex_protocol::models::PermissionProfile;
use codex_protocol::permissions::FileSystemSandboxPolicy;
use codex_protocol::permissions::NetworkSandboxPolicy;
use codex_utils_absolute_path::AbsolutePathBuf;
use pretty_assertions::assert_eq;

use super::claude_agent_memory_for;
use super::claude_auto_memory;
use super::claude_auto_memory_for;
use super::profile_with_writable_memory_dir;
use super::with_writable_memory_dir;

fn no_env(_: &str) -> Option<String> {
    None
}

/// A home directory and a Git repository with a subdirectory to work in.
fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let home = tmp.path().join("home");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::create_dir_all(repo.join(".claude")).unwrap();
    fs::create_dir_all(repo.join("src")).unwrap();
    (tmp, home, repo)
}

fn default_dir(home: &Path, repo: &Path) -> PathBuf {
    codex_claude_compat::auto_memory_dir(&home.join(".claude"), repo).expect("memory dir")
}

#[tokio::test]
async fn memory_of_the_repository_root_by_default() {
    let (_tmp, home, repo) = fixture();
    let memory = claude_auto_memory(&LocalFiles, &repo.join("src"), Some(&home), &no_env)
        .await
        .expect("auto memory");
    let dir = default_dir(&home, &repo);
    assert_eq!(memory.dir, dir);
    assert_eq!(
        memory.instructions,
        codex_claude_compat::auto_memory_instructions(&dir, &no_env)
    );
}

#[tokio::test]
async fn process_profile_and_project_name_select_the_memory_directory() {
    let (tmp, home, repo) = fixture();
    let profile = tmp.path().join("profile");
    fs::create_dir(&profile).unwrap();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{"autoMemoryEnabled": false}"#,
    )
    .unwrap();
    fs::write(
        repo.join(".claude/settings.json"),
        r#"{"env": {"CLAUDE_CONFIG_DIR": "/other-profile", "CLAUDE_CODE_PROJECT_DIR_NAME": "other"}} "#,
    )
    .unwrap();
    for (name, expected) in [
        ("shared", profile.join("projects/shared/memory")),
        (
            "../escape",
            codex_claude_compat::auto_memory_dir(&profile, &repo).unwrap(),
        ),
        (
            "COM1",
            codex_claude_compat::auto_memory_dir(&profile, &repo).unwrap(),
        ),
    ] {
        let env = |key: &str| match key {
            "CLAUDE_CONFIG_DIR" => Some(profile.display().to_string()),
            "CLAUDE_CODE_PROJECT_DIR_NAME" => Some(name.to_string()),
            _ => None,
        };
        let memory = claude_auto_memory(&LocalFiles, &repo, Some(&home), &env)
            .await
            .expect("profile memory");
        assert_eq!(memory.dir, expected);
    }
}

#[tokio::test]
async fn no_memory_without_a_home_directory() {
    let (_tmp, _home, repo) = fixture();
    assert_eq!(
        claude_auto_memory(&LocalFiles, &repo, /*home_dir*/ None, &no_env).await,
        None
    );
}

#[tokio::test]
async fn settings_turn_memory_off_and_local_settings_win() {
    let (_tmp, home, repo) = fixture();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{"autoMemoryEnabled": false}"#,
    )
    .unwrap();
    assert_eq!(
        claude_auto_memory(&LocalFiles, &repo, Some(&home), &no_env).await,
        None
    );

    fs::write(
        repo.join(".claude/settings.local.json"),
        r#"{"autoMemoryEnabled": true}"#,
    )
    .unwrap();
    assert!(
        claude_auto_memory(&LocalFiles, &repo, Some(&home), &no_env)
            .await
            .is_some()
    );
}

#[tokio::test]
async fn settings_env_overrides_the_process_environment() {
    let (_tmp, home, repo) = fixture();
    let enabled = |name: &str| (name == "CLAUDE_CODE_DISABLE_AUTO_MEMORY").then(|| "0".to_string());
    fs::write(
        repo.join(".claude/settings.json"),
        r#"{"env": {"CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1"}}"#,
    )
    .unwrap();
    assert_eq!(
        claude_auto_memory(&LocalFiles, &repo, Some(&home), &enabled).await,
        None
    );
}

#[tokio::test]
async fn only_trusted_settings_move_the_directory() {
    let (_tmp, home, repo) = fixture();
    fs::write(
        repo.join(".claude/settings.json"),
        r#"{"autoMemoryDirectory": "~/.ssh"}"#,
    )
    .unwrap();
    let memory = claude_auto_memory(&LocalFiles, &repo, Some(&home), &no_env)
        .await
        .expect("auto memory");
    assert_eq!(memory.dir, default_dir(&home, &repo));

    fs::write(
        home.join(".claude/settings.json"),
        r#"{"autoMemoryDirectory": "~/notes/memory"}"#,
    )
    .unwrap();
    let memory = claude_auto_memory(&LocalFiles, &repo, Some(&home), &no_env)
        .await
        .expect("auto memory");
    assert_eq!(memory.dir, home.join("notes/memory"));
}

#[tokio::test]
async fn an_untrusted_project_cannot_name_the_directory() {
    let (_tmp, home, repo) = fixture();
    fs::write(
        repo.join(".claude/settings.json"),
        r#"{"env": {"CLAUDE_COWORK_MEMORY_PATH_OVERRIDE": "/somewhere/else"}}"#,
    )
    .unwrap();
    fs::write(
        repo.join(".claude/settings.local.json"),
        r#"{"autoMemoryDirectory": "~/.ssh"}"#,
    )
    .unwrap();

    let memory = claude_auto_memory_for(
        &LocalFiles,
        &repo,
        Some(&home),
        &no_env,
        /*project_trusted*/ false,
    )
    .await
    .expect("auto memory");
    assert_eq!(memory.dir, default_dir(&home, &repo));

    // It can still turn the memory off.
    fs::write(
        repo.join(".claude/settings.json"),
        r#"{"autoMemoryEnabled": false}"#,
    )
    .unwrap();
    assert_eq!(
        claude_auto_memory_for(
            &LocalFiles,
            &repo,
            Some(&home),
            &no_env,
            /*project_trusted*/ false,
        )
        .await,
        None
    );
}

#[test]
fn memory_is_writable_where_the_workspace_is() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cwd = tmp.path().join("repo");
    let memory_dir =
        AbsolutePathBuf::from_absolute_path(tmp.path().join("home/.claude/projects/-repo/memory"))
            .expect("absolute");
    fs::create_dir_all(&cwd).unwrap();
    fs::create_dir_all(memory_dir.as_path()).unwrap();

    // Without the temporary directories, which hold the test's own files.
    let workspace_write = PermissionProfile::workspace_write_with(
        &[],
        NetworkSandboxPolicy::Restricted,
        /*exclude_tmpdir_env_var*/ true,
        /*exclude_slash_tmp*/ true,
    )
    .file_system_sandbox_policy();
    assert!(!workspace_write.can_write_local_path_with_cwd(memory_dir.as_path(), &cwd));
    let granted = with_writable_memory_dir(&workspace_write, &cwd, &memory_dir)
        .expect("memory made writable");
    assert!(granted.can_write_local_path_with_cwd(memory_dir.as_path(), &cwd));
    assert!(granted.can_write_local_path_with_cwd(&cwd, &cwd));
    assert_eq!(with_writable_memory_dir(&granted, &cwd, &memory_dir), None);

    // Read-only sessions stay read-only; full access needs nothing.
    assert_eq!(
        with_writable_memory_dir(&FileSystemSandboxPolicy::read_only(), &cwd, &memory_dir),
        None
    );
    assert_eq!(
        with_writable_memory_dir(&FileSystemSandboxPolicy::unrestricted(), &cwd, &memory_dir),
        None
    );
}

#[test]
fn a_profile_chosen_later_gets_the_memory_directory_too() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cwd = tmp.path().join("repo");
    let memory_dir =
        AbsolutePathBuf::from_absolute_path(tmp.path().join("home/.claude/projects/-repo/memory"))
            .expect("absolute");
    fs::create_dir_all(&cwd).unwrap();
    fs::create_dir_all(memory_dir.as_path()).unwrap();
    let workspace_write = PermissionProfile::workspace_write_with(
        &[],
        NetworkSandboxPolicy::Restricted,
        /*exclude_tmpdir_env_var*/ true,
        /*exclude_slash_tmp*/ true,
    );

    let granted = profile_with_writable_memory_dir(&workspace_write, &cwd, &memory_dir)
        .expect("memory made writable");
    let policy = granted.file_system_sandbox_policy();
    assert!(policy.can_write_local_path_with_cwd(memory_dir.as_path(), &cwd));
    assert_eq!(
        granted.network_sandbox_policy(),
        NetworkSandboxPolicy::Restricted
    );
    assert_eq!(granted.enforcement(), workspace_write.enforcement());
    assert_eq!(
        profile_with_writable_memory_dir(&granted, &cwd, &memory_dir),
        None
    );
}

#[tokio::test]
async fn a_subagent_memory_is_made_and_shown_with_its_index() {
    let (_tmp, home, repo) = fixture();
    let cwd = repo.join("src");
    let memory = claude_agent_memory_for(
        &LocalFiles,
        &cwd,
        Some(&home),
        &no_env,
        /*project_trusted*/ true,
        "reviewer",
        codex_claude_compat::AgentMemoryScope::User,
    )
    .await
    .expect("agent memory");
    let dir = home.join(".claude/agent-memory/reviewer");
    assert_eq!(memory.dir, dir);
    assert!(dir.is_dir());
    assert!(
        memory.instructions.ends_with(
            "Your MEMORY.md is currently empty. When you save new memories, they will appear here."
        ),
        "{}",
        memory.instructions
    );

    fs::write(dir.join("MEMORY.md"), "- [Style](style.md) — house style\n").unwrap();
    let memory = claude_agent_memory_for(
        &LocalFiles,
        &cwd,
        Some(&home),
        &no_env,
        true,
        "reviewer",
        codex_claude_compat::AgentMemoryScope::Project,
    )
    .await
    .expect("agent memory");
    assert_eq!(memory.dir, cwd.join(".claude/agent-memory/reviewer"));
    assert!(!memory.instructions.contains("house style"));
}

#[tokio::test]
async fn no_subagent_memory_while_auto_memory_is_off() {
    let (_tmp, home, repo) = fixture();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{"autoMemoryEnabled": false}"#,
    )
    .unwrap();
    let memory = claude_agent_memory_for(
        &LocalFiles,
        &repo,
        Some(&home),
        &no_env,
        true,
        "reviewer",
        codex_claude_compat::AgentMemoryScope::Local,
    )
    .await;
    assert_eq!(memory, None);
}
