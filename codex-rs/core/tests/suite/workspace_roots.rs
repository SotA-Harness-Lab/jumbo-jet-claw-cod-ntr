// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: marked the remaining Windows-only code; test through Claude Code's tool set

use anyhow::Context;
use anyhow::Result;
use codex_core::EnvironmentConfig;
use codex_exec_server::CreateDirectoryOptions;
use codex_exec_server::RemoveOptions;
use codex_protocol::config_types::WindowsSandboxLevel;
use codex_protocol::models::PermissionProfile;
use codex_protocol::models::PermissionProfileSnapshot;
use codex_protocol::permissions::NetworkSandboxPolicy;
use codex_protocol::sandbox::SandboxType;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathUri;
// WINDOWS-REMNANT
#[cfg(windows)]
use core_test_support::PathExt;
use core_test_support::TestTargetOs;
use core_test_support::responses::ResponseMock;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_bash_call;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::ev_write_call;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_wine_exec;
use core_test_support::test_codex::TestCodex;
use core_test_support::test_codex::test_codex;
use core_test_support::test_target_os;
use test_case::test_case;
use wiremock::MockServer;

const PATCH_CALL_ID: &str = "workspace-root-patch";
const COMMAND_CALL_ID: &str = "workspace-root-command";

fn workspace_roots_profile() -> PermissionProfile {
    PermissionProfile::workspace_write_with(
        &[],
        NetworkSandboxPolicy::Restricted,
        /*exclude_tmpdir_env_var*/ true,
        /*exclude_slash_tmp*/ true,
    )
}

async fn workspace_roots_test(server: &MockServer) -> Result<TestCodex> {
    let mut builder = test_codex().with_config(|config| {
        // WINDOWS-REMNANT
        #[cfg(windows)]
        {
            config.cwd = dunce::canonicalize(config.cwd.as_path())
                .expect("test workspace should be canonicalizable")
                .abs();
        }
        config.workspace_roots = vec![config.cwd.clone()];
        config.set_windows_sandbox_enabled(/*value*/ true);
    });
    builder.build_with_auto_env(server).await
}

fn outside_workspace_path(test: &TestCodex, file_name: &str) -> Result<PathUri> {
    let file_name = format!("codex-workspace-roots-{}-{file_name}", std::process::id());
    PathUri::from_abs_path(&test.config.cwd)
        .parent()
        .context("test workspace should have a parent")?
        .join(&file_name)
        .map_err(Into::into)
}

fn sibling_workspace_root_name(cwd: &AbsolutePathBuf, suffix: &str) -> String {
    let cwd_name = cwd
        .file_name()
        .expect("test workspace should have a file name")
        .to_string_lossy();
    format!("{cwd_name}-{suffix}")
}

/// The command that writes `contents` to `path`, a path relative to the workspace or an
/// absolute one.
fn write_command(path: &str, contents: &str) -> String {
    match test_target_os() {
        TestTargetOs::Linux | TestTargetOs::MacOs => {
            format!("printf %s '{contents}' > '{path}'")
        }
        TestTargetOs::Windows => format!("echo {contents}>{path}"),
    }
}

/// Mounts a turn in which the model writes `file_contents` to the file `file_path` with
/// `Write`, then writes `command_contents` to `command_path` with a `Bash` command.
async fn mount_write_and_command_calls(
    server: &MockServer,
    file_path: &PathUri,
    file_contents: &str,
    command_path: &str,
    command_contents: &str,
) -> Result<ResponseMock> {
    Ok(mount_sse_sequence(
        server,
        vec![
            sse(vec![
                ev_response_created("resp-1"),
                ev_write_call(
                    PATCH_CALL_ID,
                    &file_path.inferred_native_path_string(),
                    file_contents,
                ),
                ev_completed("resp-1"),
            ]),
            sse(vec![
                ev_response_created("resp-2"),
                ev_bash_call(
                    COMMAND_CALL_ID,
                    &write_command(command_path, command_contents),
                ),
                ev_completed("resp-2"),
            ]),
            sse(vec![
                ev_response_created("resp-3"),
                ev_assistant_message("msg-1", "done"),
                ev_completed("resp-3"),
            ]),
        ],
    )
    .await)
}

async fn submit_workspace_turn(test: &TestCodex, prompt: &str) -> Result<()> {
    test.submit_turn_with_permission_profile(prompt, workspace_roots_profile())
        .await
}

async fn read_file(test: &TestCodex, path: &PathUri) -> Result<String> {
    Ok(String::from_utf8(
        test.fs()
            .read_file(path, Default::default(), /*sandbox*/ None)
            .await?,
    )?)
}

async fn remove_files(test: &TestCodex, paths: &[&PathUri]) -> Result<()> {
    for path in paths {
        test.fs()
            .remove(
                path,
                RemoveOptions {
                    recursive: false,
                    force: true,
                    follow_symlinks: true,
                },
                /*sandbox*/ None,
            )
            .await?;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_roots_allow_file_and_command_writes() -> Result<()> {
    const PATCH_CONTENTS: &str = "workspace root patch access";
    const COMMAND_CONTENTS: &str = "workspace root command access";

    skip_if_wine_exec!(
        Ok(()),
        "Wine does not emulate Windows restricted-token and ACL sandbox semantics"
    );

    let server = start_mock_server().await;
    let test = workspace_roots_test(&server).await?;
    let cwd = PathUri::from_abs_path(&test.config.cwd);
    let patch_path = cwd.join("workspace-root-patch.txt")?;
    let command_path = cwd.join("workspace-root-command.txt")?;

    let response_mock = mount_write_and_command_calls(
        &server,
        &patch_path,
        &format!("{PATCH_CONTENTS}\n"),
        "workspace-root-command.txt",
        COMMAND_CONTENTS,
    )
    .await?;
    submit_workspace_turn(&test, "write files inside the workspace roots").await?;

    let request = response_mock
        .last_request()
        .context("model should receive both workspace-root tool results")?;
    let (patch_output, patch_success) = request
        .function_call_output_content_and_success(PATCH_CALL_ID)
        .context("write result should be present")?;
    assert_ne!(patch_success, Some(false));
    assert_eq!(
        patch_output,
        Some(format!(
            "File created successfully at: {}",
            patch_path.inferred_native_path_string()
        ))
    );

    let (_, command_success) = request
        .function_call_output_content_and_success(COMMAND_CALL_ID)
        .context("command result should be present")?;
    assert_ne!(command_success, Some(false));
    assert_eq!(
        read_file(&test, &patch_path).await?,
        format!("{PATCH_CONTENTS}\n")
    );
    assert_eq!(
        read_file(&test, &command_path).await?.trim_end(),
        COMMAND_CONTENTS
    );

    remove_files(&test, &[&patch_path, &command_path]).await
}

#[test_case(false; "thread-owned secondary root")]
#[test_case(true; "owner-resolved secondary root")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_roots_allow_file_and_command_writes_in_secondary_root(
    owner_resolved_roots: bool,
) -> Result<()> {
    const SECONDARY_ROOT_NAME: &str = "secondary-workspace-root";
    const COMMAND_CONTENTS: &str = "secondary root command";

    skip_if_wine_exec!(
        Ok(()),
        "Wine does not emulate Windows restricted-token and ACL sandbox semantics"
    );

    let server = start_mock_server().await;
    let mut builder = test_codex()
        .with_config(move |config| {
            // WINDOWS-REMNANT
            #[cfg(windows)]
            {
                config.cwd = dunce::canonicalize(config.cwd.as_path())
                    .expect("primary workspace root should be canonicalizable")
                    .abs();
            }
            let secondary_root = config
                .cwd
                .parent()
                .expect("workspace should have a parent")
                .join(sibling_workspace_root_name(
                    &config.cwd,
                    SECONDARY_ROOT_NAME,
                ));
            config.workspace_roots = vec![config.cwd.clone()];
            if !owner_resolved_roots {
                config.workspace_roots.push(secondary_root);
            }
            // Owner-provided sandbox settings must work independently of thread defaults.
            config.set_windows_sandbox_enabled(!owner_resolved_roots);
        })
        .with_workspace_setup(|cwd, fs| async move {
            let secondary_root = cwd
                .parent()
                .context("workspace should have a parent")?
                .join(sibling_workspace_root_name(&cwd, SECONDARY_ROOT_NAME));
            fs.create_directory(
                &PathUri::from_abs_path(&secondary_root),
                CreateDirectoryOptions {
                    recursive: true,
                    follow_symlinks: true,
                },
                /*sandbox*/ None,
            )
            .await?;
            Ok(())
        });
    let test = builder.build_with_auto_env(&server).await?;
    let secondary_root_name = sibling_workspace_root_name(&test.config.cwd, SECONDARY_ROOT_NAME);
    let secondary_root = PathUri::from_abs_path(&test.config.cwd)
        .parent()
        .context("workspace should have a parent")?
        .join(&secondary_root_name)?;
    if owner_resolved_roots {
        let selection = test
            .codex
            .environment_selections()
            .await
            .into_iter()
            .next()
            .context("thread should select its executor environment")?;
        test.codex
            .environment_ready(
                &selection,
                EnvironmentConfig {
                    environment_hooks: Default::default(),
                    allow_login_shell: test.config.permissions.allow_login_shell,
                    workspace_roots: vec![selection.cwd.clone(), secondary_root.clone()],
                    permission_profile: PermissionProfileSnapshot::legacy(
                        workspace_roots_profile(),
                    ),
                    shell_environment_policy: Default::default(),
                    windows_sandbox_level: WindowsSandboxLevel::RestrictedToken,
                    windows_sandbox_type: SandboxType::WindowsRestrictedToken,
                    use_legacy_landlock: test.config.features.use_legacy_landlock(),
                    exec_policy: None,
                    plugins: Default::default(),
                    mcp_policy: None,
                    network_policy: None,
                    selected_capability_roots: Vec::new(),
                },
            )
            .await?;
    }
    let patched_file = secondary_root.join("secondary-root-patch.txt")?;
    let response_mock = mount_write_and_command_calls(
        &server,
        &patched_file,
        "secondary root\n",
        &format!("../{secondary_root_name}/secondary-root-command.txt"),
        COMMAND_CONTENTS,
    )
    .await?;

    submit_workspace_turn(&test, "write in the secondary workspace root").await?;

    let request = response_mock
        .last_request()
        .context("model should receive the write and command results")?;
    let (patch_output, patch_success) = request
        .function_call_output_content_and_success(PATCH_CALL_ID)
        .context("write result should be present")?;
    assert_ne!(patch_success, Some(false), "{patch_output:?}");
    assert!(
        !patch_output
            .as_deref()
            .is_some_and(|output| output.contains("patch rejected")),
        "{patch_output:?}"
    );
    assert_eq!(read_file(&test, &patched_file).await?, "secondary root\n");
    let (_, command_success) = request
        .function_call_output_content_and_success(COMMAND_CALL_ID)
        .context("command result should be present")?;
    assert_ne!(command_success, Some(false));
    let command_file = secondary_root.join("secondary-root-command.txt")?;
    assert_eq!(
        read_file(&test, &command_file).await?.trim_end(),
        COMMAND_CONTENTS
    );

    test.fs()
        .remove(
            &secondary_root,
            RemoveOptions {
                recursive: true,
                force: true,
                follow_symlinks: true,
            },
            /*sandbox*/ None,
        )
        .await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_roots_allow_patches_but_protect_metadata_directories() -> Result<()> {
    const PATCH_CONTENTS: &str = "workspace root patch access";
    const PROTECTED_METADATA_DIRECTORIES: [&str; 4] = [".git", ".agents", ".codex", ".aws"];

    skip_if_wine_exec!(
        Ok(()),
        "Wine does not emulate Windows restricted-token and ACL sandbox semantics"
    );

    let server = start_mock_server().await;
    let test = workspace_roots_test(&server).await?;
    let cwd = PathUri::from_abs_path(&test.config.cwd);
    let allowed_path = cwd.join("workspace-root-allowed-patch.txt")?;
    for directory in PROTECTED_METADATA_DIRECTORIES {
        test.fs()
            .create_directory(
                &cwd.join(directory)?,
                CreateDirectoryOptions {
                    recursive: true,
                    follow_symlinks: true,
                },
                /*sandbox*/ None,
            )
            .await?;
    }

    let mut patch_calls = vec![
        ev_response_created("resp-1"),
        ev_write_call(
            PATCH_CALL_ID,
            &allowed_path.inferred_native_path_string(),
            &format!("{PATCH_CONTENTS}\n"),
        ),
    ];
    for directory in PROTECTED_METADATA_DIRECTORIES {
        let call_id = format!("workspace-root-protected-{directory}");
        let protected_path = cwd.join(directory)?.join("protected.txt")?;
        patch_calls.push(ev_write_call(
            &call_id,
            &protected_path.inferred_native_path_string(),
            "metadata write\n",
        ));
    }
    patch_calls.push(ev_completed("resp-1"));
    let response_mock = mount_sse_sequence(
        &server,
        vec![
            sse(patch_calls),
            sse(vec![
                ev_response_created("resp-2"),
                ev_assistant_message("msg-1", "done"),
                ev_completed("resp-2"),
            ]),
        ],
    )
    .await;

    submit_workspace_turn(&test, "write in the workspace and protected metadata").await?;

    let request = response_mock
        .last_request()
        .context("model should receive every workspace-root write result")?;
    let (_, patch_success) = request
        .function_call_output_content_and_success(PATCH_CALL_ID)
        .context("workspace write result should be present")?;
    assert_ne!(patch_success, Some(false));
    assert_eq!(
        read_file(&test, &allowed_path).await?,
        format!("{PATCH_CONTENTS}\n")
    );

    for directory in PROTECTED_METADATA_DIRECTORIES {
        let call_id = format!("workspace-root-protected-{directory}");
        let (output, success) = request
            .function_call_output_content_and_success(&call_id)
            .with_context(|| format!("{directory} write result should be present"))?;
        assert_ne!(success, Some(true));
        assert!(
            output
                .as_deref()
                .is_some_and(|output| output.contains("outside of the project")),
            "{directory} write should be denied, got {output:?}"
        );
        let protected_path = cwd.join(directory)?.join("protected.txt")?;
        let error = test
            .fs()
            .get_metadata(&protected_path, Default::default(), /*sandbox*/ None)
            .await
            .expect_err("protected metadata file should not be created");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    }

    remove_files(&test, &[&allowed_path]).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_roots_deny_file_and_command_writes_outside_roots() -> Result<()> {
    const PATCH_CONTENTS: &str = "outside workspace root patch";
    const COMMAND_CONTENTS: &str = "outside workspace root command";

    skip_if_wine_exec!(
        Ok(()),
        "Wine does not emulate Windows restricted-token and ACL sandbox semantics"
    );

    let server = start_mock_server().await;
    let test = workspace_roots_test(&server).await?;
    let patch_path = outside_workspace_path(&test, "outside-patch.txt")?;
    let command_path = outside_workspace_path(&test, "outside-command.txt")?;
    let command_path_display = command_path.inferred_native_path_string();

    let response_mock = mount_write_and_command_calls(
        &server,
        &patch_path,
        &format!("{PATCH_CONTENTS}\n"),
        &command_path_display,
        COMMAND_CONTENTS,
    )
    .await?;
    submit_workspace_turn(&test, "try to write files outside the workspace roots").await?;

    let request = response_mock
        .last_request()
        .context("model should receive both denied tool results")?;
    let (patch_output, patch_success) = request
        .function_call_output_content_and_success(PATCH_CALL_ID)
        .context("denied write result should be present")?;
    assert_ne!(patch_success, Some(true));
    assert!(
        patch_output
            .as_deref()
            .is_some_and(|output| output.contains("outside of the project")),
        "write should be denied outside the workspace roots, got {patch_output:?}"
    );

    let (command_output, _) = request
        .function_call_output_content_and_success(COMMAND_CALL_ID)
        .context("denied command result should be present")?;
    let command_output = command_output.context("denied command output should be present")?;
    assert!(
        command_output.contains("Access is denied")
            || command_output.contains(&command_path_display),
        "outside command should be denied, got {command_output:?}"
    );
    assert!(
        test.fs()
            .read_file(&patch_path, Default::default(), /*sandbox*/ None)
            .await
            .is_err()
    );
    assert!(
        test.fs()
            .read_file(&command_path, Default::default(), /*sandbox*/ None)
            .await
            .is_err()
    );

    Ok(())
}
