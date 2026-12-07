// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call_with_args;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_sandbox;
use core_test_support::skip_if_target_windows;
use pretty_assertions::assert_eq;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn write_stdin_clamps_model_requested_max_output_tokens_to_policy() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    // TODO(anp): Remove after unified-exec interactive fixtures support Windows/ConPTY.
    skip_if_target_windows!(Ok(()), "uses POSIX read/while and Unix TTY semantics");
    skip_if_no_network!(Ok(()));
    skip_if_sandbox!(Ok(()));

    let server = start_mock_server().await;

    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_model("gpt-5.5")
        .with_config(|config| {
            config.tool_output_token_limit = Some(50);
            config
                .features
                .enable(Feature::ShellSnapshotV2)
                .expect("test config should allow ShellSnapshotV2");
        });
    let mut test = builder.build_with_auto_env(&server).await?;
    let metrics = MetricsClient::new(
        MetricsConfig::in_memory("test", "test", "1", Default::default()).with_runtime_reader(),
    )?;
    let mut options = test.start_thread_options().await;
    options.thread_extension_init.insert(metrics.clone());
    let thread = test.thread_manager.start_thread(options).await?;
    test.codex.shutdown_and_wait().await?;
    test.codex = thread.thread;
    test.session_configured = thread.session_configured;

    let start_call_id = "uexec-stdin-clamp-start";
    let start_args = serde_json::json!({
        "command": "printf 'READY\\n'; read trigger; line_number=1; while [ \"$line_number\" -le 999 ]; do printf 'STDIN-LINE-%04d yyyyyyyyyyyyyyyyyyyy\\n' \"$line_number\"; line_number=$((line_number + 1)); done",
        "interactive": true,
    });

    let stdin_call_id = "uexec-stdin-clamped-max-output";
    let stdin_args = serde_json::json!({
        "chars": "go\n",
        "session_id": 1000,
        "yield_time_ms": 3_000,
        "max_output_tokens": 70_000,
    });

    let responses = vec![
        sse(vec![
            ev_response_created("resp-1"),
            ev_bash_call_with_args(start_call_id, &start_args),
            ev_completed("resp-1"),
        ]),
        sse(vec![
            ev_response_created("resp-2"),
            ev_function_call(
                stdin_call_id,
                "write_stdin",
                &serde_json::to_string(&stdin_args)?,
            ),
            ev_completed("resp-2"),
        ]),
        sse(vec![
            ev_response_created("resp-3"),
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-3"),
        ]),
    ];
    mount_sse_sequence(&server, responses).await;

    submit_unified_exec_turn(
        &test,
        "run clamped write_stdin output test",
        PermissionProfile::Disabled,
    )
    .await?;

    let start_output = wait_for_raw_tool_output(&test, start_call_id).await;
    assert_eq!(
        background_session_id(&start_output),
        Some("1000"),
        "start command should leave a running process for write_stdin: {start_output:?}"
    );

    let stdin_output = wait_for_raw_unified_exec_output(&test, stdin_call_id).await?;
    assert_eq!(stdin_output.original_token_count, Some(9_492));
    let stdin_output_text = stdin_output.output.replace("\r\n", "\n");
    assert_regex_match(
        r"(?s)^Warning: truncated output \(original token count: 9492\)\nTotal output lines: 1000\n\ngo\nSTDIN.*…\d+ tokens truncated…y+\n$",
        &stdin_output_text,
    );
    assert_eq!(stdin_output_text.matches("tokens truncated").count(), 1);

    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;

    // The initial call waits for the first yield. The later write_stdin must not count again.
    let snapshot = metrics.snapshot()?;
    let counter = |name: &str| {
        let metric = snapshot
            .scope_metrics()
            .flat_map(ScopeMetrics::metrics)
            .find(|metric| metric.name() == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        let AggregatedMetrics::U64(MetricData::Sum(sum)) = metric.data() else {
            panic!("expected counter {name}");
        };
        let mut points = sum.data_points();
        let point = points.next().expect("one counter series");
        assert!(
            points.next().is_none(),
            "unexpected extra series for {name}"
        );
        let tags = point
            .attributes()
            .map(|tag| (tag.key.as_str(), tag.value.to_string()))
            .collect::<HashMap<_, _>>();
        (tags, point.value())
    };
    let (tags, total_ms) = counter(EXEC_COMMAND_INITIAL_OUTPUT_COLLECTION_TOTAL_METRIC);
    assert_eq!(tags["shell_snapshot_mode"], "v2");
    assert_eq!(
        counter(EXEC_COMMAND_INITIAL_OUTPUT_COLLECTION_COUNT_METRIC),
        (tags, 1)
    );
    // Bash's background-start message carries no wall time to compare the counter with.
    assert!(total_ms > 0);

    Ok(())
}

/// The session id in the result of a `Bash` call that left its command running in the
/// background.
fn background_session_id(output: &str) -> Option<&str> {
    output
        .strip_prefix("Command running in background with ID: ")?
        .split_once('.')
        .map(|(id, _)| id)
}

async fn wait_for_raw_tool_output(test: &TestCodex, call_id: &str) -> String {
    wait_for_event_match(&test.codex, |event| match event {
        EventMsg::RawResponseItem(raw) => match &raw.item {
            ResponseItem::FunctionCallOutput {
                call_id: Some(output_call_id),
                output,
                ..
            } if output_call_id == call_id => output.text_content().map(str::to_string),
            _ => None,
        },
        _ => None,
    })
    .await
}
