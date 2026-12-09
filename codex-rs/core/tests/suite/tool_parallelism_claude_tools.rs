// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on: the shell calls are
//! `Bash` calls, which stand for `exec_command`.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call_with_args;
use pretty_assertions::assert_eq;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shell_tools_run_in_parallel() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mut builder = test_codex()
        .with_config(claude_tools_on)
        .with_model("gpt-5.4");
    let test = builder.build(&server).await?;

    let shell_args = |call_id: &str| {
        json!({
            "command": format!(": > {call_id}.started; while [ ! -f release ]; do sleep 0.01; done; echo {call_id}"),
            "timeout": 30_000,
        })
        .to_string()
    };
    let args_one = shell_args("call-1");
    let args_two = shell_args("call-2");

    let first_response = sse(vec![
        ev_response_created("resp-1"),
        ev_function_call("call-1", "Bash", &args_one),
        ev_function_call("call-2", "Bash", &args_two),
        ev_completed("resp-1"),
    ]);
    let second_response = sse(vec![
        ev_assistant_message("msg-1", "done"),
        ev_completed("resp-2"),
    ]);
    let responses = mount_sse_sequence(&server, vec![first_response, second_response]).await;

    let release_commands = async {
        let overlap = wait_for_shell_starts(&test, &["call-1", "call-2"]).await;
        fs::write(test.cwd.path().join("release"), "")?;
        overlap
    };
    let (turn_result, overlap_result) =
        tokio::join!(run_turn(&test, "run Bash twice"), release_commands);
    overlap_result?;
    turn_result?;

    for call_id in ["call-1", "call-2"] {
        let output = responses
            .function_call_output_text(call_id)
            .expect("missing Bash output");
        assert_eq!(output, call_id);
    }

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mixed_parallel_tools_run_in_parallel() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    // The dispatch lock is held during on_tool_start. A serial call cannot reach
    // the barrier until the other call has already timed out and released the lock.
    struct Overlap {
        barrier: Barrier,
        calls: Mutex<Vec<String>>,
    }

    impl ToolLifecycleContributor for Overlap {
        fn on_tool_start<'a>(&'a self, input: ToolStartInput<'a>) -> ToolLifecycleFuture<'a> {
            Box::pin(async move {
                if timeout(Duration::from_millis(1_600), self.barrier.wait())
                    .await
                    .is_ok()
                {
                    self.calls.lock().unwrap().push(input.call_id.to_owned());
                }
            })
        }
    }

    let server = start_mock_server().await;
    let overlap = Arc::new(Overlap {
        barrier: Barrier::new(/*n*/ 2),
        calls: Mutex::default(),
    });
    let mut extensions = ExtensionRegistryBuilder::new();
    extensions.tool_lifecycle_contributor(overlap.clone());
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_model("test-gpt-5.1-codex")
        .with_extensions(Arc::new(extensions.build()))
        .build(&server)
        .await?;
    let shell_args = json!({ "command": "echo mixed" });
    let first_response = sse(vec![
        ev_response_created("resp-1"),
        ev_function_call("call-1", "test_sync_tool", "{}"),
        ev_bash_call_with_args("call-2", &shell_args),
        ev_completed("resp-1"),
    ]);
    let second_response = sse(vec![
        ev_assistant_message("msg-1", "done"),
        ev_completed("resp-2"),
    ]);
    let responses = mount_sse_sequence(&server, vec![first_response, second_response]).await;
    run_turn(&test, "mix tools").await?;
    let mut calls = overlap.calls.lock().unwrap().clone();
    calls.sort_unstable();
    assert_eq!(calls, ["call-1", "call-2"]);
    assert_eq!(
        responses.function_call_output_text("call-1").as_deref(),
        Some("ok")
    );
    // `Bash` returns the output of a command that exits with 0 by itself.
    assert_eq!(
        responses.function_call_output_text("call-2").as_deref(),
        Some("mixed")
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tool_results_grouped() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_model("test-gpt-5.1-codex")
        .build(&server)
        .await?;

    let shell_args = json!({ "command": "echo 'shell output'" });

    mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_bash_call_with_args("call-1", &shell_args),
            ev_bash_call_with_args("call-2", &shell_args),
            ev_bash_call_with_args("call-3", &shell_args),
            ev_completed("resp-1"),
        ]),
    )
    .await;
    let tool_output_request = mount_sse_once(
        &server,
        sse(vec![
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-2"),
        ]),
    )
    .await;

    run_turn(&test, "run shell three times").await?;

    let input = tool_output_request.single_request().input();

    let order = input
        .iter()
        .filter_map(|item| {
            let kind = item["type"].as_str()?;
            matches!(kind, "function_call" | "function_call_output")
                .then(|| (kind, item["call_id"].as_str().expect("call ID")))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            ("function_call", "call-1"),
            ("function_call", "call-2"),
            ("function_call", "call-3"),
            ("function_call_output", "call-1"),
            ("function_call_output", "call-2"),
            ("function_call_output", "call-3"),
        ]
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shell_tools_start_before_response_completed_when_stream_delayed() -> anyhow::Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let ids = ["call-1", "call-2", "call-3", "call-4"];
    let mut calls = vec![ev_response_created("resp-1")];
    calls.extend(ids.map(|id| {
        ev_bash_call_with_args(
            id,
            &json!({
                "command": format!("echo {id} >> {id}.started"),
                "timeout": 5_000,
            }),
        )
    }));
    let (release, gate) = oneshot::channel();
    let (server, completions) = start_streaming_sse_server(vec![
        vec![
            StreamingSseChunk {
                gate: None,
                body: sse(calls),
            },
            StreamingSseChunk {
                gate: Some(gate),
                body: sse(vec![ev_completed("resp-1")]),
            },
        ],
        vec![StreamingSseChunk {
            gate: None,
            body: sse(vec![
                ev_assistant_message("msg-1", "done"),
                ev_completed("resp-2"),
            ]),
        }],
    ])
    .await;
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_model("gpt-5.4")
        .build_with_streaming_server(&server)
        .await?;
    // Keep response.completed off the wire until all four commands have started.
    let finish_response = async {
        wait_for_shell_starts(&test, &ids).await?;
        release.send(()).expect("response should still be gated");
        completions
            .into_iter()
            .next()
            .expect("first response")
            .await?;
        Ok::<_, anyhow::Error>(())
    };
    tokio::try_join!(
        run_turn(&test, "stream delayed completion"),
        finish_response
    )?;
    for id in ids {
        assert_eq!(
            fs::read_to_string(test.cwd.path().join(format!("{id}.started")))?,
            format!("{id}\n")
        );
    }
    server.shutdown().await;
    Ok(())
}
