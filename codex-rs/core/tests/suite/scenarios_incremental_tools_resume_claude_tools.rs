// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use pretty_assertions::assert_eq;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_tools_follow_current_settings_across_history() -> Result<()> {
    const SYNC_TOOL: &str = "test_sync_tool";
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    let server = responses::start_mock_server().await;
    let replies = (0..13)
        .map(|index| {
            let mut events = Vec::new();
            if index == 9 {
                events.push(json!({"type": "response.output_item.done", "item": {"type": "compaction", "encrypted_content": "COMPACTED_HISTORY"}}));
            }
            events.push(responses::ev_completed(&format!("lifecycle-{index}")));
            responses::sse(events)
        })
        .collect();
    let mock = responses::mount_sse_sequence(&server, replies).await;
    // `TodoWrite`, which stands for `update_plan`, is offered directly and never nested in
    // `exec`, so the tool whose presence changes the catalog is the test sync tool, which a
    // model's catalog entry turns on: nested in `exec` and offered under no other name.
    let session_builder = |enabled, mode, sync_tool, changed_catalog| {
        builder(/*incremental_tools*/ true, /*token_budget*/ false)
            .with_model_info_override("gpt-5.4", move |model| {
                model.use_responses_lite = true;
                model.tool_mode = Some(mode);
                if sync_tool {
                    model
                        .experimental_supported_tools
                        .push(SYNC_TOOL.to_string());
                }
            })
            .with_config(move |config| {
                claude_tools_on(config);
                config
                    .features
                    .set_enabled(Feature::IncrementalExecTools, enabled)
                    .expect("set incremental exec tools");
                if changed_catalog {
                    config.features.disable(Feature::ShellTool).unwrap();
                }
            })
    };
    let initial = session_builder(
        /*enabled*/ true,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ false,
        /*changed_catalog*/ false,
    )
    .build_with_auto_env(&server)
    .await?;
    initial
        .submit_turn("Begin with an incremental exec catalog.")
        .await?;
    let before_updates = session_builder(
        /*enabled*/ false,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ false,
        /*changed_catalog*/ false,
    )
    .restart_with_auto_env(&server, &initial)
    .await?;
    before_updates
        .submit_turn("Disable granular updates before any catalog change.")
        .await?;
    let enabled = session_builder(
        /*enabled*/ true,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ false,
        /*changed_catalog*/ false,
    )
    .restart_with_auto_env(&server, &before_updates)
    .await?;
    enabled
        .submit_turn("Re-enable granular updates with the same catalog.")
        .await?;
    let mixed = session_builder(
        /*enabled*/ true,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ true,
        /*changed_catalog*/ true,
    )
    .restart_with_auto_env(&server, &enabled)
    .await?;
    mixed
        .submit_turn("Add the sync tool and remove shell tools.")
        .await?;
    let disabled_after_changes = session_builder(
        /*enabled*/ false,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ true,
        /*changed_catalog*/ true,
    )
    .restart_with_auto_env(&server, &mixed)
    .await?;
    disabled_after_changes
        .submit_turn("Disable granular updates while retaining those catalog changes.")
        .await?;
    let hybrid = session_builder(
        /*enabled*/ true,
        ToolMode::CodeMode,
        /*sync_tool*/ false,
        /*changed_catalog*/ false,
    )
    .restart_with_auto_env(&server, &disabled_after_changes)
    .await?;
    hybrid
        .submit_turn("Resume in hybrid mode with the catalog flag enabled.")
        .await?;
    let returned = session_builder(
        /*enabled*/ false,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ false,
        /*changed_catalog*/ false,
    )
    .restart_with_auto_env(&server, &hybrid)
    .await?;
    returned
        .submit_turn("Return to CodeModeOnly with the sync tool still removed.")
        .await?;

    returned.codex.flush_rollout().await?;
    let mut fork_config = returned.config.clone();
    fork_config
        .model_catalog
        .as_mut()
        .expect("test model catalog")
        .models
        .iter_mut()
        .find(|model| model.slug == "gpt-5.4")
        .expect("session model in the catalog")
        .experimental_supported_tools
        .push(SYNC_TOOL.to_string());
    let forked = returned
        .thread_manager
        .fork_legacy_thread(
            ForkSnapshot::Interrupted,
            StartThreadOptions::new(fork_config),
            returned
                .codex
                .rollout_path()
                .expect("persisted parent rollout"),
        )
        .await?;
    forked
        .thread
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "Fork with the sync tool enabled and granular updates disabled.".to_string(),
            text_elements: Vec::new(),
        }]))
        .await?;
    wait_for_successful_turn(&forked.thread).await;
    forked.thread.shutdown_and_wait().await?;

    let disabled = session_builder(
        /*enabled*/ false,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ true,
        /*changed_catalog*/ false,
    )
    .restart_with_auto_env(&server, &returned)
    .await?;
    disabled
        .submit_turn("Resume with the sync tool enabled and granular updates disabled.")
        .await?;
    disabled.codex.submit(Op::Compact).await?;
    wait_for_successful_turn(&disabled.codex).await;
    disabled
        .submit_turn("Rebuild the complete catalog with granular updates disabled.")
        .await?;
    let enabled = session_builder(
        /*enabled*/ true,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ false,
        /*changed_catalog*/ false,
    )
    .restart_with_auto_env(&server, &disabled)
    .await?;
    enabled
        .submit_turn("Enable granular updates and remove the sync tool.")
        .await?;
    let resumed = session_builder(
        /*enabled*/ true,
        ToolMode::CodeModeOnly,
        /*sync_tool*/ true,
        /*changed_catalog*/ false,
    )
    .restart_with_auto_env(&server, &enabled)
    .await?;
    resumed
        .submit_turn("Resume with the sync tool enabled and granular updates enabled.")
        .await?;

    let requests = mock.requests();
    let declarations = requests
        .iter()
        .map(|request| {
            request
                .inputs_of_type("additional_tools")
                .iter()
                .filter_map(|item| responses::namespace_child_tool(item, "functions", "exec"))
                .cloned()
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        declarations.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![
            1, // Initial catalog.
            1, // Disabling before any delta keeps the existing declaration.
            1, // Enabling reuses the unchanged exec declaration.
            1, // Added and removed entries use developer messages.
            1, // Disabling keeps those messages without a forced declaration.
            2, // Hybrid mode uses ordinary declarations even with the flag enabled.
            3, // Returning with the flag disabled uses a whole declaration.
            4, // Fork adds the sync tool through a whole declaration.
            4, // Resume adds the sync tool through the same whole declaration.
            4, // Compaction samples the retained history.
            1, // Full replacement uses the current disabled flag.
            2, // Enabling with a changed catalog replaces the full declaration.
            2, // Resume adds the sync tool in a developer message.
        ]
    );
    for (before, after) in [(0, 1), (1, 2), (3, 4)] {
        assert_eq!(declarations[before], declarations[after]);
        assert_eq!(
            requests[before].message_input_texts("developer"),
            requests[after].message_input_texts("developer")
        );
        assert!(
            requests[after]
                .input()
                .starts_with(&requests[before].input())
        );
    }
    assert_eq!(
        declarations[0].last(),
        declarations[6].last(),
        "returning from hybrid restores the complete current catalog"
    );
    assert_eq!(
        declarations[7].last(),
        declarations[8].last(),
        "fork and resume publish the same complete catalog while granular updates are disabled"
    );
    let has_sync_tool = [6, 8].map(|index| {
        declarations[index].last().expect("full exec declaration")["description"]
            .as_str()
            .expect("exec description")
            .lines()
            .any(|line| line == "### `test_sync_tool`")
    });
    assert_eq!(has_sync_tool, [false, true]);
    assert_eq!(
        declarations[10].last(),
        declarations[8].last(),
        "compaction while disabled preserves the complete current catalog"
    );
    assert_eq!(declarations[11].last(), declarations[0].last());
    assert_eq!(declarations[12], declarations[11]);
    let exec_definition_updates = requests
        .iter()
        .map(|request| {
            request
                .message_input_texts("developer")
                .into_iter()
                .filter(|text| {
                    text.starts_with(
                        "Use these definitions and namespace instructions with `functions.exec`.",
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        exec_definition_updates
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        vec![0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1]
    );
    for index in [3, 12] {
        let update = &exec_definition_updates[index][0];
        assert_eq!(
            update
                .lines()
                .filter(|line| *line != "## Namespace: functions")
                .filter(|line| line.starts_with("## ") || line.starts_with("### "))
                .collect::<Vec<_>>(),
            vec!["### `test_sync_tool`"]
        );
    }
    assert_eq!(
        exec_definition_updates[3], exec_definition_updates[4],
        "disabling granular updates retains the previously published definitions"
    );
    assert_eq!(
        exec_definition_updates[8], exec_definition_updates[9],
        "compaction receives retained definitions without repeating them"
    );
    let removal_notices = requests
        .iter()
        .map(|request| {
            request
                .message_input_texts("developer")
                .into_iter()
                .filter(|text| text.contains("- Tool: tools.Bash"))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(removal_notices[3].len(), 1);
    assert_eq!(removal_notices[3], removal_notices[4]);
    assert!(removal_notices[10].is_empty());
    assert!(removal_notices[12].is_empty());
    Ok(())
}
