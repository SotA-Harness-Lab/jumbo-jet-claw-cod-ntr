// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code; test through Claude Code's tool set;
// no Wine test environment

use anyhow::Result;
use codex_core::StartThreadOptions;
use codex_core::TurnInputRequest;
use codex_protocol::protocol::TurnEnvironmentRequests;
use pretty_assertions::assert_eq;
use std::fs;
use std::sync::atomic::AtomicI32;
use std::sync::atomic::Ordering;
use std::time::Duration;

use codex_exec_server::CreateDirectoryOptions;
use codex_exec_server::LOCAL_ENVIRONMENT_ID;
use codex_exec_server::REMOTE_ENVIRONMENT_ID;
use codex_features::Feature;
#[cfg(unix)]
use codex_protocol::config_types::ApprovalsReviewer;
use codex_protocol::config_types::CollaborationMode;
use codex_protocol::config_types::ModeKind;
use codex_protocol::config_types::Settings;
use codex_protocol::models::PermissionProfile;
use codex_protocol::permissions::FileSystemAccessMode;
use codex_protocol::permissions::FileSystemPath;
use codex_protocol::permissions::FileSystemSandboxEntry;
use codex_protocol::permissions::FileSystemSandboxPolicy;
use codex_protocol::permissions::FileSystemSpecialPath;
use codex_protocol::permissions::NetworkSandboxPolicy;
use codex_protocol::protocol::AskForApproval;
use codex_protocol::protocol::EnvironmentConfigState;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::FileChange;
#[cfg(unix)]
use codex_protocol::protocol::Op;
#[cfg(unix)]
use codex_protocol::protocol::ReviewDecision;
use codex_protocol::protocol::SandboxPolicy;
use codex_protocol::protocol::ThreadSettingsOverrides;
use codex_protocol::protocol::TurnEnvironmentSelection;
use codex_protocol::user_input::UserInput;
#[cfg(target_os = "linux")]
use codex_sandboxing::linux::CODEX_LINUX_SANDBOX_ARG0;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathUri;
use codex_utils_path_uri::RegisteredPath;
use core_test_support::assert_regex_match;
use core_test_support::responses;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_bash_call;
use core_test_support::responses::ev_claude_tool_call;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_edit_call;
use core_test_support::responses::ev_read_call;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::ev_write_call;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_no_remote_env;
use core_test_support::skip_if_remote;
use core_test_support::test_codex::TestCodexBuilder;
use core_test_support::test_codex::TestCodexHarness;
use core_test_support::test_codex::executor_path_uri;
use core_test_support::test_codex::local;
use core_test_support::test_codex::test_codex;
use core_test_support::test_codex::turn_permission_fields;
use core_test_support::wait_for_event;
use core_test_support::wait_for_event_with_timeout;
use serde_json::json;
use test_case::test_case;
use wiremock::Mock;
use wiremock::Respond;
use wiremock::ResponseTemplate;
use wiremock::matchers::method;
use wiremock::matchers::path_regex;

pub async fn apply_patch_harness() -> Result<TestCodexHarness> {
    apply_patch_harness_with(|builder| builder).await
}

async fn apply_patch_harness_with(
    configure: impl FnOnce(TestCodexBuilder) -> TestCodexBuilder,
) -> Result<TestCodexHarness> {
    let builder = configure(test_codex());
    // Box harness construction so apply_patch_cli tests do not inline the
    // full test-thread startup path into each test future.
    Box::pin(TestCodexHarness::with_auto_env_builder(builder)).await
}

async fn submit_without_wait(harness: &TestCodexHarness, prompt: &str) -> Result<()> {
    submit_without_wait_with_turn_permissions(
        harness,
        prompt,
        SandboxPolicy::DangerFullAccess,
        /*permission_profile*/ None,
    )
    .await
}

async fn submit_without_wait_with_turn_permissions(
    harness: &TestCodexHarness,
    prompt: &str,
    sandbox_policy: SandboxPolicy,
    permission_profile: Option<PermissionProfile>,
) -> Result<()> {
    let test = harness.test();
    let session_model = test.session_configured.model.clone();
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: prompt.into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                approval_policy: Some(AskForApproval::Never),
                sandbox_policy: Some(sandbox_policy),
                permission_profile,
                collaboration_mode: Some(CollaborationMode {
                    mode: ModeKind::Default,
                    settings: Settings {
                        model: session_model,
                        reasoning_effort: None,
                        developer_instructions: None,
                    },
                }),
                ..Default::default()
            }),
        )
        .await?;
    Ok(())
}

fn restrictive_workspace_write_profile() -> PermissionProfile {
    PermissionProfile::workspace_write_with(
        &[],
        NetworkSandboxPolicy::Restricted,
        /*exclude_tmpdir_env_var*/ true,
        /*exclude_slash_tmp*/ true,
    )
}

fn workspace_write_with_read_only_root(read_only_root: AbsolutePathBuf) -> PermissionProfile {
    let file_system_sandbox_policy = FileSystemSandboxPolicy::restricted(vec![
        // TODO(anp): Rationalize these write-confinement tests so sandboxed project-instruction
        // discovery works on macOS without unrestricted reads.
        #[cfg(target_os = "macos")]
        FileSystemSandboxEntry {
            path: FileSystemPath::Special {
                value: FileSystemSpecialPath::Root,
            },
            access: FileSystemAccessMode::Read,
            missing_path_behavior: None,
        },
        FileSystemSandboxEntry {
            path: FileSystemPath::Path {
                path: read_only_root.into(),
            },
            access: FileSystemAccessMode::Read,
            missing_path_behavior: None,
        },
        FileSystemSandboxEntry {
            path: FileSystemPath::Special {
                value: FileSystemSpecialPath::project_roots(/*subpath*/ None),
            },
            access: FileSystemAccessMode::Write,
            missing_path_behavior: None,
        },
    ]);
    PermissionProfile::from_runtime_permissions(
        &file_system_sandbox_policy,
        NetworkSandboxPolicy::Restricted,
    )
}

#[cfg(unix)]
fn workspace_write_with_unreadable_path(unreadable_path: AbsolutePathBuf) -> PermissionProfile {
    let file_system_sandbox_policy = FileSystemSandboxPolicy::restricted(vec![
        FileSystemSandboxEntry {
            path: FileSystemPath::Path {
                path: unreadable_path.into(),
            },
            access: FileSystemAccessMode::Deny,
            missing_path_behavior: None,
        },
        FileSystemSandboxEntry {
            path: FileSystemPath::Special {
                value: FileSystemSpecialPath::project_roots(/*subpath*/ None),
            },
            access: FileSystemAccessMode::Write,
            missing_path_behavior: None,
        },
    ]);
    PermissionProfile::from_runtime_permissions(
        &file_system_sandbox_policy,
        NetworkSandboxPolicy::Restricted,
    )
}

#[cfg(unix)]
fn create_file_symlink(source: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, link)
}

#[cfg(not(unix))]
fn create_file_symlink(_source: &std::path::Path, _link: &std::path::Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "file symlinks are unsupported on this platform",
    ))
}

/// A `Bash` call whose command hands `patch` to `apply_patch` in a heredoc. The shell tool
/// applies such a command itself as a patch instead of running it, so this is the form in
/// which the model sends patch text.
fn ev_apply_patch_bash_call(call_id: &str, patch: &str) -> serde_json::Value {
    ev_bash_call(call_id, &format!("apply_patch <<'EOF'\n{patch}\nEOF\n"))
}

/// The absolute path of `rel` in the workspace, as the model names a file to `Read`, `Write`
/// and `Edit`.
pub fn workspace_file(harness: &TestCodexHarness, rel: &str) -> Result<String> {
    Ok(harness
        .test()
        .workspace_path_uri(rel)?
        .inferred_native_path_string())
}

/// The absolute path of `rel` under the session's working directory, for a test that sets
/// `config.cwd` itself: the workspace of the test environment stays where it was.
fn cwd_file(harness: &TestCodexHarness, rel: &str) -> String {
    harness.path(rel).to_string_lossy().into_owned()
}

/// One model response that makes the tool call `call`.
fn tool_call_response(response_id: &str, call: serde_json::Value) -> String {
    sse(vec![
        ev_response_created(response_id),
        call,
        ev_completed(response_id),
    ])
}

/// The model's last response of a turn: the message `assistant_msg`.
fn final_response(assistant_msg: &str) -> String {
    sse(vec![
        ev_assistant_message("msg-1", assistant_msg),
        ev_completed("resp-done"),
    ])
}

/// The responses of a turn in which the model makes `calls` one after another, then answers
/// with `assistant_msg`.
fn tool_call_responses(calls: Vec<serde_json::Value>, assistant_msg: &str) -> Vec<String> {
    let mut responses: Vec<String> = calls
        .into_iter()
        .enumerate()
        .map(|(index, call)| tool_call_response(&format!("resp-{}", index + 1), call))
        .collect();
    responses.push(final_response(assistant_msg));
    responses
}

/// Mounts a turn in which the model makes `calls` one after another, then answers.
pub async fn mount_tool_calls(
    harness: &TestCodexHarness,
    calls: Vec<serde_json::Value>,
    assistant_msg: &str,
) {
    mount_sse_sequence(harness.server(), tool_call_responses(calls, assistant_msg)).await;
}

/// Mounts a turn in which the model sends `patch` through `Bash`, as an `apply_patch`
/// heredoc, under `call_id`.
pub async fn mount_apply_patch(
    harness: &TestCodexHarness,
    call_id: &str,
    patch: &str,
    assistant_msg: &str,
) {
    mount_tool_calls(
        harness,
        vec![ev_apply_patch_bash_call(call_id, patch)],
        assistant_msg,
    )
    .await;
}

/// Mounts a turn in which the model writes `content` to the workspace file `rel` with `Write`
/// under `call_id`.
pub async fn mount_write(
    harness: &TestCodexHarness,
    call_id: &str,
    rel: &str,
    content: &str,
    assistant_msg: &str,
) -> Result<()> {
    let file = workspace_file(harness, rel)?;
    mount_tool_calls(
        harness,
        vec![ev_write_call(call_id, &file, content)],
        assistant_msg,
    )
    .await;
    Ok(())
}

/// Mounts a turn in which the model reads the workspace file `rel` with `Read`, then replaces
/// `old_string` by `new_string` in it with `Edit` under `call_id`.
pub async fn mount_read_then_edit(
    harness: &TestCodexHarness,
    call_id: &str,
    rel: &str,
    old_string: &str,
    new_string: &str,
    assistant_msg: &str,
) -> Result<()> {
    let file = workspace_file(harness, rel)?;
    mount_read_then_edit_file(
        harness,
        call_id,
        &file,
        old_string,
        new_string,
        assistant_msg,
    )
    .await;
    Ok(())
}

/// As [`mount_read_then_edit`], for the file at the absolute path `file`.
async fn mount_read_then_edit_file(
    harness: &TestCodexHarness,
    call_id: &str,
    file: &str,
    old_string: &str,
    new_string: &str,
    assistant_msg: &str,
) {
    mount_tool_calls(
        harness,
        vec![
            ev_read_call(&format!("{call_id}-read"), file),
            ev_edit_call(call_id, file, old_string, new_string),
        ],
        assistant_msg,
    )
    .await;
}

/// How a test of line endings changes the file.
#[derive(Clone, Copy)]
enum CrLfUpdate {
    /// An `Edit` call, after the file is read.
    Edit,
    /// Patch text in a `Bash` heredoc.
    PatchHeredoc,
}

async fn assert_apply_patch_crlf_update(update: CrLfUpdate) -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    let call_id = "apply-patch-crlf";
    let file_name = "crlf.txt";
    harness.write_file(file_name, "before\r\n").await?;
    match update {
        CrLfUpdate::Edit => {
            mount_read_then_edit(
                &harness,
                call_id,
                file_name,
                "before",
                "after",
                "apply_patch done",
            )
            .await?;
        }
        CrLfUpdate::PatchHeredoc => {
            let patch = format!(
                "*** Begin Patch\n*** Update File: {file_name}\n@@\n-before\n+after\n*** End Patch\n"
            );
            mount_apply_patch(&harness, call_id, &patch, "apply_patch done").await;
        }
    }

    harness
        .test()
        .submit_turn_with_permission_profile("update the CRLF file", PermissionProfile::Disabled)
        .await?;

    assert_eq!(harness.read_file_text(file_name).await?, "after\r\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_preserves_crlf_by_default() -> Result<()> {
    assert_apply_patch_crlf_update(CrLfUpdate::Edit).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_shell_heredoc_preserves_crlf_by_default() -> Result<()> {
    assert_apply_patch_crlf_update(CrLfUpdate::PatchHeredoc).await
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_uses_codex_self_exe_with_linux_sandbox_helper_alias() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    let codex_linux_sandbox_exe = harness
        .test()
        .config
        .codex_linux_sandbox_exe
        .as_ref()
        .expect("linux test config should include codex-linux-sandbox helper");
    assert_eq!(
        codex_linux_sandbox_exe
            .file_name()
            .and_then(|name| name.to_str()),
        Some(CODEX_LINUX_SANDBOX_ARG0),
    );

    let patch = "*** Begin Patch\n*** Add File: helper-alias.txt\n+hello\n*** End Patch";
    let call_id = "apply-helper-alias";
    mount_apply_patch(&harness, call_id, patch, "done").await;

    harness.submit("please apply helper alias patch").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert_regex_match(
        r"(?s)^Exit code: 0.*Success\. Updated the following files:\nA helper-alias\.txt\n?$",
        &out,
    );
    assert_eq!(harness.read_file_text("helper-alias.txt").await?, "hello\n");

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn applied_patch_leaves_a_checkpoint_to_rewind_to() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| {
        builder.with_model("gpt-5.5").with_config(|config| {
            config.mod_config.harness.file_checkpoints = Some(true);
        })
    })
    .await?;
    harness.write_file("modify.txt", "line1\nline2\n").await?;
    harness.write_file("delete.txt", "obsolete\n").await?;

    // A file created with `Write`, one changed with `Edit`, and one deleted by patch text
    // in a `Bash` heredoc: the one checkpoint of the turn holds all three.
    let modified = workspace_file(&harness, "modify.txt")?;
    mount_tool_calls(
        &harness,
        vec![
            ev_write_call(
                "checkpoint-write",
                &workspace_file(&harness, "nested/new.txt")?,
                "created\n",
            ),
            ev_read_call("checkpoint-read", &modified),
            ev_edit_call("checkpoint-edit", &modified, "line2", "changed"),
            ev_apply_patch_bash_call(
                "checkpoint-delete",
                "*** Begin Patch\n*** Delete File: delete.txt\n*** End Patch",
            ),
        ],
        "done",
    )
    .await;
    harness.submit("please change the files").await?;
    assert_eq!(harness.read_file_text("nested/new.txt").await?, "created\n");
    assert!(!harness.path_exists("delete.txt").await?);
    assert_eq!(
        harness.read_file_text("modify.txt").await?,
        "line1\nchanged\n"
    );

    // One checkpoint, of the one turn: its place gives the thread and the turn.
    let history = harness.test().codex_home_path().join("file-history");
    let thread_dir = fs::read_dir(&history)?
        .next()
        .expect("a thread directory")?
        .path();
    let checkpoint = fs::read_dir(&thread_dir)?
        .next()
        .expect("a checkpoint")?
        .path();
    let name = |path: &std::path::Path| {
        path.file_stem()
            .expect("a file name")
            .to_string_lossy()
            .into_owned()
    };
    let plan = codex_claude_compat::file_history::plan_restore(
        harness.test().codex_home_path(),
        &name(&thread_dir),
        &[name(&checkpoint)],
    );
    let mut restored = plan
        .files
        .iter()
        .map(|(file, before)| (name(file), before.clone()))
        .collect::<Vec<_>>();
    restored.sort();
    assert_eq!(
        restored,
        vec![
            ("delete".to_string(), Some(b"obsolete\n".to_vec())),
            ("modify".to_string(), Some(b"line1\nline2\n".to_vec())),
            ("new".to_string(), None),
        ]
    );
    assert_eq!(plan.incomplete, false);

    assert_eq!(codex_claude_compat::file_history::restore(&plan).len(), 0);
    assert_eq!(
        harness.read_file_text("modify.txt").await?,
        "line1\nline2\n"
    );
    assert_eq!(harness.read_file_text("delete.txt").await?, "obsolete\n");
    let created = plan
        .files
        .iter()
        .find(|(_, before)| before.is_none())
        .map(|(file, _)| file.clone())
        .expect("the created file");
    assert!(!created.exists());

    Ok(())
}

/// The bytes of `rel` in the test's workspace.
async fn workspace_bytes(harness: &TestCodexHarness, rel: &str) -> Result<Vec<u8>> {
    let path = harness.test().workspace_path_uri(rel)?;
    Ok(harness
        .test()
        .fs()
        .read_file(&path, Default::default(), /*sandbox*/ None)
        .await?)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn write_and_edit_write_the_file_as_given() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| {
        builder.with_model("gpt-5.5").with_config(|config| {
            config.mod_config.harness.file_checkpoints = Some(true);
        })
    })
    .await?;
    harness
        .write_file("crlf.txt", "one\r\ntwo\r\nthree")
        .await?;
    harness.write_file("same.txt", "x\n").await?;
    harness.write_file("latin1.txt", b"caf\xe9\n").await?;
    let crlf = workspace_file(&harness, "crlf.txt")?;
    let same = workspace_file(&harness, "same.txt")?;
    let latin1 = workspace_file(&harness, "latin1.txt")?;
    mount_tool_calls(
        &harness,
        vec![
            // The content as given: its own line endings, no line break at the end.
            ev_write_call(
                "exact-write-new",
                &workspace_file(&harness, "new.txt")?,
                "a\r\nb",
            ),
            // `Edit` writes the whole file back in the line ending it had.
            ev_read_call("exact-read-crlf", &crlf),
            ev_edit_call("exact-edit-crlf", &crlf, "two", "2\nmore"),
            // A change of the last line break alone is written too.
            ev_read_call("exact-read-same", &same),
            ev_write_call("exact-write-same", &same, "x"),
            // A file that is not UTF-8 is overwritten, in UTF-8.
            ev_read_call("exact-read-latin1", &latin1),
            ev_write_call("exact-write-latin1", &latin1, "caf\u{e9}\n"),
        ],
        "done",
    )
    .await;
    harness.submit("please change the files").await?;

    assert_eq!(workspace_bytes(&harness, "new.txt").await?, b"a\r\nb");
    assert_eq!(
        workspace_bytes(&harness, "crlf.txt").await?,
        b"one\r\n2\r\nmore\r\nthree"
    );
    assert_eq!(workspace_bytes(&harness, "same.txt").await?, b"x");
    assert_eq!(
        workspace_bytes(&harness, "latin1.txt").await?,
        "caf\u{e9}\n".as_bytes()
    );

    // Rewinding the turn puts each file back byte for byte, the one that was not text too.
    let history = harness.test().codex_home_path().join("file-history");
    let thread_dir = fs::read_dir(&history)?
        .next()
        .expect("a thread directory")?
        .path();
    let checkpoint = fs::read_dir(&thread_dir)?
        .next()
        .expect("a checkpoint")?
        .path();
    let name = |path: &std::path::Path| {
        path.file_stem()
            .expect("a file name")
            .to_string_lossy()
            .into_owned()
    };
    let plan = codex_claude_compat::file_history::plan_restore(
        harness.test().codex_home_path(),
        &name(&thread_dir),
        &[name(&checkpoint)],
    );
    assert_eq!(plan.incomplete, false);
    assert_eq!(codex_claude_compat::file_history::restore(&plan).len(), 0);
    assert_eq!(
        workspace_bytes(&harness, "crlf.txt").await?,
        b"one\r\ntwo\r\nthree"
    );
    assert_eq!(workspace_bytes(&harness, "same.txt").await?, b"x\n");
    assert_eq!(workspace_bytes(&harness, "latin1.txt").await?, b"caf\xe9\n");
    assert!(!harness.path_exists("new.txt").await?);

    Ok(())
}

/// `text` as a UTF-16 little-endian file with its byte-order mark.
fn utf16le_with_mark(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_decodes_a_small_utf16_file() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;
    harness
        .write_file(
            "utf16.txt",
            utf16le_with_mark("h\u{e9}llo\r\nw\u{f6}rld \u{1F600}\r\n"),
        )
        .await?;
    let file = workspace_file(&harness, "utf16.txt")?;
    mount_tool_calls(
        &harness,
        vec![
            ev_read_call("utf16-read", &file),
            // The file is known as the read showed it, so it may be written.
            ev_write_call("utf16-write", &file, "bye\n"),
        ],
        "done",
    )
    .await;
    harness.submit("read the file, then replace it").await?;

    assert_eq!(
        harness.function_call_stdout("utf16-read").await,
        "1\th\u{e9}llo\n2\tw\u{f6}rld \u{1F600}"
    );
    assert_eq!(
        harness.function_call_stdout("utf16-write").await,
        format!("The file {file} has been updated successfully.")
    );
    assert_eq!(
        workspace_bytes(&harness, "utf16.txt").await?,
        utf16le_with_mark("bye\n")
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn write_over_a_file_that_is_not_utf8_is_an_update() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;
    harness.write_file("latin1.txt", b"caf\xe9\nbar\n").await?;
    harness
        .write_file("utf16.txt", utf16le_with_mark("one\ntwo\n"))
        .await?;
    let latin1 = workspace_file(&harness, "latin1.txt")?;
    let utf16 = workspace_file(&harness, "utf16.txt")?;
    mount_tool_calls(
        &harness,
        vec![
            ev_read_call("update-read-latin1", &latin1),
            ev_write_call("update-write-latin1", &latin1, "caf\u{e9}\nbar\n"),
            ev_read_call("update-read-utf16", &utf16),
            ev_write_call("update-write-utf16", &utf16, "one\n2\n"),
        ],
        "done",
    )
    .await;
    submit_without_wait(&harness, "rewrite the files").await?;

    let mut begun = Vec::new();
    wait_for_event(&harness.test().codex, |event| match event {
        EventMsg::PatchApplyBegin(begin) => {
            begun.push((begin.call_id.clone(), begin.changes.clone()));
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    // Each write is one change to its file, shown as a diff of the file as `Read` showed it.
    let diff_of = |call_id: &str| {
        let changes = begun
            .iter()
            .find(|(begun_call, _)| begun_call == call_id)
            .map(|(_, changes)| changes.values().cloned().collect::<Vec<_>>());
        match changes.as_deref() {
            Some(
                [
                    FileChange::Update {
                        unified_diff,
                        move_path: None,
                    },
                ],
            ) => unified_diff.clone(),
            other => panic!("expected one update for {call_id}, got {other:?}"),
        }
    };
    assert_eq!(
        diff_of("update-write-latin1"),
        "@@ -1,2 +1,2 @@\n-caf\u{fffd}\n+caf\u{e9}\n bar\n"
    );
    assert_eq!(
        diff_of("update-write-utf16"),
        "@@ -1,2 +1,2 @@\n one\n-two\n+2\n"
    );
    assert_eq!(
        harness.function_call_stdout("update-write-latin1").await,
        format!("The file {latin1} has been updated successfully.")
    );
    assert_eq!(
        workspace_bytes(&harness, "latin1.txt").await?,
        "caf\u{e9}\nbar\n".as_bytes()
    );
    assert_eq!(
        workspace_bytes(&harness, "utf16.txt").await?,
        utf16le_with_mark("one\n2\n")
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_writes_a_utf16_file_back_as_utf16() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| {
        builder.with_model("gpt-5.5").with_config(|config| {
            config.mod_config.harness.file_checkpoints = Some(true);
        })
    })
    .await?;
    let before = utf16le_with_mark("h\u{e9}llo\r\nw\u{f6}rld \u{1F600}\r\n");
    harness.write_file("utf16.txt", &before).await?;
    // A byte left over after the last unit: an edit would lose it.
    let mut odd = utf16le_with_mark("one\n");
    odd.push(b'x');
    harness.write_file("odd.txt", &odd).await?;
    let utf16 = workspace_file(&harness, "utf16.txt")?;
    let odd_file = workspace_file(&harness, "odd.txt")?;
    mount_tool_calls(
        &harness,
        vec![
            ev_read_call("utf16-edit-read", &utf16),
            ev_edit_call("utf16-edit", &utf16, "w\u{f6}rld", "W\u{d6}RLD\nand more"),
            // The session knows the file as the edit left it.
            ev_edit_call("utf16-edit-again", &utf16, "h\u{e9}llo", "HELLO"),
            ev_read_call("utf16-odd-read", &odd_file),
            ev_edit_call("utf16-odd-edit", &odd_file, "one", "two"),
        ],
        "done",
    )
    .await;
    submit_without_wait(&harness, "edit the files").await?;

    let mut begun = Vec::new();
    wait_for_event(&harness.test().codex, |event| match event {
        EventMsg::PatchApplyBegin(begin) => {
            begun.push((begin.call_id.clone(), begin.changes.clone()));
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    assert_eq!(
        harness.function_call_stdout("utf16-edit").await,
        format!("The file {utf16} has been updated successfully.")
    );
    assert_eq!(
        harness.function_call_stdout("utf16-edit-again").await,
        format!("The file {utf16} has been updated successfully.")
    );
    // The byte-order mark, the encoding and the CRLF line ends are the file's own.
    assert_eq!(
        workspace_bytes(&harness, "utf16.txt").await?,
        utf16le_with_mark("HELLO\r\nW\u{d6}RLD\r\nand more \u{1F600}\r\n")
    );
    // The edit is shown as a change to the file, not as a new file.
    let first = begun
        .iter()
        .find(|(call_id, _)| call_id == "utf16-edit")
        .map(|(_, changes)| changes.values().cloned().collect::<Vec<_>>());
    assert!(
        matches!(
            first.as_deref(),
            Some([FileChange::Update {
                move_path: None,
                ..
            }])
        ),
        "{first:?}"
    );

    let refusal = harness.function_call_stdout("utf16-odd-edit").await;
    assert!(
        refusal.contains("UTF-16 with an odd number of bytes"),
        "{refusal}"
    );
    assert_eq!(workspace_bytes(&harness, "odd.txt").await?, odd);

    // Rewinding the turn puts the file back byte for byte.
    let history = harness.test().codex_home_path().join("file-history");
    let thread_dir = fs::read_dir(&history)?
        .next()
        .expect("a thread directory")?
        .path();
    let checkpoint = fs::read_dir(&thread_dir)?
        .next()
        .expect("a checkpoint")?
        .path();
    let name = |path: &std::path::Path| {
        path.file_stem()
            .expect("a file name")
            .to_string_lossy()
            .into_owned()
    };
    let plan = codex_claude_compat::file_history::plan_restore(
        harness.test().codex_home_path(),
        &name(&thread_dir),
        &[name(&checkpoint)],
    );
    assert_eq!(plan.incomplete, false);
    assert_eq!(codex_claude_compat::file_history::restore(&plan).len(), 0);
    assert_eq!(workspace_bytes(&harness, "utf16.txt").await?, before);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_keeps_the_endings_of_a_file_that_mixes_them() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;
    // Mostly CRLF at its start, with LF lines after.
    harness
        .write_file("mixed.txt", b"one\r\ntwo\r\nthree\nfour\nfive")
        .await?;
    let mixed = workspace_file(&harness, "mixed.txt")?;
    mount_tool_calls(
        &harness,
        vec![
            ev_read_call("mixed-read", &mixed),
            ev_edit_call("mixed-edit-crlf", &mixed, "two", "2\nmore"),
            ev_edit_call("mixed-edit-lf", &mixed, "four", "4"),
        ],
        "done",
    )
    .await;
    harness.submit("edit the file").await?;

    assert_eq!(
        harness.function_call_stdout("mixed-edit-lf").await,
        format!("The file {mixed} has been updated successfully.")
    );
    assert_eq!(
        workspace_bytes(&harness, "mixed.txt").await?,
        b"one\r\n2\r\nmore\r\nthree\n4\nfive"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_multiple_operations_integration() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;

    // Seed workspace state
    harness.write_file("modify.txt", "line1\nline2\n").await?;
    harness.write_file("delete.txt", "obsolete\n").await?;

    let patch = "*** Begin Patch\n*** Add File: nested/new.txt\n+created\n*** Delete File: delete.txt\n*** Update File: modify.txt\n@@\n-line2\n+changed\n*** End Patch";

    let call_id = "apply-multi-ops";
    mount_apply_patch(&harness, call_id, patch, "done").await;

    harness.submit("please apply multi-ops patch").await?;

    let out = harness.function_call_stdout(call_id).await;

    let expected = r"(?s)^Exit code: 0
Wall time: [0-9]+(?:\.[0-9]+)? seconds
Output:
Success. Updated the following files:
A nested/new.txt
M modify.txt
D delete.txt
?$";
    assert_regex_match(expected, &out);

    assert_eq!(harness.read_file_text("nested/new.txt").await?, "created\n");
    assert_eq!(
        harness.read_file_text("modify.txt").await?,
        "line1\nchanged\n"
    );
    assert!(!harness.path_exists("delete.txt").await?);

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_preserves_distinct_updated_paths() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    harness.write_file("first.txt", "first before\n").await?;
    harness.write_file("second.txt", "second before\n").await?;

    let patch = "*** Begin Patch\n*** Update File: first.txt\n@@\n-first before\n+first after\n*** Update File: second.txt\n@@\n-second before\n+second after\n*** End Patch";
    let call_id = "apply-distinct-updates";
    mount_apply_patch(&harness, call_id, patch, "done").await;

    harness.submit("please update both files").await?;

    assert_regex_match(
        r"(?s)^Exit code: 0.*Success\. Updated the following files:\nM first\.txt\nM second\.txt\n?$",
        &harness.function_call_stdout(call_id).await,
    );
    assert_eq!(harness.read_file_text("first.txt").await?, "first after\n");
    assert_eq!(
        harness.read_file_text("second.txt").await?,
        "second after\n"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_rejects_duplicate_resolved_paths() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    harness.write_file("duplicate.txt", "before\n").await?;

    let patch = "*** Begin Patch\n*** Update File: duplicate.txt\n@@\n-before\n+first after\n*** Update File: ./duplicate.txt\n@@\n-before\n+second after\n*** End Patch";
    let call_id = "apply-duplicate-resolved-path";
    mount_apply_patch(&harness, call_id, patch, "done").await;

    harness.submit("please apply both updates").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        out.contains("apply_patch verification failed"),
        "expected verification failure: {out}"
    );
    assert!(
        out.contains("multiple operations target"),
        "expected duplicate-path diagnostics: {out}"
    );
    assert_eq!(harness.read_file_text("duplicate.txt").await?, "before\n");

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_multiple_chunks() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness
        .write_file("multi.txt", "line1\nline2\nline3\nline4\n")
        .await?;

    let patch = "*** Begin Patch\n*** Update File: multi.txt\n@@\n-line2\n+changed2\n@@\n-line4\n+changed4\n*** End Patch";
    let call_id = "apply-multi-chunks";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply multi-chunk patch").await?;

    assert_eq!(
        harness.read_file_text("multi.txt").await?,
        "line1\nchanged2\nline3\nchanged4\n"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_moves_file_to_new_directory() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness.write_file("old/name.txt", "old content\n").await?;

    let patch = "*** Begin Patch\n*** Update File: old/name.txt\n*** Move to: renamed/dir/name.txt\n@@\n-old content\n+new content\n*** End Patch";
    let call_id = "apply-move";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply move patch").await?;

    assert!(!harness.path_exists("old/name.txt").await?);
    assert_eq!(
        harness.read_file_text("renamed/dir/name.txt").await?,
        "new content\n"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_leaves_a_file_without_a_last_line_break_without_one() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness
        .write_file("no_newline.txt", "no newline at end")
        .await?;

    let call_id = "apply-append-nl";
    mount_read_then_edit(
        &harness,
        call_id,
        "no_newline.txt",
        "no newline at end",
        "first line\nsecond line",
        "ok",
    )
    .await?;

    harness.submit("replace the line by two").await?;

    // As in Claude Code, `Edit` writes the file as the edit leaves it.
    let contents = harness.read_file_text("no_newline.txt").await?;
    assert_eq!(contents, "first line\nsecond line");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_insert_only_hunk_modifies_file() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness
        .write_file("insert_only.txt", "alpha\nomega\n")
        .await?;

    let patch = "*** Begin Patch\n*** Update File: insert_only.txt\n@@\n alpha\n+beta\n omega\n*** End Patch";
    let call_id = "apply-insert-only";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("insert lines via apply_patch").await?;

    assert_eq!(
        harness.read_file_text("insert_only.txt").await?,
        "alpha\nbeta\nomega\n"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_move_overwrites_existing_destination() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness.write_file("old/name.txt", "from\n").await?;
    harness
        .write_file("renamed/dir/name.txt", "existing\n")
        .await?;

    let patch = "*** Begin Patch\n*** Update File: old/name.txt\n*** Move to: renamed/dir/name.txt\n@@\n-from\n+new\n*** End Patch";
    let call_id = "apply-move-overwrite";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply move overwrite patch").await?;

    assert!(!harness.path_exists("old/name.txt").await?);
    assert_eq!(
        harness.read_file_text("renamed/dir/name.txt").await?,
        "new\n"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_move_without_content_change_has_no_turn_diff() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    let test = harness.test();
    let codex = test.codex.clone();

    harness.write_file("old/name.txt", "same\n").await?;

    let patch = "*** Begin Patch\n*** Update File: old/name.txt\n*** Move to: renamed/name.txt\n@@\n same\n*** End Patch";
    let call_id = "apply-move-no-change";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    submit_without_wait(&harness, "rename without content change").await?;

    let mut saw_turn_diff = false;
    wait_for_event(&codex, |event| match event {
        EventMsg::TurnDiff(_) => {
            saw_turn_diff = true;
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    assert!(!saw_turn_diff, "pure rename should not emit a turn diff");
    assert!(!harness.path_exists("old/name.txt").await?);
    assert_eq!(harness.read_file_text("renamed/name.txt").await?, "same\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_add_overwrites_existing_file() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness.write_file("duplicate.txt", "old content\n").await?;

    let patch = "*** Begin Patch\n*** Add File: duplicate.txt\n+new content\n*** End Patch";
    let call_id = "apply-add-overwrite";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply add overwrite patch").await?;

    assert_eq!(
        harness.read_file_text("duplicate.txt").await?,
        "new content\n"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_rejects_invalid_hunk_header() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let patch = "*** Begin Patch\n*** Frobnicate File: foo\n*** End Patch";
    let call_id = "apply-invalid-header";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply invalid header patch").await?;

    let out = harness.function_call_stdout(call_id).await;

    assert!(
        out.contains("apply_patch verification failed"),
        "expected verification failure message"
    );
    assert!(
        out.contains("is not a valid hunk header"),
        "expected parse diagnostics in output: {out:?}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_reports_missing_context() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness.write_file("modify.txt", "line1\nline2\n").await?;

    let patch =
        "*** Begin Patch\n*** Update File: modify.txt\n@@\n-missing\n+changed\n*** End Patch";
    let call_id = "apply-missing-context";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply missing context patch").await?;

    let out = harness.function_call_stdout(call_id).await;

    assert!(
        out.contains("apply_patch verification failed"),
        "expected verification failure message"
    );
    assert!(out.contains("Failed to find expected lines in"));
    assert_eq!(
        harness.read_file_text("modify.txt").await?,
        "line1\nline2\n"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_reports_missing_target_file() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let patch = "*** Begin Patch\n*** Update File: missing.txt\n@@\n-nope\n+better\n*** End Patch";
    let call_id = "apply-missing-file";
    mount_apply_patch(&harness, call_id, patch, "fail").await;

    harness.submit("attempt to update a missing file").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        out.contains("apply_patch verification failed"),
        "expected verification failure message"
    );
    assert!(
        out.contains("Failed to read file to update"),
        "expected missing file diagnostics: {out}"
    );
    assert!(
        out.contains("missing.txt"),
        "expected missing file path in diagnostics: {out}"
    );
    assert!(!harness.path_exists("missing.txt").await?);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_delete_missing_file_reports_error() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let patch = "*** Begin Patch\n*** Delete File: missing.txt\n*** End Patch";
    let call_id = "apply-delete-missing";
    mount_apply_patch(&harness, call_id, patch, "fail").await;

    harness.submit("attempt to delete missing file").await?;

    let out = harness.function_call_stdout(call_id).await;

    assert!(
        out.contains("apply_patch verification failed"),
        "expected verification failure message: {out}"
    );
    assert!(
        out.contains("Failed to read"),
        "missing delete diagnostics should mention read failure: {out}"
    );
    assert!(
        out.contains("missing.txt"),
        "missing delete diagnostics should surface target path: {out}"
    );
    assert!(!harness.path_exists("missing.txt").await?);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_rejects_empty_patch() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let patch = "*** Begin Patch\n*** End Patch";
    let call_id = "apply-empty";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply empty patch").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        out.contains("patch rejected: empty patch"),
        "expected rejection for empty patch: {out}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_delete_directory_reports_verification_error() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness.create_dir_all("dir").await?;

    let patch = "*** Begin Patch\n*** Delete File: dir\n*** End Patch";
    let call_id = "apply-delete-dir";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("delete a directory via apply_patch").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(out.contains("apply_patch verification failed"));
    assert!(out.contains("Failed to read"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_rejects_path_traversal_outside_workspace() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let escape_path = harness
        .test()
        .config
        .cwd
        .parent()
        .expect("cwd should have parent")
        .join("escape.txt");
    harness.remove_abs_path(&escape_path).await?;

    // A file beside the workspace, outside it.
    let call_id = "apply-path-traversal";
    mount_write(&harness, call_id, "../escape.txt", "outside\n", "fail").await?;

    harness
        .submit_with_permission_profile(
            "attempt to escape workspace with a write",
            restrictive_workspace_write_profile(),
        )
        .await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        out.contains(
            "patch rejected: writing outside of the project; rejected by user approval settings"
        ),
        "expected rejection message for path traversal: {out}"
    );
    assert!(
        !harness.abs_path_exists(&escape_path).await?,
        "path traversal should be rejected; tool output: {out}"
    );
    Ok(())
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn intercepted_apply_patch_verification_uses_local_sandbox() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_remote!(Ok(()), "symlink setup needs local filesystem link creation");

    let harness = apply_patch_harness().await?;
    let denied_target = harness.path("denied-target.txt");
    std::fs::write(&denied_target, "outside content\n")?;

    let link_rel = "soft-link.txt";
    create_file_symlink(&denied_target, &harness.path(link_rel))?;

    let patch = format!(
        r#"*** Begin Patch
*** Update File: {link_rel}
@@
-outside content
+pwned
*** End Patch"#
    );
    let call_id = "apply-sandboxed-read";
    mount_apply_patch(&harness, call_id, &patch, "fail").await;

    harness
        .submit_with_permission_profile(
            "attempt to read denied target via intercepted apply_patch",
            workspace_write_with_unreadable_path(AbsolutePathBuf::try_from(denied_target.clone())?),
        )
        .await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        serde_json::from_str::<serde_json::Value>(&out).is_err(),
        "expected heredoc apply_patch output to be plain text"
    );
    assert!(
        out.contains("apply_patch verification failed"),
        "expected sandboxed verification failure: {out}"
    );
    assert!(
        out.contains("Failed to read"),
        "expected read failure: {out}"
    );
    assert_eq!(
        std::fs::read_to_string(&denied_target)?,
        "outside content\n",
        "verification failure should leave the denied target unchanged"
    );
    Ok(())
}

/// An intercepted update can verify allowed absolute paths after the turn cwd disappears,
/// while the same turn still cannot read or update an explicitly denied target.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn intercepted_apply_patch_updates_absolute_target_after_turn_cwd_is_removed() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;
    let test = harness.test();
    let workspace = test.workspace_path_uri("")?;
    let original_cwd = test.workspace_path_uri("policy-cwd")?;
    let allowed_target = test.workspace_path_uri("allowed.txt")?;
    let denied_target = test.workspace_path_uri("denied.txt")?;
    harness.create_dir_all("policy-cwd").await?;
    harness.write_file("allowed.txt", "original\n").await?;
    harness.write_file("denied.txt", "private\n").await?;

    let file_system_policy = FileSystemSandboxPolicy::restricted(vec![
        FileSystemSandboxEntry {
            path: FileSystemPath::Special {
                value: FileSystemSpecialPath::Root,
            },
            access: FileSystemAccessMode::Read,
            missing_path_behavior: None,
        },
        FileSystemSandboxEntry {
            path: FileSystemPath::Path {
                path: workspace.clone(),
            },
            access: FileSystemAccessMode::Write,
            missing_path_behavior: None,
        },
        FileSystemSandboxEntry {
            path: FileSystemPath::Path {
                path: denied_target.clone(),
            },
            access: FileSystemAccessMode::Deny,
            missing_path_behavior: None,
        },
    ]);
    let permissions = PermissionProfile::from_runtime_permissions(
        &file_system_policy,
        NetworkSandboxPolicy::Restricted,
    );
    let (sandbox_policy, permission_profile) =
        turn_permission_fields(permissions, test.config.cwd.as_path());
    let selection = TurnEnvironmentSelection {
        cwd: original_cwd,
        workspace_roots: vec![workspace.clone()],
        ..test.executor_environment().selection().clone()
    };

    // `Bash` starts each command in the turn's working directory, which the first command
    // removes, so every command names the workspace itself.
    let workdir = workspace.inferred_native_path_string();
    let allowed_patch = format!(
        "cd '{workdir}' && apply_patch <<'EOF'\n*** Begin Patch\n*** Update File: {}\n@@\n-original\n+changed\n*** End Patch\nEOF\n",
        allowed_target.inferred_native_path_string(),
    );
    let denied_patch = format!(
        "cd '{workdir}' && apply_patch <<'EOF'\n*** Begin Patch\n*** Update File: {}\n@@\n-private\n+changed\n*** End Patch\nEOF\n",
        denied_target.inferred_native_path_string(),
    );
    let responses = mount_sse_sequence(
        harness.server(),
        vec![
            sse(vec![
                ev_response_created("resp-remove"),
                ev_bash_call("remove-cwd", &format!("cd '{workdir}' && rmdir policy-cwd")),
                ev_completed("resp-remove"),
            ]),
            sse(vec![
                ev_response_created("resp-allowed"),
                ev_bash_call("patch-allowed", &allowed_patch),
                ev_completed("resp-allowed"),
            ]),
            sse(vec![
                ev_response_created("resp-denied"),
                ev_bash_call("patch-denied", &denied_patch),
                ev_completed("resp-denied"),
            ]),
            sse(vec![
                ev_assistant_message("msg-done", "done"),
                ev_completed("resp-done"),
            ]),
        ],
    )
    .await;

    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "remove the turn cwd, then update the allowed and denied files".into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                environments: Some(TurnEnvironmentRequests::new(
                    test.config.cwd.clone(),
                    vec![selection.into_request()],
                )),
                approval_policy: Some(AskForApproval::Never),
                sandbox_policy: Some(sandbox_policy),
                permission_profile,
                ..Default::default()
            }),
        )
        .await?;
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;

    assert!(!harness.path_exists("policy-cwd").await?);
    let allowed_output = responses
        .function_call_output_text("patch-allowed")
        .expect("the model should receive the allowed patch output");
    assert!(allowed_output.contains("Success."), "{allowed_output}");
    let denied_output = responses
        .function_call_output_text("patch-denied")
        .expect("the model should receive the denied patch output");
    assert!(
        denied_output.contains("apply_patch verification failed")
            && denied_output.contains("Failed to read"),
        "{denied_output}",
    );
    assert_eq!(
        (
            harness.read_file_text("allowed.txt").await?,
            harness.read_file_text("denied.txt").await?,
        ),
        ("changed\n".to_string(), "private\n".to_string()),
    );
    Ok(())
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn escalated_patch_rejects_symlink_swapped_after_approval_request() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_remote!(
        Ok(()),
        "approval-time symlink swap uses the local filesystem"
    );
    let temp = tempfile::tempdir_in(std::env::current_dir()?)?;
    let root = temp.path().canonicalize()?;
    let work = root.join("work");
    let outside = root.join("victim.txt");
    fs::create_dir(&work)?;
    fs::write(work.join("file.txt"), "original\n")?;
    fs::write(&outside, "original\n")?;
    let harness = apply_patch_harness_with(move |builder| {
        builder.with_model("gpt-5.5").with_config(move |config| {
            config.cwd = work.try_into().expect("absolute workspace");
            config.workspace_roots = vec![config.cwd.clone()];
            config
                .permissions
                .set_workspace_roots(config.workspace_roots.clone());
            config.approvals_reviewer = ApprovalsReviewer::User;
        })
    })
    .await?;
    let test = harness.test();
    let call_id = "apply-patch-approval-swap";
    mount_read_then_edit_file(
        &harness,
        call_id,
        &cwd_file(&harness, "file.txt"),
        "original",
        "changed",
        "done",
    )
    .await;
    let (sandbox_policy, permission_profile) = turn_permission_fields(
        restrictive_workspace_write_profile(),
        test.config.cwd.as_path(),
    );
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "edit the file".to_string(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                approval_policy: Some(AskForApproval::UnlessTrusted),
                approvals_reviewer: Some(ApprovalsReviewer::User),
                sandbox_policy: Some(sandbox_policy),
                permission_profile,
                ..Default::default()
            }),
        )
        .await?;
    let event = wait_for_event(&test.codex, |event| {
        matches!(
            event,
            EventMsg::ApplyPatchApprovalRequest(_) | EventMsg::TurnComplete(_)
        )
    })
    .await;
    let EventMsg::ApplyPatchApprovalRequest(approval) = event else {
        panic!("expected patch approval before completion");
    };
    assert_eq!(approval.call_id, call_id);
    let target = harness.path("file.txt");
    fs::remove_file(&target)?;
    create_file_symlink(&outside, &target)?;
    test.codex
        .submit(Op::PatchApproval {
            id: approval.call_id,
            decision: ReviewDecision::Approved,
        })
        .await?;
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;

    let output = harness.function_call_stdout(call_id).await;
    assert_eq!(fs::read_to_string(&outside)?, "original\n", "{output:?}");
    assert!(fs::symlink_metadata(&target)?.is_symlink());
    assert!(
        output.contains("Failed to read file to update"),
        "{output:?}"
    );
    test.codex.shutdown_and_wait().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_does_not_write_through_symlink_escape_outside_workspace() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_remote!(
        Ok(()),
        "link escape setup needs local filesystem link creation"
    );

    let test_root = tempfile::tempdir_in(std::env::current_dir()?)?;
    let test_root_path = dunce::canonicalize(test_root.path())?;
    let work_dir = AbsolutePathBuf::try_from(test_root_path.join("work"))?;
    let outside_dir = AbsolutePathBuf::try_from(test_root_path.join("outside"))?;
    std::fs::create_dir_all(work_dir.as_path())?;
    std::fs::create_dir_all(outside_dir.as_path())?;

    let harness_work_dir = work_dir.clone();
    let harness = apply_patch_harness_with(move |builder| {
        builder.with_config(move |config| {
            config.workspace_roots = vec![harness_work_dir.clone()];
            config
                .permissions
                .set_workspace_roots(config.workspace_roots.clone());
            config.cwd = harness_work_dir;
        })
    })
    .await?;
    let original_contents = "original outside content\n";
    let outside_file = outside_dir.join("victim.txt");
    std::fs::write(&outside_file, original_contents)?;

    let link_rel = "soft-link.txt";
    let link_path = harness.path(link_rel);
    create_file_symlink(&outside_file, &link_path)?;

    let call_id = "apply-symlink-escape";
    mount_read_then_edit_file(
        &harness,
        call_id,
        &cwd_file(&harness, link_rel),
        "original outside content",
        "pwned",
        "fail",
    )
    .await;

    harness
        .submit_with_permission_profile(
            "attempt to escape workspace through a link",
            workspace_write_with_read_only_root(outside_dir.clone()),
        )
        .await?;

    let out = harness.function_call_stdout(call_id).await;
    assert_eq!(
        std::fs::read_to_string(&outside_file)?,
        original_contents,
        "symlink escape should not modify the outside victim; tool output: {out}",
    );
    let metadata = std::fs::symlink_metadata(&link_path)?;
    assert!(metadata.file_type().is_symlink());
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_does_not_widen_permissions_for_workspace_directory_target() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_remote!(
        Ok(()),
        "link escape setup needs local filesystem link creation"
    );

    let test_root = tempfile::tempdir_in(std::env::current_dir()?)?;
    let work_dir = AbsolutePathBuf::try_from(test_root.path().join("work"))?;
    std::fs::create_dir_all(work_dir.as_path())?;
    let outside_file = test_root.path().join("victim.txt");
    let original_contents = "original outside content\n";
    std::fs::write(&outside_file, original_contents)?;

    let harness_work_dir = work_dir.clone();
    let harness = apply_patch_harness_with(move |builder| {
        builder.with_config(move |config| {
            config.approvals_reviewer = codex_protocol::config_types::ApprovalsReviewer::User;
            config.workspace_roots = vec![harness_work_dir.clone()];
            config
                .permissions
                .set_workspace_roots(config.workspace_roots.clone());
            config.cwd = harness_work_dir;
        })
    })
    .await?;
    let link_path = harness.path("link.txt");
    create_file_symlink(&outside_file, &link_path)?;

    // The second hunk names the already-writable workspace directory. It must
    // not grant access to that directory's parent before the first hunk runs.
    let patch = r#"*** Begin Patch
*** Update File: link.txt
@@
-original outside content
+pwned
*** Add File: ../work
+decoy
*** End Patch"#;
    let call_id = "apply-workspace-directory-decoy";
    mount_apply_patch(&harness, call_id, patch, "fail").await;

    harness
        .submit_with_permission_profile(
            "attempt to widen apply_patch permissions with a directory target",
            restrictive_workspace_write_profile(),
        )
        .await?;

    let out = harness.function_call_stdout(call_id).await;
    assert_eq!(
        std::fs::read_to_string(&outside_file)?,
        original_contents,
        "directory target must not make the outside victim writable; tool output: {out}",
    );
    assert!(
        std::fs::symlink_metadata(&link_path)?
            .file_type()
            .is_symlink()
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_preserves_existing_hard_link_outside_workspace() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_remote!(
        Ok(()),
        "link setup needs local filesystem hard link creation"
    );

    let test_root = tempfile::tempdir_in(std::env::current_dir()?)?;
    let test_root_path = dunce::canonicalize(test_root.path())?;
    let work_dir = AbsolutePathBuf::try_from(test_root_path.join("work"))?;
    let outside_dir = AbsolutePathBuf::try_from(test_root_path.join("outside"))?;
    std::fs::create_dir_all(work_dir.as_path())?;
    std::fs::create_dir_all(outside_dir.as_path())?;

    let harness_work_dir = work_dir.clone();
    let harness = apply_patch_harness_with(move |builder| {
        builder.with_config(move |config| {
            config.workspace_roots = vec![harness_work_dir.clone()];
            config
                .permissions
                .set_workspace_roots(config.workspace_roots.clone());
            config.cwd = harness_work_dir;
        })
    })
    .await?;
    let outside_file = outside_dir.join("victim.txt");
    std::fs::write(&outside_file, "original outside content\n")?;

    let link_rel = "hard-link.txt";
    let link_path = harness.path(link_rel);
    std::fs::hard_link(&outside_file, &link_path)?;

    let call_id = "apply-hard-link";
    mount_read_then_edit_file(
        &harness,
        call_id,
        &cwd_file(&harness, link_rel),
        "original outside content",
        "updated through existing hard link",
        "ok",
    )
    .await;

    harness
        .submit_with_permission_profile(
            "update existing hard link",
            workspace_write_with_read_only_root(outside_dir.clone()),
        )
        .await?;

    let out = harness.function_call_stdout(call_id).await;

    assert_eq!(
        out,
        format!(
            "The file {} has been updated successfully.",
            cwd_file(&harness, link_rel)
        ),
        "an edit should intentionally go through an existing hard link"
    );
    assert_eq!(
        std::fs::read_to_string(&outside_file)?,
        "updated through existing hard link\n",
        "apply_patch intentionally preserves existing hard-link semantics; the outside path observes the shared inode update"
    );
    assert_eq!(
        std::fs::read_to_string(&link_path)?,
        "updated through existing hard link\n",
        "apply_patch intentionally preserves existing hard-link semantics; the workspace path observes the same update"
    );

    std::fs::write(&outside_file, "post-apply outside write\n")?;
    assert_eq!(
        std::fs::read_to_string(&link_path)?,
        "post-apply outside write\n",
        "apply_patch must not unlink or replace an existing hard link; later writes through either path should still be visible"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_rejects_move_path_traversal_outside_workspace() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let escape_path = harness
        .test()
        .config
        .cwd
        .parent()
        .expect("cwd should have parent")
        .join("escape-move.txt");
    harness.remove_abs_path(&escape_path).await?;

    harness.write_file("stay.txt", "from\n").await?;

    let patch = "*** Begin Patch\n*** Update File: stay.txt\n*** Move to: ../escape-move.txt\n@@\n-from\n+to\n*** End Patch";
    let call_id = "apply-move-traversal";
    mount_apply_patch(&harness, call_id, patch, "fail").await;

    harness
        .submit_with_permission_profile(
            "attempt move traversal via apply_patch",
            restrictive_workspace_write_profile(),
        )
        .await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        out.contains(
            "patch rejected: writing outside of the project; rejected by user approval settings"
        ),
        "expected rejection message for path traversal: {out}"
    );
    assert!(
        !harness.abs_path_exists(&escape_path).await?,
        "move path traversal should be rejected; tool output: {out}"
    );
    assert_eq!(harness.read_file_text("stay.txt").await?, "from\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_verification_failure_has_no_side_effects() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    // Compose a patch that would create a file, then fail verification on an update.
    let call_id = "apply-partial-no-side-effects";
    let patch = "*** Begin Patch\n*** Add File: created.txt\n+hello\n*** Update File: missing.txt\n@@\n-old\n+new\n*** End Patch";

    mount_apply_patch(&harness, call_id, patch, "failed").await;

    harness.submit("attempt partial apply patch").await?;

    assert!(
        !harness.path_exists("created.txt").await?,
        "verification failure should prevent any filesystem changes"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn intercepted_patch_requires_a_valid_working_directory() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;
    harness.write_file("README.md", "keep me\n").await?;
    harness.create_dir_all("sub").await?;
    let patch = "apply_patch <<'EOF'
*** Begin Patch
*** Delete File: ../README.md
*** End Patch
EOF";
    mount_sse_sequence(
        harness.server(),
        vec![
            sse(vec![
                // `Bash` takes no working directory of its own, so there is no third case.
                ev_bash_call("cd", &format!("cd missing && {patch}")),
                ev_bash_call("parent", &format!("cd missing/../sub && {patch}")),
                ev_completed("calls"),
            ]),
            sse(vec![ev_completed("done")]),
        ],
    )
    .await;

    harness.submit("apply the patch").await?;

    assert_eq!(harness.read_file_text("README.md").await?, "keep me\n");
    for call_id in ["cd", "parent"] {
        let output = harness.function_call_stdout(call_id).await;
        assert!(
            output.contains("Cannot change directory") && output.contains("missing"),
            "{output}"
        );
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_exec_command_heredoc_with_cd_updates_relative_workdir() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;

    // Prepare a file inside a subdir; update it via cd && apply_patch heredoc form.
    harness.write_file("sub/in_sub.txt", "before\n").await?;

    let script = "cd sub && apply_patch <<'EOF'\n*** Begin Patch\n*** Update File: in_sub.txt\n@@\n-before\n+after\n*** End Patch\nEOF\n";
    let call_id = "shell-heredoc-cd";
    let bodies = vec![
        sse(vec![
            ev_response_created("resp-1"),
            ev_bash_call(call_id, script),
            ev_completed("resp-1"),
        ]),
        sse(vec![
            ev_assistant_message("msg-1", "ok"),
            ev_completed("resp-2"),
        ]),
    ];
    mount_sse_sequence(harness.server(), bodies).await;

    harness.submit("apply via shell heredoc with cd").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        out.contains("Success."),
        "expected successful apply_patch invocation via Bash: {out}"
    );
    assert_eq!(harness.read_file_text("sub/in_sub.txt").await?, "after\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_can_use_exec_command_output_as_patch_input() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_remote!(
        Ok(()),
        "the command's output producer runs in the test runner, not in the remote workspace",
    );

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;

    let source_contents = "line1\nnaïve café\nline3\n";
    harness.write_file("source.txt", source_contents).await?;

    let read_call_id = "read-source";
    let apply_call_id = "apply-from-read";

    // `Bash` gives the model the command's output as it is, without its last line break.
    fn stdout_from_shell_output(output: &str) -> String {
        output
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .trim_end_matches('\n')
            .to_string()
    }

    fn function_call_output_text(body: &serde_json::Value, call_id: &str) -> String {
        body.get("input")
            .and_then(serde_json::Value::as_array)
            .and_then(|items| {
                items.iter().find(|item| {
                    item.get("type").and_then(serde_json::Value::as_str)
                        == Some("function_call_output")
                        && item.get("call_id").and_then(serde_json::Value::as_str) == Some(call_id)
                })
            })
            .and_then(|item| item.get("output").and_then(serde_json::Value::as_str))
            .expect("function_call_output output string")
            .to_string()
    }

    struct DynamicApplyFromRead {
        num_calls: AtomicI32,
        read_call_id: String,
        apply_call_id: String,
        target_path: String,
    }

    impl Respond for DynamicApplyFromRead {
        fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
            let call_num = self.num_calls.fetch_add(1, Ordering::SeqCst);
            match call_num {
                0 => {
                    let command = "cat source.txt".to_string();
                    let body = sse(vec![
                        ev_response_created("resp-1"),
                        ev_bash_call(&self.read_call_id, &command),
                        ev_completed("resp-1"),
                    ]);
                    ResponseTemplate::new(200)
                        .insert_header("content-type", "text/event-stream")
                        .set_body_string(body)
                }
                1 => {
                    let body_json: serde_json::Value =
                        request.body_json().expect("request body should be json");
                    let read_output = function_call_output_text(&body_json, &self.read_call_id);
                    let stdout = stdout_from_shell_output(&read_output);
                    let content = format!("{stdout}\n");

                    let body = sse(vec![
                        ev_response_created("resp-2"),
                        ev_write_call(&self.apply_call_id, &self.target_path, &content),
                        ev_completed("resp-2"),
                    ]);
                    ResponseTemplate::new(200)
                        .insert_header("content-type", "text/event-stream")
                        .set_body_string(body)
                }
                2 => {
                    let body = sse(vec![
                        ev_assistant_message("msg-1", "ok"),
                        ev_completed("resp-3"),
                    ]);
                    ResponseTemplate::new(200)
                        .insert_header("content-type", "text/event-stream")
                        .set_body_string(body)
                }
                _ => panic!("no response for call {call_num}"),
            }
        }
    }

    let responder = DynamicApplyFromRead {
        num_calls: AtomicI32::new(0),
        read_call_id: read_call_id.to_string(),
        apply_call_id: apply_call_id.to_string(),
        target_path: workspace_file(&harness, "target.txt")?,
    };
    Mock::given(method("POST"))
        .and(path_regex(".*/responses$"))
        .respond_with(responder)
        .expect(3)
        .mount(harness.server())
        .await;

    harness
        .submit("read source.txt, then write it to target.txt")
        .await?;

    let target_contents = harness.read_file_text("target.txt").await?;
    assert_eq!(target_contents, source_contents);

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_exec_command_heredoc_with_cd_emits_turn_diff() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;
    let test = harness.test();
    let codex = test.codex.clone();

    // Prepare a file inside a subdir; update it via cd && apply_patch heredoc form.
    harness.write_file("sub/in_sub.txt", "before\n").await?;

    let script = "cd sub && apply_patch <<'EOF'\n*** Begin Patch\n*** Update File: in_sub.txt\n@@\n-before\n+after\n*** End Patch\nEOF\n";
    let call_id = "shell-heredoc-cd";
    let bodies = vec![
        sse(vec![
            ev_response_created("resp-1"),
            ev_bash_call(call_id, script),
            ev_completed("resp-1"),
        ]),
        sse(vec![
            ev_assistant_message("msg-1", "ok"),
            ev_completed("resp-2"),
        ]),
    ];
    mount_sse_sequence(harness.server(), bodies).await;

    submit_without_wait(&harness, "apply via shell heredoc with cd").await?;

    let patch_cwd = RegisteredPath::new(
        test.executor_environment()
            .selection()
            .environment_id
            .clone(),
        test.workspace_path_uri("sub")?,
    );
    let mut saw_turn_diff = None;
    let mut saw_patch_begin = false;
    let mut patch_end_success = None;
    wait_for_event(&codex, |event| match event {
        EventMsg::PatchApplyBegin(begin) => {
            saw_patch_begin = true;
            assert_eq!(begin.call_id, call_id);
            assert_eq!(begin.environment_cwd.as_ref(), Some(&patch_cwd));
            false
        }
        EventMsg::PatchApplyEnd(end) => {
            assert_eq!(end.call_id, call_id);
            assert_eq!(end.environment_cwd.as_ref(), Some(&patch_cwd));
            patch_end_success = Some(end.success);
            false
        }
        EventMsg::TurnDiff(ev) => {
            saw_turn_diff = Some(ev.unified_diff.clone());
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    assert!(saw_patch_begin, "expected PatchApplyBegin event");
    let patch_end_success =
        patch_end_success.expect("expected PatchApplyEnd event to capture success flag");
    assert!(patch_end_success);

    let diff = saw_turn_diff.expect("expected TurnDiff event");
    assert!(diff.contains("diff --git"), "diff header missing: {diff:?}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_turn_diff_paths_stay_repo_relative_when_session_cwd_is_nested() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| {
        builder
            .with_model("gpt-5.5")
            .with_config(|config| {
                config.cwd = config.cwd.join("subdir");
            })
            .with_workspace_setup(|cwd, fs| async move {
                let cwd_uri = PathUri::from_host_native_path(&cwd)?;
                fs.create_directory(
                    &cwd_uri,
                    CreateDirectoryOptions {
                        recursive: true,
                        follow_symlinks: true,
                    },
                    /*sandbox*/ None,
                )
                .await?;
                let repo_root = cwd.parent().expect("nested cwd should have parent");
                let git_uri = PathUri::from_host_native_path(repo_root.join("pending.git"))?;
                let repo_file_uri = PathUri::from_host_native_path(repo_root.join("repo.txt"))?;
                fs.write_file(
                    &git_uri,
                    b"gitdir: /tmp/fake-worktree\n".to_vec(),
                    Default::default(),
                    /*sandbox*/ None,
                )
                .await?;
                fs.write_file(
                    &repo_file_uri,
                    b"before\n".to_vec(),
                    Default::default(),
                    /*sandbox*/ None,
                )
                .await?;
                Ok(())
            })
    })
    .await?;
    let test = harness.test();
    let codex = test.codex.clone();
    let repo_root = harness
        .test()
        .config
        .cwd
        .parent()
        .expect("nested cwd should have parent");

    // The repository appears after the first model request but before the first edit.
    responses::mount_sse_once(
        harness.server(),
        sse(vec![
            ev_response_created("setup"),
            ev_bash_call("init", "mv ../pending.git ../.git"),
            ev_completed("setup"),
        ]),
    )
    .await;
    let call_id = "apply-nested-cwd-repo-relative";
    mount_read_then_edit_file(
        &harness,
        call_id,
        &repo_root.join("repo.txt").as_path().to_string_lossy(),
        "before",
        "after",
        "updated repo-relative path",
    )
    .await;

    submit_without_wait(&harness, "update file outside nested cwd but inside repo").await?;

    let mut last_diff: Option<String> = None;
    wait_for_event(&codex, |event| match event {
        EventMsg::TurnDiff(ev) => {
            last_diff = Some(ev.unified_diff.clone());
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    let diff = last_diff.expect("expected TurnDiff event after update");
    assert!(
        diff.contains("diff --git a/repo.txt b/repo.txt"),
        "diff should stay repo-relative: {diff:?}"
    );
    assert!(
        !diff.contains(repo_root.as_path().to_string_lossy().as_ref()),
        "diff should not leak absolute repo paths: {diff:?}"
    );
    Ok(())
}

#[test_case("codex_work_web", true, "work.txt"; "web work uses cwd when enabled")]
#[test_case("codex_work_mobile", true, "work.txt"; "mobile work uses cwd when enabled")]
#[test_case("codex_work_web", false, "subdir/work.txt"; "disabled feature keeps repository root")]
#[test_case("codex_work_desktop", true, "work.txt"; "desktop uses cwd when enabled")]
#[test_case("codex_work_cca", true, "work.txt"; "legacy cca uses cwd when enabled")]
#[test_case("codex_cli_rs", true, "work.txt"; "coding originator uses cwd when enabled")]
#[test_case("codex_cli_rs", false, "subdir/work.txt"; "coding originator keeps repository root when disabled")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_turn_diff_skips_git_root_when_feature_is_enabled(
    originator: &str,
    cwd_relative_turn_diffs: bool,
    expected_path: &str,
) -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| {
        builder
            .with_model("gpt-5.5")
            .with_config(move |config| {
                config.cwd = config.cwd.join("subdir");
                if cwd_relative_turn_diffs {
                    config
                        .features
                        .enable(Feature::CwdRelativeTurnDiffs)
                        .expect("enable turn diff root feature");
                }
            })
            .with_workspace_setup(|cwd, fs| async move {
                let cwd_uri = PathUri::from_host_native_path(&cwd)?;
                fs.create_directory(
                    &cwd_uri,
                    CreateDirectoryOptions {
                        recursive: true,
                        follow_symlinks: true,
                    },
                    /*sandbox*/ None,
                )
                .await?;
                let repo_root = cwd.parent().expect("nested cwd should have parent");
                let git_uri = PathUri::from_host_native_path(repo_root.join(".git"))?;
                let work_file_uri = PathUri::from_host_native_path(cwd.join("work.txt"))?;
                fs.write_file(
                    &git_uri,
                    b"gitdir: /tmp/fake-worktree\n".to_vec(),
                    Default::default(),
                    /*sandbox*/ None,
                )
                .await?;
                fs.write_file(
                    &work_file_uri,
                    b"before\n".to_vec(),
                    Default::default(),
                    /*sandbox*/ None,
                )
                .await?;
                Ok(())
            })
    })
    .await?;
    let test = harness.test();
    let codex = test
        .thread_manager
        .start_thread(StartThreadOptions {
            metrics_service_name: Some(originator.to_string()),
            ..test.start_thread_options().await
        })
        .await?
        .thread;
    mount_read_then_edit_file(
        &harness,
        "apply-work-diff-root",
        &cwd_file(&harness, "work.txt"),
        "before",
        "after",
        "updated work file",
    )
    .await;

    codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "update the work file".into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                approval_policy: Some(AskForApproval::Never),
                sandbox_policy: Some(SandboxPolicy::DangerFullAccess),
                ..Default::default()
            }),
        )
        .await?;

    let mut last_diff = None;
    wait_for_event(&codex, |event| match event {
        EventMsg::TurnDiff(event) => {
            last_diff = Some(event.unified_diff.clone());
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    let diff = last_diff.expect("expected TurnDiff event after update");
    assert!(
        diff.contains(&format!("diff --git a/{expected_path} b/{expected_path}")),
        "unexpected turn diff path for {originator}: {diff:?}",
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_exec_command_failure_propagates_error_and_skips_diff() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| builder.with_model("gpt-5.5")).await?;
    let test = harness.test();
    let codex = test.codex.clone();

    harness.write_file("invalid.txt", "ok\n").await?;

    let script = "apply_patch <<'EOF'\n*** Begin Patch\n*** Update File: invalid.txt\n@@\n-nope\n+changed\n*** End Patch\nEOF\n";
    let call_id = "shell-apply-failure";
    let bodies = vec![
        sse(vec![
            ev_response_created("resp-1"),
            ev_bash_call(call_id, script),
            ev_completed("resp-1"),
        ]),
        sse(vec![
            ev_assistant_message("msg-1", "fail"),
            ev_completed("resp-2"),
        ]),
    ];
    mount_sse_sequence(harness.server(), bodies).await;

    submit_without_wait(&harness, "apply patch via shell").await?;

    let mut saw_turn_diff = false;
    wait_for_event(&codex, |event| match event {
        EventMsg::TurnDiff(_) => {
            saw_turn_diff = true;
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    assert!(
        !saw_turn_diff,
        "turn diff should not be emitted when shell apply_patch fails verification"
    );

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        out.contains("Failed to find expected lines in"),
        "expected failure diagnostics: {out}"
    );
    assert!(
        out.contains("invalid.txt"),
        "expected file path in output: {out}"
    );
    assert_eq!(harness.read_file_text("invalid.txt").await?, "ok\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_shell_accepts_lenient_heredoc_wrapped_patch() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let file_name = "lenient.txt";
    let patch_inner =
        format!("*** Begin Patch\n*** Add File: {file_name}\n+lenient\n*** End Patch\n");
    let call_id = "apply-lenient";
    mount_apply_patch(&harness, call_id, patch_inner.as_str(), "ok").await;

    harness.submit("apply lenient heredoc patch").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(
        serde_json::from_str::<serde_json::Value>(&out).is_err(),
        "expected heredoc apply_patch output to be plain text"
    );
    assert!(
        out.contains("Success. Updated the following files:"),
        "expected successful apply_patch output: {out}"
    );
    assert!(
        out.contains(&format!("A {file_name}")),
        "expected created file in apply_patch output: {out}"
    );
    assert_eq!(harness.read_file_text(file_name).await?, "lenient\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_end_of_file_anchor() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness.write_file("tail.txt", "alpha\nlast\n").await?;

    let patch = "*** Begin Patch\n*** Update File: tail.txt\n@@\n-last\n+end\n*** End of File\n*** End Patch";
    let call_id = "apply-eof";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply EOF-anchored patch").await?;
    assert_eq!(harness.read_file_text("tail.txt").await?, "alpha\nend\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_cli_missing_second_chunk_context_rejected() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness.write_file("two_chunks.txt", "a\nb\nc\nd\n").await?;

    // First chunk has @@, second chunk intentionally omits @@ to trigger parse error.
    let patch =
        "*** Begin Patch\n*** Update File: two_chunks.txt\n@@\n-b\n+B\n\n-d\n+D\n*** End Patch";
    let call_id = "apply-missing-ctx-2nd";
    mount_apply_patch(&harness, call_id, patch, "fail").await;

    harness.submit("apply missing context second chunk").await?;

    let out = harness.function_call_stdout(call_id).await;
    assert!(out.contains("apply_patch verification failed"));
    assert!(
        out.contains("Failed to find expected lines in"),
        "expected hunk context diagnostics: {out}"
    );
    // Original file unchanged on failure
    assert_eq!(
        harness.read_file_text("two_chunks.txt").await?,
        "a\nb\nc\nd\n"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_emits_turn_diff_event_with_unified_diff() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    let test = harness.test();
    let codex = test.codex.clone();

    let call_id = "apply-diff-event";
    let file = "udiff.txt";
    mount_write(&harness, call_id, file, "hello\n", "ok").await?;

    submit_without_wait(&harness, "emit diff").await?;

    let mut saw_turn_diff = None;
    wait_for_event(&codex, |event| match event {
        EventMsg::TurnDiff(ev) => {
            saw_turn_diff = Some(ev.unified_diff.clone());
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    let diff = saw_turn_diff.expect("expected TurnDiff event");
    // Basic markers of a unified diff with file addition
    assert!(diff.contains("diff --git"), "diff header missing: {diff:?}");
    assert!(diff.contains("--- /dev/null") || diff.contains("--- a/"));
    assert!(diff.contains("+++ b/"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_turn_diff_emits_portable_paths_for_remote_cwd() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_no_remote_env!(Ok(()));

    let harness = apply_patch_harness().await?;
    // Pin repository discovery inside the fixture even when an ancestor has a .git marker.
    harness.create_dir_all(".git").await?;
    let test = harness.test();
    let codex = test.codex.clone();

    let call_id = "apply-foreign-windows-diff";
    let file = "nested/foreign.txt";
    mount_write(&harness, call_id, file, "hello\n", "ok").await?;

    submit_without_wait(&harness, "emit diff for a foreign Windows cwd").await?;

    let mut last_diff = None;
    wait_for_event(&codex, |event| match event {
        EventMsg::TurnDiff(ev) => {
            last_diff = Some(ev.unified_diff.clone());
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    let cwd = &test.executor_environment().selection().cwd;
    let file_uri = cwd.join(file)?;
    let expected_relative_path = "nested/foreign.txt";
    assert_eq!(
        file_uri.relative_path_from(cwd).as_deref(),
        Some(expected_relative_path)
    );
    assert_eq!(
        test.fs()
            .read_file_text(&file_uri, Default::default(), /*sandbox*/ None)
            .await?,
        "hello\n"
    );
    assert_eq!(
        last_diff.expect("expected TurnDiff event"),
        r#"diff --git a/nested/foreign.txt b/nested/foreign.txt
new file mode 100644
index 0000000000000000000000000000000000000000..ce013625030ba8dba906f756967f9e9ca394464a
--- /dev/null
+++ b/nested/foreign.txt
@@ -0,0 +1 @@
+hello
"#
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_turn_diff_tracks_local_and_remote_environment_paths() -> Result<()> {
    skip_if_no_network!(Ok(()));
    skip_if_no_remote_env!(Ok(()));

    let server = start_mock_server().await;
    let mut builder = test_codex();
    let test = builder.build_with_remote_and_local_env(&server).await?;
    let file_name = "shared-turn-diff.txt";
    // The executor already owns its cwd and removes it on unwinding. Give the local
    // side a TempDir owner for the same pathname on its own filesystem.
    let shared_cwd = test.executor_environment().cwd().clone();
    let local_cwd = tempfile::Builder::new()
        .prefix(shared_cwd.file_name().expect("executor cwd needs a name"))
        .rand_bytes(0)
        .tempdir_in(shared_cwd.parent().expect("executor cwd needs a parent"))?;
    let shared_cwd_uri = PathUri::from_abs_path(&shared_cwd);
    fs::create_dir(local_cwd.path().join(".git"))?;
    test.fs()
        .create_directory(
            &shared_cwd_uri.join(".git")?,
            CreateDirectoryOptions {
                recursive: true,
                follow_symlinks: true,
            },
            /*sandbox*/ None,
        )
        .await?;

    // The same path in both environments; each `Write` call names its environment.
    let file_path = shared_cwd_uri
        .join(file_name)?
        .inferred_native_path_string();
    let write_in = |call_id: &str, environment_id: &str, content: &str| {
        ev_claude_tool_call(
            call_id,
            "Write",
            &json!({
                "file_path": file_path,
                "content": content,
                "environment_id": environment_id,
            }),
        )
    };
    mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("resp-local"),
                write_in("call-local", LOCAL_ENVIRONMENT_ID, "local\n"),
                ev_completed("resp-local"),
            ]),
            sse(vec![
                ev_response_created("resp-remote"),
                write_in("call-remote", REMOTE_ENVIRONMENT_ID, "remote\n"),
                ev_completed("resp-remote"),
            ]),
            sse(vec![
                ev_response_created("resp-done"),
                ev_assistant_message("msg-done", "done"),
                ev_completed("resp-done"),
            ]),
        ],
    )
    .await;

    let (sandbox_policy, permission_profile) =
        turn_permission_fields(PermissionProfile::Disabled, test.config.cwd.as_path());
    let environments = vec![
        local(shared_cwd.clone()),
        TurnEnvironmentSelection {
            selected_capability_roots: Default::default(),
            environment_id: REMOTE_ENVIRONMENT_ID.to_string(),
            cwd: PathUri::from_abs_path(&shared_cwd),
            workspace_roots: vec![PathUri::from_abs_path(&shared_cwd)],
            config: EnvironmentConfigState::FromThread,
        },
    ];
    test.codex
        .start_or_steer_turn(
            TurnInputRequest::user_input(vec![UserInput::Text {
                text: "write matching files in the local and remote environments".into(),
                text_elements: Vec::new(),
            }])
            .with_thread_settings(ThreadSettingsOverrides {
                environments: Some(codex_protocol::protocol::TurnEnvironmentRequests::new(
                    test.config.cwd.clone(),
                    environments
                        .into_iter()
                        .map(TurnEnvironmentSelection::into_request)
                        .collect(),
                )),
                approval_policy: Some(AskForApproval::Never),
                sandbox_policy: Some(sandbox_policy),
                permission_profile,
                collaboration_mode: Some(CollaborationMode {
                    mode: ModeKind::Default,
                    settings: Settings {
                        model: test.session_configured.model.clone(),
                        reasoning_effort: None,
                        developer_instructions: None,
                    },
                }),
                ..Default::default()
            }),
        )
        .await?;

    let mut last_diff = None;
    wait_for_event(&test.codex, |event| match event {
        EventMsg::TurnDiff(ev) => {
            assert!(ev.unified_diff.starts_with("diff --git a/local/"));
            last_diff = Some(ev.unified_diff.clone());
            false
        }
        EventMsg::TurnComplete(_) => true,
        _ => false,
    })
    .await;

    assert_eq!(fs::read_to_string(shared_cwd.join(file_name))?, "local\n");
    assert_eq!(
        test.fs()
            .read_file_text(
                &PathUri::from_host_native_path(shared_cwd.join(file_name))?,
                Default::default(),
                /*sandbox*/ None,
            )
            .await?,
        "remote\n"
    );
    let diff = last_diff.expect("expected TurnDiff event");
    assert_eq!(
        diff,
        r#"diff --git a/local/shared-turn-diff.txt b/local/shared-turn-diff.txt
new file mode 100644
index 0000000000000000000000000000000000000000..40830374235df1c19661a2901b7ca73cc9499f3d
--- /dev/null
+++ b/local/shared-turn-diff.txt
@@ -0,0 +1 @@
+local
diff --git a/remote/shared-turn-diff.txt b/remote/shared-turn-diff.txt
new file mode 100644
index 0000000000000000000000000000000000000000..9c998f7b995a7327177b38a90d1385170df2b94b
--- /dev/null
+++ b/remote/shared-turn-diff.txt
@@ -0,0 +1 @@
+remote
"#
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_aggregates_diff_across_multiple_tool_calls() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    let test = harness.test();
    let codex = test.codex.clone();

    let call1 = "agg-1";
    let call2 = "agg-2";
    let call3 = "agg-3";
    let file_a = workspace_file(&harness, "agg/a.txt")?;
    let file_b = workspace_file(&harness, "agg/b.txt")?;

    // The session knows a file it wrote, so the edit needs no read first.
    let s1 = tool_call_response("resp-1", ev_write_call(call1, &file_a, "v1\n"));
    let s2 = tool_call_response("resp-2", ev_edit_call(call2, &file_a, "v1", "v2"));
    let s3 = tool_call_response("resp-3", ev_write_call(call3, &file_b, "B\n"));
    let mut continue_sampling = ev_completed("resp-4");
    continue_sampling["response"]["end_turn"] = json!(false);
    let s4 = sse(vec![ev_response_created("resp-4"), continue_sampling]);
    let s5 = sse(vec![
        ev_assistant_message("msg-1", "ok"),
        ev_completed("resp-5"),
    ]);
    mount_sse_sequence(harness.server(), vec![s1, s2, s3, s4, s5]).await;

    submit_without_wait(&harness, "aggregate diffs").await?;

    let mut saw_final_answer = false;
    let mut diffs = Vec::new();
    wait_for_event(&codex, |event| {
        match event {
            EventMsg::TurnDiff(ev) => diffs.push((saw_final_answer, ev.unified_diff.clone())),
            EventMsg::AgentMessage(message) if message.message == "ok" => saw_final_answer = true,
            _ => {}
        }
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;

    let [
        (false, first),
        (false, second),
        (false, diff),
        (true, final_diff),
    ] = diffs.as_slice()
    else {
        anyhow::bail!("expected the three file updates and one final snapshot, got {diffs:?}");
    };
    assert!(first.contains("+v1\n"));
    assert!(second.contains("+v2\n"), "diff missing the edit: {second}");
    assert_eq!(final_diff, diff);
    assert!(diff.contains("agg/a.txt"), "diff missing agg/a.txt: {diff}");
    assert!(diff.contains("agg/b.txt"), "diff missing agg/b.txt: {diff}");
    // Final content reflects v2 for a.txt
    assert!(diff.contains("+v2\n") || diff.contains("v2\n"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_aggregates_diff_preserves_success_after_failure() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;
    let test = harness.test();
    let codex = test.codex.clone();

    let call_success = "agg-success";
    let call_failure = "agg-failure";
    // The second change is patch text whose context is not in the file: `Edit` refuses such
    // a change before it becomes a patch, so the patch goes through a `Bash` heredoc.
    let patch_failure =
        "*** Begin Patch\n*** Update File: partial/success.txt\n@@\n-missing\n+new\n*** End Patch";
    mount_tool_calls(
        &harness,
        vec![
            ev_write_call(
                call_success,
                &workspace_file(&harness, "partial/success.txt")?,
                "ok\n",
            ),
            ev_apply_patch_bash_call(call_failure, patch_failure),
        ],
        "failed",
    )
    .await;

    submit_without_wait(&harness, "apply patch twice with failure").await?;

    let mut last_diff: Option<String> = None;
    wait_for_event_with_timeout(
        &codex,
        |event| match event {
            EventMsg::TurnDiff(ev) => {
                last_diff = Some(ev.unified_diff.clone());
                false
            }
            EventMsg::TurnComplete(_) => true,
            _ => false,
        },
        Duration::from_secs(30),
    )
    .await;

    let diff = last_diff.expect("expected TurnDiff after failed patch");
    assert!(
        diff.contains("partial/success.txt"),
        "diff should still include the successful addition: {diff}"
    );
    assert!(
        diff.contains("+ok"),
        "diff should include contents from successful patch: {diff}"
    );

    let failure_out = harness.function_call_stdout(call_failure).await;
    assert!(
        failure_out.contains("apply_patch verification failed"),
        "expected verification failure output: {failure_out}"
    );
    assert!(
        failure_out.contains("Failed to find expected lines in"),
        "expected missing context diagnostics: {failure_out}"
    );

    assert_eq!(harness.read_file_text("partial/success.txt").await?, "ok\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_clears_aggregated_diff_after_inexact_delta() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| {
        builder.with_workspace_setup(|cwd, fs| async move {
            let binary_path_uri = executor_path_uri(cwd.join("binary.dat"))?;
            fs.write_file(
                &binary_path_uri,
                vec![0xff, 0xfe, 0xfd],
                Default::default(),
                /*sandbox*/ None,
            )
            .await?;
            Ok(())
        })
    })
    .await?;
    let test = harness.test();
    let codex = test.codex.clone();

    let call_success = "agg-success";
    let call_inexact = "agg-inexact";
    // `Write` does not replace a file that is not UTF-8 text, so the file is replaced by
    // patch text in a `Bash` heredoc.
    let patch_inexact = "*** Begin Patch\n*** Add File: binary.dat\n+text\n*** End Patch";
    mount_tool_calls(
        &harness,
        vec![
            ev_write_call(
                call_success,
                &workspace_file(&harness, "partial/success.txt")?,
                "ok\n",
            ),
            ev_apply_patch_bash_call(call_inexact, patch_inexact),
        ],
        "done",
    )
    .await;

    submit_without_wait(&harness, "apply patch twice with inexact delta").await?;

    let mut last_diff: Option<String> = None;
    wait_for_event_with_timeout(
        &codex,
        |event| match event {
            EventMsg::TurnDiff(ev) => {
                last_diff = Some(ev.unified_diff.clone());
                false
            }
            EventMsg::TurnComplete(_) => true,
            _ => false,
        },
        Duration::from_secs(30),
    )
    .await;

    assert_eq!(
        last_diff.as_deref(),
        Some(""),
        "inexact delta should clear the aggregate diff"
    );
    assert_eq!(harness.read_file_text("partial/success.txt").await?, "ok\n");
    assert_eq!(harness.read_file_text("binary.dat").await?, "text\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_change_context_disambiguates_target() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    harness
        .write_file("multi_ctx.txt", "fn a\nx=10\ny=2\nfn b\nx=10\ny=20\n")
        .await?;

    let patch =
        "*** Begin Patch\n*** Update File: multi_ctx.txt\n@@ fn b\n-x=10\n+x=11\n*** End Patch";
    let call_id = "apply-ctx";
    mount_apply_patch(&harness, call_id, patch, "ok").await;

    harness.submit("apply with change_context").await?;

    let contents = harness.read_file_text("multi_ctx.txt").await?;
    assert_eq!(contents, "fn a\nx=10\ny=2\nfn b\nx=11\ny=20\n");
    Ok(())
}
