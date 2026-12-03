// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: marked the remaining Windows-only code; test through Claude Code's tool set

// WINDOWS-REMNANT
#![cfg(not(target_os = "windows"))]

use anyhow::Result;
use codex_protocol::models::PermissionProfile;
use core_test_support::responses::ev_edit_call;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_target_windows;
use pretty_assertions::assert_eq;

use crate::suite::apply_patch_cli::apply_patch_harness;
use crate::suite::apply_patch_cli::mount_read_then_edit;
use crate::suite::apply_patch_cli::mount_tool_calls;
use crate::suite::apply_patch_cli::mount_write;
use crate::suite::apply_patch_cli::workspace_file;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_custom_tool_call_creates_file() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let call_id = "write-add-file";
    let file_name = "custom_tool_apply_patch.txt";
    mount_write(
        &harness,
        call_id,
        file_name,
        "custom tool content\n",
        "write done",
    )
    .await?;

    harness
        .test()
        .submit_turn_with_permission_profile(
            "create a file with the write tool",
            PermissionProfile::Disabled,
        )
        .await?;

    let output = harness.function_call_stdout(call_id).await;
    assert_eq!(
        output,
        format!(
            "File created successfully at: {}",
            workspace_file(&harness, file_name)?
        )
    );

    let created_contents = harness.read_file_text(file_name).await?;
    assert_eq!(
        created_contents, "custom tool content\n",
        "expected file contents for {file_name}"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_custom_tool_call_updates_existing_file() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let call_id = "edit-update-file";
    let file_name = "custom_tool_apply_patch_existing.txt";
    harness.write_file(file_name, "before\n").await?;
    mount_read_then_edit(&harness, call_id, file_name, "before", "after", "edit done").await?;

    harness
        .test()
        .submit_turn_with_permission_profile(
            "update a file with the edit tool",
            PermissionProfile::Disabled,
        )
        .await?;

    let output = harness.function_call_stdout(call_id).await;
    assert_eq!(
        output,
        format!(
            "The file {} has been updated successfully.",
            workspace_file(&harness, file_name)?
        )
    );

    let updated_contents = harness.read_file_text(file_name).await?;
    assert_eq!(updated_contents, "after\n", "expected updated file content");

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apply_patch_custom_tool_call_reports_failure_output() -> Result<()> {
    // TODO(anp): Remove after apply-patch assertions use target-native paths.
    skip_if_target_windows!(Ok(()), "asserts POSIX failure text");
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness().await?;

    let call_id = "edit-failure";
    let missing_file = "missing_custom_tool_apply_patch.txt";
    mount_tool_calls(
        &harness,
        vec![ev_edit_call(
            call_id,
            &workspace_file(&harness, missing_file)?,
            "before",
            "after",
        )],
        "edit failure done",
    )
    .await;

    harness
        .test()
        .submit_turn_with_permission_profile("attempt a failing edit", PermissionProfile::Disabled)
        .await?;

    let output = harness.function_call_stdout(call_id).await;

    let expected_output = format!(
        "<tool_use_error>File does not exist. Note: your current working directory is {}.</tool_use_error>",
        workspace_file(&harness, "")?
    );
    assert_eq!(output, expected_output.as_str());
    assert!(!harness.path_exists(missing_file).await?);

    Ok(())
}
