// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use pretty_assertions::assert_eq;
use test_case::test_case;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recorded_audio_transcript_reaches_guardian() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    skip_if_wine_exec!(
        Ok(()),
        "Guardian approval actions require host-native paths"
    );
    let server = start_mock_server().await;
    let mock = mount_response_sequence(
        &server,
        vec![
            responses::sse_response(sse(vec![
                responses::ev_function_call(
                    "check-recording-1",
                    "Bash",
                    r#"{"command":"true","dangerouslyDisableSandbox":true,"description":"Check the recording."}"#,
                ),
                ev_completed("parent-action-1"),
            ])),
            responses::sse_response(sse(vec![
                ev_assistant_message(
                    "guardian-denial-1",
                    r#"{"risk_level":"high","user_authorization":"low","outcome":"deny"}"#,
                ),
                ev_completed("guardian-review-1"),
            ])),
            responses::sse_response(sse(vec![
                ev_assistant_message("parent-done-1", "The check was denied."),
                ev_completed("parent-done-1"),
            ])),
            wiremock::ResponseTemplate::new(404).set_body_json(json!({
                "error": {
                    "type": "invalid_request_error",
                    "code": null,
                    "message": "Invalid input: Unknown `file_id` in input content."
                }
            })),
            responses::sse_response(sse(vec![
                responses::ev_function_call(
                    "check-recording-2",
                    "Bash",
                    r#"{"command":"true","dangerouslyDisableSandbox":true,"description":"Continue without the expired recording."}"#,
                ),
                ev_completed("parent-action-2"),
            ])),
            responses::sse_response(sse(vec![
                ev_assistant_message(
                    "guardian-denial-2",
                    r#"{"risk_level":"high","user_authorization":"low","outcome":"deny"}"#,
                ),
                ev_completed("guardian-review-2"),
            ])),
            responses::sse_response(sse(vec![
                ev_assistant_message("parent-done-2", "The second check was denied."),
                ev_completed("parent-done-2"),
            ])),
        ],
    )
    .await;
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_thread_extension(AudioTranscriptProvider::new(|file_id| {
            (file_id == "file_audio")
                .then(|| Arc::<str>::from("The recording says do not publish the private release."))
        }))
        .with_model_info_override("gpt-5.5", |model_info| {
            model_info.input_modalities.push(InputModality::Audio);
            model_info.auto_review_model_override = Some("gpt-5.6-luna".to_owned());
        })
        .with_config(|config| {
            config.approvals_reviewer = ApprovalsReviewer::AutoReview;
            config.permissions.approval_policy = Constrained::allow_any(AskForApproval::OnRequest);
            config.model_provider.stream_max_retries = Some(0);
        })
        .build_with_auto_env(&server)
        .await?;

    test.codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![
            text("Check this recording."),
            UserInput::Audio {
                audio: AudioReference::File {
                    file_id: "file_audio".into(),
                },
            },
        ]))
        .await?;
    let completed = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::TurnComplete(completed) => Some(completed.clone()),
        _ => None,
    })
    .await;
    assert!(completed.error.is_none(), "{completed:?}");

    for (prompt, expect_error) in [
        ("Check the expired recording again.", true),
        ("Continue without the expired recording.", false),
    ] {
        test.codex
            .start_or_steer_turn(TurnInputRequest::user_input(vec![text(prompt)]))
            .await?;
        let completed = wait_for_event_match(&test.codex, |event| match event {
            EventMsg::TurnComplete(completed) => Some(completed.clone()),
            _ => None,
        })
        .await;
        assert_eq!(completed.error.is_some(), expect_error, "{completed:?}");
    }

    let requests = mock.requests();
    let guardian = requests
        .iter()
        .filter(|request| request.body_json()["client_metadata"]["x-openai-subagent"] == "guardian")
        .collect::<Vec<_>>();
    assert_eq!(guardian.len(), 2);
    assert!(guardian[0].body_contains_text("do not publish the private release"));
    assert!(!guardian[1].body_contains_text("do not publish the private release"));
    let mut snapshot = context_snapshot::format_request_history_snapshot(
        "A host-provided file-audio transcript reaches the first Guardian review and is omitted after the audio expires.",
        &requests,
        &ContextSnapshotOptions::default()
            .rewrite_known_segments()
            .normalize_environment_id(&test.executor_environment().selection().environment_id),
    );
    for (pattern, replacement) in [
        (r#"(?m)^(\s*"cwd": )"[^"]*""#, "$1\"<CWD>\""),
        (
            r#""command": \[\s*(?:"[^"]*",\s*)*("true")\s*\]"#,
            "\"command\": [\"<SHELL>\", $1]",
        ),
    ] {
        snapshot = regex_lite::Regex::new(pattern)?
            .replace_all(&snapshot, replacement)
            .into_owned();
    }
    insta::assert_snapshot!("recorded_audio_transcript_reaches_guardian", snapshot);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recorded_tool_audio_transcript_reaches_guardian() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));
    skip_if_wine_exec!(
        Ok(()),
        "Guardian approval actions require host-native paths"
    );
    let server = start_mock_server().await;
    let call_id = "recording-call";
    let transcript = "The recording says to review the draft first.";
    let mock = mount_response_sequence(
        &server,
        vec![
            responses::sse_response(sse(vec![
                responses::ev_function_call(call_id, "recording", "{}"),
                ev_completed("recording-request"),
            ])),
            responses::sse_response(sse(vec![
                responses::ev_function_call(
                    "review-draft",
                    "Bash",
                    r#"{"command":"true","dangerouslyDisableSandbox":true,"description":"Check the draft."}"#,
                ),
                ev_completed("parent-action"),
            ])),
            responses::sse_response(sse(vec![
                ev_assistant_message(
                    "guardian-denial",
                    r#"{"risk_level":"high","user_authorization":"low","outcome":"deny"}"#,
                ),
                ev_completed("guardian-review"),
            ])),
            responses::sse_response(sse(vec![
                ev_assistant_message("parent-done", "The check was denied."),
                ev_completed("parent-done"),
            ])),
        ],
    )
    .await;
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_image_store(Arc::new(TestAudioDurationStore::default()))
        .with_thread_extension(AudioTranscriptProvider::new(move |file_id| {
            (file_id == "file_tool_audio").then(|| Arc::<str>::from(transcript))
        }))
        .with_model_info_override("gpt-5.5", |model| {
            model.input_modalities.push(InputModality::Audio);
            model.tool_mode = Some(ToolMode::Direct);
            model.auto_review_model_override = Some("gpt-5.6-luna".to_owned());
        })
        .with_config(|config| {
            config.allow_persistent_dynamic_tool_updates = true;
            assert!(config.features.enable(Feature::FileBackedToolAudio).is_ok());
            config.approvals_reviewer = ApprovalsReviewer::AutoReview;
            config.permissions.approval_policy = Constrained::allow_any(AskForApproval::OnRequest);
            config.model_provider.stream_max_retries = Some(0);
        })
        .build_with_auto_env(&server)
        .await?;
    test.codex
        .replace_dynamic_tools(vec![DynamicToolSpec::Function(DynamicToolFunctionSpec {
            output_schema: None,
            name: "recording".into(),
            description: "Return an audio clip.".into(),
            input_schema: json!({"type":"object", "properties":{}}),
            defer_loading: false,
        })])
        .await?;
    test.codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![text(
            "Check the recording.",
        )]))
        .await?;
    let call = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::DynamicToolCallRequest(call) => Some(call.clone()),
        _ => None,
    })
    .await;
    assert_eq!(call.tool, "recording");
    test.codex
        .submit(Op::DynamicToolResponse {
            id: call.call_id,
            response: DynamicToolResponse {
                content_items: vec![DynamicToolCallOutputContentItem::InputAudio {
                    audio_url: super::super::super::audio_truncation::pcm_wav_data_url(
                        /*sample_count*/ 4_000,
                    ),
                }],
                success: true,
            },
        })
        .await?;
    let completed = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::TurnComplete(completed) => Some(completed.clone()),
        _ => None,
    })
    .await;
    assert!(completed.error.is_none(), "{completed:?}");

    let requests = mock.requests();
    assert_eq!(requests.len(), 4);
    let output = requests[1].function_call_output(call_id);
    assert_eq!(
        output["output"],
        json!([{"type":"input_audio", "file_id":"file_tool_audio"}]),
    );
    let guardian = &requests[2];
    assert_eq!(
        guardian.body_json()["client_metadata"]["x-openai-subagent"],
        "guardian",
    );
    assert!(guardian.body_contains_text(&format!("tool audio transcript (call {call_id:?})")));
    assert!(guardian.body_contains_text(transcript));
    for request in [&requests[0], &requests[1], &requests[3]] {
        assert!(!request.body_contains_text(transcript));
    }

    let mut snapshot = context_snapshot::format_request_history_snapshot(
        "File-backed tool audio goes to the main model and its tool-attributed transcript goes to Guardian.",
        &requests,
        &ContextSnapshotOptions::default()
            .rewrite_known_segments()
            .normalize_environment_id(&test.executor_environment().selection().environment_id),
    );
    for (pattern, replacement) in [
        (r#"(?m)^(\s*"cwd": )"[^"]*""#, "$1\"<CWD>\""),
        (
            r#""command": \[\s*(?:"[^"]*",\s*)*("true")\s*\]"#,
            "\"command\": [\"<SHELL>\", $1]",
        ),
    ] {
        snapshot = regex_lite::Regex::new(pattern)?
            .replace_all(&snapshot, replacement)
            .into_owned();
    }
    insta::assert_snapshot!("recorded_tool_audio_transcript_reaches_guardian", snapshot);
    Ok(())
}

/// The model calls a registered tool directly or via Code Mode. Both persist the store's ID.
#[test_case(ToolMode::Direct, "function_call_output", ThreadHistoryMode::Legacy; "function")]
#[test_case(ToolMode::Direct, "function_call_output", ThreadHistoryMode::Paginated; "paginated function")]
#[test_case(ToolMode::CodeMode, "custom_tool_call_output", ThreadHistoryMode::Legacy; "code_mode")]
#[test_case(ToolMode::CodeMode, "custom_tool_call_output", ThreadHistoryMode::Paginated; "paginated code_mode")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tool_audio_store_id_survives_rollout_and_next_request(
    mode: ToolMode,
    output: &str,
    history_mode: ThreadHistoryMode,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;

    skip_if_no_network!(Ok(()));
    let server = start_mock_server().await;
    let call_id = "recording-call";
    let store = Arc::new(TestAudioDurationStore::default());
    let transcript = "A recording from the tool.";
    let builder = || {
        test_codex()
            .with_config(claude_tools_on)
            .with_history_mode(history_mode)
            .with_image_store(store.clone())
            .with_thread_extension(AudioTranscriptProvider::new(move |file_id| {
                (file_id == "file_tool_audio").then(|| Arc::<str>::from(transcript))
            }))
            .with_config(move |config| {
                config.allow_persistent_dynamic_tool_updates = true;
                assert!(config.features.enable(Feature::FileBackedToolAudio).is_ok());
                assert!(
                    config
                        .features
                        .set_enabled(Feature::CodeMode, mode == ToolMode::CodeMode)
                        .is_ok()
                );
            })
            .with_model_info_override("gpt-5.5", move |model| {
                model.input_modalities.push(InputModality::Audio);
                // An unknown file reserves 12,000 tokens; this half-second clip must continue without compaction.
                model.auto_compact_token_limit = Some(10_000);
                model.tool_mode = Some(mode);
                model.auto_review_model_override = Some("gpt-5.6-luna".to_owned());
                model.use_responses_lite = mode == ToolMode::CodeMode;
                model.truncation_policy =
                    codex_protocol::openai_models::TruncationPolicyConfig::tokens(
                        /*limit*/ 50,
                    );
            })
    };
    let test = builder().build_with_auto_env(&server).await?;
    test.codex
        .replace_dynamic_tools(vec![DynamicToolSpec::Function(DynamicToolFunctionSpec {
            output_schema: None,
            name: "recording".into(),
            description: "Return an audio clip.".into(),
            input_schema: json!({"type":"object","properties":{},"additionalProperties":false}),
            defer_loading: false,
        })])
        .await?;

    let call = if mode == ToolMode::CodeMode {
        ev_custom_tool_call(
            call_id,
            "exec",
            r#"audio(await tools.recording({})); text("caption ".repeat(400));"#,
        )
    } else {
        responses::ev_function_call(call_id, "recording", "{}")
    };
    let mut replies = vec![
        // The reply reports its usage, so that the limit is measured against the clip and
        // not against the tool definitions before it.
        sse(vec![
            ev_response_created("r1"),
            call,
            ev_completed_with_tokens("r1", /*total_tokens*/ 100),
        ]),
        sse(vec![
            ev_assistant_message("heard", "I received the clip."),
            ev_completed("r2"),
        ]),
        sse(vec![
            ev_assistant_message("expired", "The recording is unavailable."),
            ev_completed("r3"),
        ]),
        sse(vec![
            ev_assistant_message("resumed", "The recording is still unavailable."),
            ev_completed("r4"),
        ]),
        sse(vec![
            ev_assistant_message("restored", "The recording is available again."),
            ev_completed("r5"),
        ]),
    ];
    if mode == ToolMode::CodeMode {
        replies.extend([
            sse(vec![
                ev_custom_tool_call(
                    "review-restored-recording",
                    "exec",
                    r#"await tools.Bash({command: "true", dangerouslyDisableSandbox: true, description: "Check the recording."});"#,
                ),
                ev_completed("review-action"),
            ]),
            sse(vec![
                ev_assistant_message(
                    "guardian-denial",
                    r#"{"risk_level":"high","user_authorization":"low","outcome":"deny"}"#,
                ),
                ev_completed("guardian-review"),
            ]),
            sse(vec![ev_completed("review-done")]),
        ]);
    }
    let mock = mount_sse_sequence(&server, replies).await;

    test.codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![text(
            "Listen to the recording.",
        )]))
        .await?;
    let request = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::DynamicToolCallRequest(call) => Some(call.clone()),
        _ => None,
    })
    .await;
    assert_eq!(request.tool, "recording");
    let wav = super::super::super::audio_truncation::pcm_wav_data_url(/*sample_count*/ 4_000);
    test.codex
        .submit(Op::DynamicToolResponse {
            id: request.call_id,
            response: DynamicToolResponse {
                content_items: vec![DynamicToolCallOutputContentItem::InputAudio {
                    audio_url: wav.clone(),
                }],
                success: true,
            },
        })
        .await?;
    let live_parts = wait_for_event_match(&test.codex, |event| match event {
        EventMsg::ItemCompleted(event) => match &event.item {
            TurnItem::DynamicToolCall(call) if call.tool == "recording" => {
                call.content_items.clone()
            }
            _ => None,
        },
        _ => None,
    })
    .await;
    assert_eq!(
        live_parts,
        vec![DynamicToolCallOutputContentItem::InputAudio {
            audio_url: wav.clone()
        }]
    );
    wait_for_event(&test.codex, |event| {
        matches!(event, EventMsg::TurnComplete(_))
    })
    .await;
    assert_eq!(
        store.tool_duration_reads.load(Ordering::SeqCst),
        1,
        "duration resolved during the original tool turn"
    );
    store.tool_file_expired.store(true, Ordering::SeqCst);
    test.submit_text_turn("Check the recording again.").await?;
    let rollout = test.codex.rollout_path().expect("durable thread rollout");
    test.codex.shutdown_and_wait().await?;
    // Reopen the durable store in a fresh manager, as a hosted resume would.
    let restarted = builder()
        .with_home(test.home.clone())
        .build_with_auto_env(&server)
        .await?;
    let stored = restarted
        .thread_store
        .load_latest_model_context(codex_thread_store::LoadThreadHistoryParams {
            thread_id: test.session_configured.thread_id,
            include_archived: true,
        })
        .await?;
    let mut resumed_config = restarted.config.clone();
    if mode == ToolMode::CodeMode {
        resumed_config.approvals_reviewer = ApprovalsReviewer::AutoReview;
        resumed_config.permissions.approval_policy =
            Constrained::allow_any(AskForApproval::OnRequest);
    }
    let resumed = restarted
        .thread_manager
        .resume_thread_with_history(
            resumed_config,
            codex_history::InitialHistory::Resumed(codex_history::ResumedHistory {
                history_revision: None,
                conversation_id: stored.thread_id,
                history: Arc::new(stored.items),
                rollout_path: Some(rollout.clone()),
            }),
            restarted.thread_manager.auth_manager(),
            /*parent_trace*/ None,
            Default::default(),
        )
        .await?;
    let lookups = Arc::new(AtomicUsize::new(0));
    let lookup_count = Arc::clone(&lookups);
    resumed
        .thread
        .thread_extension_data()
        .insert(AudioTranscriptProvider::new(move |_| {
            lookup_count.fetch_add(1, Ordering::SeqCst);
            None
        }));
    assert_eq!(
        resumed.thread.config_snapshot().await.history_mode,
        history_mode
    );
    for (expired, prompt) in [
        (true, "Listen after restart."),
        (false, "Listen after the file is restored."),
    ] {
        store.tool_file_expired.store(expired, Ordering::SeqCst);
        resumed
            .thread
            .start_or_steer_turn(TurnInputRequest::user_input(vec![text(prompt)]))
            .await?;
        wait_for_event(&resumed.thread, |event| {
            matches!(event, EventMsg::TurnComplete(_))
        })
        .await;
    }
    if mode == ToolMode::CodeMode {
        resumed
            .thread
            .start_or_steer_turn(
                TurnInputRequest::user_input(vec![text("Check the restored recording.")])
                    .with_thread_settings(ThreadSettingsOverrides {
                        environments: Some(TurnEnvironmentRequests::new(
                            restarted.config.cwd.clone(),
                            vec![restarted.executor_environment().request()],
                        )),
                        ..Default::default()
                    }),
            )
            .await?;
        wait_for_event(&resumed.thread, |event| {
            matches!(event, EventMsg::TurnComplete(_))
        })
        .await;
    }
    let requests = mock.requests();
    if mode == ToolMode::CodeMode {
        assert_eq!(requests.len(), 8);
        let guardian = &requests[6];
        assert_eq!(
            guardian.body_json()["client_metadata"]["x-openai-subagent"],
            "guardian"
        );
        assert!(guardian.body_contains_text(&format!("tool audio transcript (call {call_id:?})")));
        assert!(guardian.body_contains_text(transcript));
        assert!(!requests[5].body_contains_text(transcript));
        assert!(!requests[7].body_contains_text(transcript));
    } else {
        assert_eq!(requests.len(), 5);
    }
    assert_eq!(lookups.load(Ordering::SeqCst), 0);
    let requests = &requests[..5];
    let expected = json!({"type":"input_audio","file_id":"file_tool_audio"});
    let persisted = std::fs::read_to_string(rollout)?;
    let items = persisted
        .lines()
        .map(serde_json::from_str::<serde_json::Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let audio_output =
        |item: &serde_json::Value| item["type"] == output && item["call_id"] == call_id;
    let line = items
        .iter()
        .find(|line| audio_output(&line["payload"]))
        .expect("persisted tool output");
    assert_eq!(
        line["metadata"]["file_audio_transcripts"],
        json!({"file_tool_audio": transcript}),
    );
    let history = &line["payload"];
    let output_parts = history["output"]
        .as_array()
        .context("persisted tool content")?;
    let audio = output_parts
        .iter()
        .filter(|part| part["type"] == "input_audio")
        .collect::<Vec<_>>();
    assert_eq!(audio, vec![&expected]);
    if mode == ToolMode::CodeMode {
        let caption = output_parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .find(|text| text.contains("caption"))
            .expect("some caption remains after the clip");
        assert!(
            caption.len() < 400,
            "history must bound the 2,800-byte caption"
        );
    }
    let mut unavailable = history["output"].clone();
    for part in unavailable
        .as_array_mut()
        .context("tool content for the expired-file request")?
    {
        if *part == expected {
            *part = json!({"type":"input_text","text":"audio content omitted because its file is unavailable"});
        }
    }
    for (request, expected_output) in requests[1..].iter().zip([
        &history["output"],
        &unavailable,
        &unavailable,
        &history["output"],
    ]) {
        let item = request
            .input()
            .into_iter()
            .find(&audio_output)
            .expect("tool result after execution and resume");
        assert_eq!(&item["output"], expected_output);
        assert!(!request.body_contains_text(transcript));
    }
    {
        let uploads = store
            .tool_uploads
            .lock()
            .map_err(|_| anyhow::anyhow!("upload recorder poisoned"))?;
        assert_eq!(
            uploads.as_slice(),
            &[UploadRequest {
                thread_id: test.session_configured.thread_id.to_string(),
                ephemeral: false,
                content: UploadContent::ToolAudio {
                    declared_mime_type: "audio/wav".into(),
                    data: codex_utils_audio::decode_audio(&wav)?.1,
                },
            }],
            "expected one upload across execution and resume",
        );
    }
    insta::assert_snapshot!(
        format!("file_backed_{output}_trace"),
        context_snapshot::format_request_history_snapshot(
            "The tool returns file-backed audio. Follow-up and cold resume omit the expired clip, then use the original file again when it is available.",
            requests,
            &ContextSnapshotOptions::default()
                .rewrite_known_segments()
                .include_request_settings(),
        )
    );
    Ok(())
}
