// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use codex_claude_compat::PermissionRules;
use codex_claude_compat::RuleSource;
use codex_claude_compat::tools::edit::apply_edit;
use codex_claude_compat::tools::patch::add_file_patch;
use codex_claude_compat::tools::patch::update_file_patch;
use codex_exec_server::LOCAL_FS;
use codex_tools::ToolName;
use codex_utils_path_uri::PathUri;
use pretty_assertions::assert_eq;
use serde_json::json;

use super::ToolSwap;
use super::bash::exec_command_arguments_for_test;
use super::edit;
use super::environment::EnvironmentSelector;
use super::files;
use super::notebook_edit;
use super::permissions::remove_tools_denied_by;
use super::read;
use super::shell_cwd::NextCwd;
use super::shell_cwd::next_cwd;
use super::write;
use super::written_file_path;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::handlers::ApplyPatchHandler;
use crate::tools::handlers::ViewImageHandler;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolRegistry;

#[test]
fn bash_calls_become_one_shot_or_background_exec_commands() {
    let max_tokens = crate::unified_exec::resolve_max_tokens(None);
    assert_eq!(
        exec_command_arguments_for_test(r#"{"command":"ls","description":"List"}"#, false),
        json!({ "cmd": "ls", "max_output_tokens": max_tokens, "timeout_ms": 120_000 })
    );
    assert_eq!(
        exec_command_arguments_for_test(r#"{"command":"ls","timeout":9000000}"#, false),
        json!({ "cmd": "ls", "max_output_tokens": max_tokens, "timeout_ms": 600_000 })
    );
    assert_eq!(
        exec_command_arguments_for_test(r#"{"command":"make","run_in_background":true}"#, true),
        json!({ "cmd": "make", "max_output_tokens": max_tokens, "yield_time_ms": 1_000 })
    );
    assert_eq!(
        exec_command_arguments_for_test(
            r#"{"command":"curl x","description":"Fetch x","dangerouslyDisableSandbox":true}"#,
            false
        ),
        json!({
            "cmd": "curl x",
            "max_output_tokens": max_tokens,
            "timeout_ms": 120_000,
            "sandbox_permissions": "require_escalated",
            "justification": "Fetch x",
        })
    );
}

#[test]
fn file_tools_replace_apply_patch_and_view_image() {
    let mut registry = ToolRegistry::from_tools([
        Arc::new(ApplyPatchHandler::default()) as Arc<dyn CoreToolRuntime>,
        Arc::new(ViewImageHandler::default()) as Arc<dyn CoreToolRuntime>,
    ]);
    let mut swap = ToolSwap::new(&mut registry);
    read::install(&mut swap, EnvironmentSelector::default());
    write::install(&mut swap, EnvironmentSelector::default());
    edit::install(&mut swap, EnvironmentSelector::default());
    let names = registry
        .tool_names_for_test()
        .into_iter()
        .map(|name| name.name)
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["Edit", "Read", "Write"]);
    assert!(registry.tool(&ToolName::plain("apply_patch")).is_none());
}

#[test]
fn tools_denied_as_a_whole_are_not_offered() {
    let mut registry = ToolRegistry::from_tools([
        Arc::new(ApplyPatchHandler::default()) as Arc<dyn CoreToolRuntime>,
        Arc::new(ViewImageHandler::default()) as Arc<dyn CoreToolRuntime>,
    ]);
    let mut swap = ToolSwap::new(&mut registry);
    read::install(&mut swap, EnvironmentSelector::default());
    write::install(&mut swap, EnvironmentSelector::default());
    edit::install(&mut swap, EnvironmentSelector::default());
    let rules = PermissionRules::new(
        &[(
            RuleSource::Local,
            json!({ "permissions": { "deny": ["Writ*", "Edit(src/**)"], "ask": ["Read"] } }),
        )],
        None,
        None,
        None,
    );
    remove_tools_denied_by(&rules, &mut registry);
    let names = registry
        .tool_names_for_test()
        .into_iter()
        .map(|name| name.name)
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["Edit", "Read"]);
}

#[tokio::test]
async fn edits_reach_the_file_through_apply_patch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("notes.txt");
    let original = "first\r\n*** End Patch\r\nsecond\r\nthird\r\n";
    std::fs::write(&path, original).expect("write file");
    let cwd = PathUri::from_host_native_path(dir.path()).expect("cwd");
    let native = path.to_string_lossy().to_string();

    let normalized = original.replace("\r\n", "\n");
    let updated = apply_edit(Some(normalized.as_str()), "second\n", "2nd\nadded\n", false)
        .expect("edit applies");
    let patch = update_file_patch(&native, original, &updated).expect("a change");
    codex_apply_patch::apply_patch(
        &patch,
        &cwd,
        &mut Vec::new(),
        &mut Vec::new(),
        LOCAL_FS.as_ref(),
        /*sandbox*/ None,
    )
    .await
    .expect("patch applies");
    assert_eq!(
        std::fs::read_to_string(&path).expect("read file"),
        "first\r\n*** End Patch\r\n2nd\r\nadded\r\nthird\r\n"
    );

    let created = dir.path().join("sub/new.txt");
    codex_apply_patch::apply_patch(
        &add_file_patch(&created.to_string_lossy(), "a\nb"),
        &cwd,
        &mut Vec::new(),
        &mut Vec::new(),
        LOCAL_FS.as_ref(),
        /*sandbox*/ None,
    )
    .await
    .expect("patch applies");
    assert_eq!(
        std::fs::read_to_string(&created).expect("read file"),
        "a\nb\n"
    );
}

#[test]
fn the_file_a_write_or_edit_wrote_is_found_for_its_post_tool_use_hooks() {
    assert_eq!(
        written_file_path("Write", r#"{"file_path":"/a.rs","content":"x"}"#),
        Some("/a.rs".to_string())
    );
    assert_eq!(
        written_file_path(
            "Edit",
            r#"{"file_path":"/b.rs","old_string":"x","new_string":"y"}"#
        ),
        Some("/b.rs".to_string())
    );
    assert_eq!(written_file_path("Read", r#"{"file_path":"/a.rs"}"#), None);
}

#[test]
fn a_bash_call_that_did_not_move_keeps_the_directory_carried_over() {
    let project = std::path::Path::new("/w/link");
    let physical = Some(std::path::Path::new("/w/real"));
    let sub = std::path::Path::new("/w/real/crates/foo");
    // `cd crates/foo && cargo check` and `git log` sent together: `git log` ends where it
    // started, after the `cd` was recorded, and leaves it in place.
    assert_eq!(
        next_cwd(None, project, physical, std::path::Path::new("/w/real")),
        NextCwd::Unchanged
    );
    assert_eq!(
        next_cwd(Some(sub), project, physical, sub),
        NextCwd::Unchanged
    );
    assert_eq!(
        next_cwd(None, project, physical, sub),
        NextCwd::Carry(sub.to_path_buf())
    );
    assert_eq!(
        next_cwd(
            Some(sub),
            project,
            physical,
            std::path::Path::new("/w/link")
        ),
        NextCwd::Project
    );
    assert_eq!(
        next_cwd(Some(sub), project, physical, std::path::Path::new("/tmp")),
        NextCwd::Reset
    );
}

#[tokio::test]
async fn file_tool_hooks_get_an_absolute_file_path() {
    let (session, turn) = make_session_and_context().await;
    let session = Arc::new(session);
    let turn = Arc::new(turn);
    let invocation = |file_path: &str| ToolInvocation {
        session: Arc::clone(&session),
        step_context: StepContext::for_test(Arc::clone(&turn)),
        turn: Arc::clone(&turn),
        cancellation_token: tokio_util::sync::CancellationToken::new(),
        tracker: Arc::new(tokio::sync::Mutex::new(
            crate::turn_diff_tracker::TurnDiffTracker::new(),
        )),
        call_id: "call-read".into(),
        tool_name: ToolName::plain("Read"),
        source: crate::tools::context::ToolCallSource::Direct,
        payload: ToolPayload::Function {
            arguments: json!({ "file_path": file_path, "limit": 5 }).to_string(),
        },
        native_call: None,
        environments: Default::default(),
    };

    let payload = files::pre_tool_use_payload(&invocation("secrets/.env")).expect("payload");
    let file_path = payload.tool_input["file_path"]
        .as_str()
        .expect("file_path")
        .to_string();
    assert!(
        std::path::Path::new(&file_path).is_absolute(),
        "{file_path}"
    );
    assert!(file_path.ends_with("secrets/.env"), "{file_path}");
    assert_eq!(payload.tool_input["limit"], json!(5));
    assert_eq!(payload.tool_name.name(), "Read");

    let absolute = std::env::temp_dir()
        .join("a.txt")
        .to_string_lossy()
        .to_string();
    let payload = files::pre_tool_use_payload(&invocation(&absolute)).expect("payload");
    assert_eq!(payload.tool_input["file_path"], json!(absolute));
}

fn file_tools() -> ToolRegistry {
    let mut registry = ToolRegistry::from_tools([
        Arc::new(ApplyPatchHandler::default()) as Arc<dyn CoreToolRuntime>
    ]);
    let mut swap = ToolSwap::new(&mut registry);
    write::install(&mut swap, EnvironmentSelector::default());
    edit::install(&mut swap, EnvironmentSelector::default());
    notebook_edit::install(&mut swap, EnvironmentSelector::default());
    registry
}

fn file_tool(registry: &ToolRegistry, tool: &str) -> Arc<dyn CoreToolRuntime> {
    registry
        .tool(&ToolName::plain(tool))
        .unwrap_or_else(|| panic!("{tool} is registered"))
}

/// A call of `tool` with `arguments`, in a session that has read no file.
async fn file_call(tool: &str, arguments: serde_json::Value) -> ToolInvocation {
    let (session, turn) = make_session_and_context().await;
    let turn = Arc::new(turn);
    ToolInvocation {
        session: Arc::new(session),
        step_context: StepContext::for_test(Arc::clone(&turn)),
        turn,
        cancellation_token: tokio_util::sync::CancellationToken::new(),
        tracker: Arc::new(tokio::sync::Mutex::new(
            crate::turn_diff_tracker::TurnDiffTracker::new(),
        )),
        call_id: "call-file".into(),
        tool_name: ToolName::plain(tool),
        source: crate::tools::context::ToolCallSource::Direct,
        payload: ToolPayload::Function {
            arguments: arguments.to_string(),
        },
        native_call: None,
        environments: Default::default(),
    }
}

#[tokio::test]
async fn the_patch_of_a_file_tool_is_worked_out_without_running_the_call() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "one\ntwo\n").expect("write file");
    let native = path.to_string_lossy().to_string();
    let registry = file_tools();

    // The session never read the file, so the call itself is refused; the patch it would
    // hand `apply_patch` is worked out all the same, from the file as it is.
    let call = file_call(
        "Edit",
        json!({ "file_path": native, "old_string": "two", "new_string": "2" }),
    )
    .await;
    let target = files::FileTarget::resolve(&call, &native).expect("file");
    let payload = file_tool(&registry, "Edit")
        .delegated_payload(&call)
        .await
        .expect("the patch is worked out");
    assert_eq!(
        payload,
        Some(ToolPayload::Custom {
            input: update_file_patch(&target.native_path(), "one\ntwo\n", "one\n2\n")
                .expect("a change"),
        })
    );
    // Nothing was written, and the file does not count as read.
    assert_eq!(
        std::fs::read_to_string(&path).expect("read file"),
        "one\ntwo\n"
    );
    assert!(
        super::file_state::ReadFiles::of(&call.session)
            .get(&target.key())
            .is_none()
    );

    // An edit the file does not allow has no patch.
    let call = file_call(
        "Edit",
        json!({ "file_path": native, "old_string": "three", "new_string": "3" }),
    )
    .await;
    assert!(
        file_tool(&registry, "Edit")
            .delegated_payload(&call)
            .await
            .is_err()
    );

    // `Write` gives the patch that creates a file, and none for content the file has.
    let new = dir.path().join("new.txt").to_string_lossy().to_string();
    let call = file_call("Write", json!({ "file_path": new, "content": "a\n" })).await;
    let target = files::FileTarget::resolve(&call, &new).expect("file");
    assert_eq!(
        file_tool(&registry, "Write")
            .delegated_payload(&call)
            .await
            .expect("the patch is worked out"),
        Some(ToolPayload::Custom {
            input: add_file_patch(&target.native_path(), "a\n"),
        })
    );
    assert!(!std::path::Path::new(&new).exists());
    let call = file_call(
        "Write",
        json!({ "file_path": native, "content": "one\ntwo\n" }),
    )
    .await;
    let target = files::FileTarget::resolve(&call, &native).expect("file");
    assert_eq!(
        file_tool(&registry, "Write").delegated_payload(&call).await,
        Err(files::nothing_to_patch("Write", &target.native_path()))
    );

    // A notebook that does not exist has no patch either.
    let missing = dir
        .path()
        .join("missing.ipynb")
        .to_string_lossy()
        .to_string();
    let call = file_call(
        "NotebookEdit",
        json!({ "notebook_path": missing, "new_source": "x = 1" }),
    )
    .await;
    assert!(
        file_tool(&registry, "NotebookEdit")
            .delegated_payload(&call)
            .await
            .is_err()
    );
}
