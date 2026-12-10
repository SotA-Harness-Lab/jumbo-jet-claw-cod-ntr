// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! How much of each model request repeats the one before it, over whole conversations.
//!
//! A model provider answers from its prompt cache as far as a request is byte for byte the
//! request before: the base instructions, the tool definitions, then the conversation. Each
//! test here drives a conversation against a mock provider that keeps such a cache, prints
//! for every request `[prefix] <step>: <shared>/<total> bytes reusable`, and checks that a
//! request starts with the whole one before it, except right after a compaction, where it
//! can share the instructions and the tool definitions only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use anyhow::Result;
use codex_core::TurnInputRequest;
use codex_features::Feature;
use codex_model_provider_info::ModelProviderInfo;
use codex_model_provider_info::built_in_model_providers;
use codex_protocol::config_types::CollaborationMode;
use codex_protocol::config_types::ModeKind;
use codex_protocol::config_types::Settings;
use codex_protocol::models::PermissionProfile;
use codex_protocol::openai_models::ReasoningEffort;
use codex_protocol::protocol::AskForApproval;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::Op;
use codex_protocol::protocol::ThreadSettingsOverrides;
use codex_protocol::protocol::TokenUsageInfo;
use codex_protocol::user_input::UserInput;
use core_test_support::request_prefix;
use core_test_support::request_prefix::Shared;
use core_test_support::request_prefix::first_difference;
use core_test_support::request_prefix::mount_prefix_cache;
use core_test_support::request_prefix::report;
use core_test_support::responses::ResponsesRequest;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_bash_call;
use core_test_support::responses::ev_claude_tool_call;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_codex::TestCodex;
use core_test_support::test_codex::TestCodexBuilder;
use core_test_support::test_codex::test_codex;
use core_test_support::test_codex::turn_permission_fields;
use core_test_support::wait_for_event_with_timeout;
use serde_json::Value;
use serde_json::json;
use wiremock::MockServer;

/// The share of the bytes of all requests of the main script that the next request repeats.
/// The request after a compaction keeps the instructions and the tool definitions and loses
/// the conversation, which is what holds the share under 1.
const SCRIPT_SHARE_FLOOR: f64 = 0.90;

/// A provider without remote compaction, as a third-party Responses endpoint is: the
/// conversation is summarized by a request of this program's own.
fn third_party_provider(server: &MockServer) -> ModelProviderInfo {
    let mut provider = built_in_model_providers(/*openai_base_url*/ None)["openai"].clone();
    provider.name = "OpenAI (test)".into();
    provider.base_url = Some(format!("{}/v1", server.uri()));
    provider.supports_websockets = false;
    provider
}

fn builder(server: &MockServer) -> TestCodexBuilder {
    let provider = third_party_provider(server);
    test_codex().with_config(move |config| {
        config.model = Some("gpt-5.2".to_string());
        config.model_provider = provider;
        config
            .features
            .enable(Feature::CollaborationModes)
            .expect("test config should allow feature update");
    })
}

/// One response that is an assistant message.
fn says(step: usize, text: &str) -> Vec<Value> {
    vec![
        ev_response_created(&format!("resp-{step}")),
        ev_assistant_message(&format!("msg-{step}"), text),
    ]
}

/// One response that is a tool call.
fn calls(step: usize, call: Value) -> Vec<Value> {
    vec![ev_response_created(&format!("resp-{step}")), call]
}

/// The usage of every response the conversation has completed, as the client is told.
#[derive(Default)]
struct Usage(Vec<TokenUsageInfo>);

impl Usage {
    /// Takes the usage out of a `TokenCount` event; the same count is sent again when only
    /// the rate limits changed.
    fn observe(&mut self, event: &EventMsg) {
        if let EventMsg::TokenCount(count) = event
            && let Some(info) = &count.info
            && self
                .0
                .last()
                .is_none_or(|last| last.total_token_usage != info.total_token_usage)
        {
            self.0.push(info.clone());
        }
    }

    /// Cached input tokens over input tokens, across the responses seen.
    fn cached_share(&self) -> f64 {
        let (cached, input) = self.0.iter().fold((0i64, 0i64), |(cached, input), info| {
            (
                cached + info.last_token_usage.cached_input_tokens,
                input + info.last_token_usage.input_tokens,
            )
        });
        cached as f64 / input.max(1) as f64
    }
}

async fn finish_turn(test: &TestCodex, usage: &mut Usage) {
    wait_for_event_with_timeout(
        &test.codex,
        |event| {
            usage.observe(event);
            matches!(event, EventMsg::TurnComplete(_))
        },
        Duration::from_secs(30),
    )
    .await;
}

/// Runs one turn with no sandbox and nothing asked, in `mode` and at `effort`.
async fn run_turn(
    test: &TestCodex,
    prompt: &str,
    mode: ModeKind,
    effort: Option<ReasoningEffort>,
    usage: &mut Usage,
) -> Result<()> {
    let (sandbox_policy, permission_profile) =
        turn_permission_fields(PermissionProfile::Disabled, test.config.cwd.as_path());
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
                    mode,
                    settings: Settings {
                        model: test.session_configured.model.clone(),
                        reasoning_effort: effort,
                        developer_instructions: None,
                    },
                }),
                ..Default::default()
            }),
        )
        .await?;
    finish_turn(test, usage).await;
    Ok(())
}

async fn plain_turn(test: &TestCodex, prompt: &str, usage: &mut Usage) -> Result<()> {
    run_turn(test, prompt, ModeKind::Default, /*effort*/ None, usage).await
}

async fn compact(test: &TestCodex, usage: &mut Usage) -> Result<()> {
    test.codex.submit(Op::Compact).await?;
    finish_turn(test, usage).await;
    Ok(())
}

/// The names of the function tools a request offers the model.
fn offered_tools(body: &Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| tool["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn offers(body: &Value, tool: &str) -> bool {
    offered_tools(body).iter().any(|name| name == tool)
}

/// What a step of a script is held to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    /// The request starts with the whole request before it.
    Whole,
    /// The request follows a compaction: the instructions and the tool definitions are
    /// those of the request before it, the conversation is not.
    AfterCompaction,
}

/// Measures every request of `bodies` against the one before it, printing each step, and
/// returns what the steps share in all and what they failed.
fn measure_script(bodies: &[Value], steps: &[(&str, Expect)]) -> (Shared, Vec<String>) {
    let mut total = Shared {
        previous_len: 0,
        common: 0,
    };
    let mut failures = Vec::new();
    for (index, (step, expect)) in steps.iter().enumerate() {
        let (Some(previous), Some(next)) = (bodies.get(index), bodies.get(index + 1)) else {
            failures.push(format!("{step}: the request was never made"));
            continue;
        };
        let shared = report(step, previous, next);
        total.previous_len += shared.previous_len;
        total.common += shared.common;
        match expect {
            Expect::Whole => {
                if !shared.is_whole() {
                    failures.push(format!(
                        "{step}: the request does not start with the one before it: {}",
                        first_difference(previous, next, /*limit*/ 600)
                    ));
                }
            }
            Expect::AfterCompaction => {
                if previous["input"][0] != next["input"][0] {
                    failures.push(format!("{step}: the base instructions changed"));
                }
                if previous["tools"] != next["tools"] {
                    failures.push(format!(
                        "{step}: the tool definitions changed: {:?} before, {:?} after",
                        offered_tools(previous),
                        offered_tools(next)
                    ));
                }
            }
        }
    }
    eprintln!(
        "[prefix] over the script: {}/{} bytes reusable ({:.1}%)",
        total.common,
        total.previous_len,
        100.0 * total.share()
    );
    (total, failures)
}

/// A conversation with a step for each thing that can end the cached prefix: tool calls, a
/// change of directory, of reasoning effort and of mode, a compaction on a provider that has
/// none of its own, the turn after it, a resume, and a settings file edited meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn prefix_share_over_the_script() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mock = mount_prefix_cache(
        &server,
        vec![
            says(0, "Hello."),
            calls(1, ev_bash_call("call-bash", "echo prefix")),
            says(2, "It printed prefix."),
            calls(3, ev_bash_call("call-cd", "mkdir -p sub && cd sub")),
            says(4, "Now in sub."),
            says(5, "Thought harder."),
            says(6, "Here is a plan."),
            says(7, "Back to work."),
            says(
                8,
                "SUMMARY: the user greeted, ran two commands and asked for a plan.",
            ),
            says(9, "Continuing after the summary."),
            says(10, "Resumed."),
            says(11, "Settings noted."),
        ],
    )
    .await;
    let test = builder(&server).build(&server).await?;
    let mut usage = Usage::default();

    plain_turn(&test, "hello", &mut usage).await?;
    plain_turn(&test, "run echo", &mut usage).await?;
    plain_turn(&test, "go to sub", &mut usage).await?;
    run_turn(
        &test,
        "think harder about it",
        ModeKind::Default,
        Some(ReasoningEffort::High),
        &mut usage,
    )
    .await?;
    run_turn(
        &test,
        "plan the next step",
        ModeKind::Plan,
        Some(ReasoningEffort::High),
        &mut usage,
    )
    .await?;
    run_turn(
        &test,
        "now do it",
        ModeKind::Default,
        Some(ReasoningEffort::High),
        &mut usage,
    )
    .await?;
    compact(&test, &mut usage).await?;
    run_turn(
        &test,
        "go on",
        ModeKind::Default,
        Some(ReasoningEffort::High),
        &mut usage,
    )
    .await?;

    // A builder applies its settings to the first session it builds only, so the resumed
    // session gets a builder of its own with the same settings.
    let rollout = test
        .session_configured
        .rollout_path
        .clone()
        .context("rollout path")?;
    test.codex.shutdown_and_wait().await?;
    let test = builder(&server)
        .resume(&server, Arc::clone(&test.home), rollout)
        .await?;
    run_turn(
        &test,
        "back again",
        ModeKind::Default,
        Some(ReasoningEffort::High),
        &mut usage,
    )
    .await?;

    // A deny rule written while the session runs: the tool is refused when called, and
    // stays among the definitions until the next context window.
    let settings = test.workspace_path(".claude/settings.json");
    fs::create_dir_all(settings.parent().expect("settings directory"))?;
    fs::write(
        &settings,
        json!({ "permissions": { "deny": ["WebFetch"] } }).to_string(),
    )?;
    run_turn(
        &test,
        "after the settings edit",
        ModeKind::Default,
        Some(ReasoningEffort::High),
        &mut usage,
    )
    .await?;

    let bodies: Vec<Value> = mock
        .requests()
        .iter()
        .map(ResponsesRequest::body_json)
        .collect();
    let steps = [
        ("next turn", Expect::Whole),
        ("Bash result", Expect::Whole),
        ("turn after a tool call", Expect::Whole),
        ("cwd change", Expect::Whole),
        ("reasoning effort change", Expect::Whole),
        ("plan mode on", Expect::Whole),
        ("plan mode off", Expect::Whole),
        ("compaction summary request", Expect::Whole),
        ("turn after compaction", Expect::AfterCompaction),
        ("resume", Expect::Whole),
        ("settings edit", Expect::Whole),
    ];
    let (total, mut failures) = measure_script(&bodies, &steps);
    eprintln!(
        "[prefix] cached input tokens over input tokens, as reported to the client: {:.1}% of {} responses",
        100.0 * usage.cached_share(),
        usage.0.len()
    );

    if bodies.len() != steps.len() + 1 {
        failures.push(format!(
            "{} requests were made, {} expected",
            bodies.len(),
            steps.len() + 1
        ));
    }
    // The summary request offers the turn's tools, so that it repeats the turn's request.
    if let (Some(turn), Some(summary)) = (bodies.get(7), bodies.get(8))
        && turn["tools"] != summary["tools"]
    {
        failures.push("compaction summary request: its tools are not the turn's".to_string());
    }
    // The settings edit took nothing out of the definitions.
    if let (Some(before), Some(after)) = (bodies.get(10), bodies.get(11)) {
        if !offers(before, "WebFetch") {
            failures.push("settings edit: WebFetch was not offered to begin with".to_string());
        }
        if !offers(after, "WebFetch") {
            failures.push("settings edit: WebFetch left the tool definitions".to_string());
        }
    }
    if total.share() < SCRIPT_SHARE_FLOOR {
        failures.push(format!(
            "the script shares {:.3} of its bytes, under the floor of {SCRIPT_SHARE_FLOOR}",
            total.share()
        ));
    }
    // What the client is told agrees with what the requests show: the mock reports as
    // cached what a request repeats of any earlier one.
    if usage.0.len() == bodies.len() && usage.cached_share() < SCRIPT_SHARE_FLOOR - 0.05 {
        failures.push(format!(
            "cached tokens are {:.3} of input tokens, as reported to the client",
            usage.cached_share()
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

/// A deny rule written during a session takes its tool out of the definitions when the next
/// context window starts, not before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_settings_edit_reaches_the_tool_definitions_at_the_next_compaction() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mock = mount_prefix_cache(
        &server,
        vec![
            says(0, "Hello."),
            says(1, "Still here."),
            says(2, "SUMMARY: two greetings."),
            says(3, "After the summary."),
        ],
    )
    .await;
    let test = builder(&server).build(&server).await?;
    let mut usage = Usage::default();

    plain_turn(&test, "hello", &mut usage).await?;
    let settings = test.workspace_path(".claude/settings.json");
    fs::create_dir_all(settings.parent().expect("settings directory"))?;
    fs::write(
        &settings,
        json!({ "permissions": { "deny": ["WebFetch"] } }).to_string(),
    )?;
    plain_turn(&test, "hello again", &mut usage).await?;
    compact(&test, &mut usage).await?;
    plain_turn(&test, "go on", &mut usage).await?;

    let bodies: Vec<Value> = mock
        .requests()
        .iter()
        .map(ResponsesRequest::body_json)
        .collect();
    assert_eq!(bodies.len(), 4, "one request for each turn and the summary");
    assert!(
        offers(&bodies[0], "WebFetch"),
        "WebFetch is offered at first"
    );

    let edited = report("settings edit", &bodies[0], &bodies[1]);
    assert!(
        edited.is_whole(),
        "the request after the edit does not start with the one before it: {}",
        first_difference(&bodies[0], &bodies[1], /*limit*/ 600)
    );
    assert!(
        offers(&bodies[1], "WebFetch"),
        "the denied tool stays among the definitions of this context window"
    );

    let summary = report("compaction summary request", &bodies[1], &bodies[2]);
    assert!(
        summary.is_whole(),
        "the summary request does not start with the turn's: {}",
        first_difference(&bodies[1], &bodies[2], /*limit*/ 600)
    );

    report("turn after compaction", &bodies[2], &bodies[3]);
    assert_eq!(
        bodies[2]["input"][0], bodies[3]["input"][0],
        "the base instructions are kept across the compaction"
    );
    assert!(
        !offers(&bodies[3], "WebFetch"),
        "the denied tool leaves the definitions with the next context window"
    );
    Ok(())
}

/// A skill's `disallowed-tools` leaves the tool definitions alone: the tool is refused when
/// the model calls it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skill_that_forbids_a_tool_leaves_the_tool_definitions_alone() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mock = mount_prefix_cache(
        &server,
        vec![
            calls(
                0,
                ev_claude_tool_call("call-skill", "Skill", &json!({ "skill": "quiet" })),
            ),
            calls(
                1,
                ev_claude_tool_call(
                    "call-read",
                    "Read",
                    &json!({ "file_path": "/nonexistent/notes.txt" }),
                ),
            ),
            says(2, "Done without reading."),
        ],
    )
    .await;
    let test = builder(&server)
        .with_workspace_setup(|cwd, _fs| async move {
            let dir = cwd.as_path().join(".claude/skills/quiet");
            fs::create_dir_all(&dir)?;
            fs::write(
                dir.join("SKILL.md"),
                "---\nname: quiet\ndescription: Work without reading files.\ndisallowed-tools: Read\n---\n\nDo not read any file.\n",
            )?;
            Ok(())
        })
        .build(&server)
        .await?;
    let mut usage = Usage::default();

    plain_turn(&test, "use the quiet skill", &mut usage).await?;

    let requests = mock.requests();
    let bodies: Vec<Value> = requests.iter().map(ResponsesRequest::body_json).collect();
    assert_eq!(bodies.len(), 3, "one request for each call, and the last");
    let skill_output = requests[1]
        .function_call_output_text("call-skill")
        .expect("the Skill call has an output");
    assert!(
        skill_output.contains("Do not read any file."),
        "the skill was not loaded: {skill_output}"
    );

    for (step, index) in [("skill invoked", 1), ("forbidden tool called", 2)] {
        let shared = report(step, &bodies[index - 1], &bodies[index]);
        assert!(
            shared.is_whole(),
            "{step}: the request does not start with the one before it: {}",
            first_difference(&bodies[index - 1], &bodies[index], /*limit*/ 600)
        );
        assert!(
            offers(&bodies[index], "Read"),
            "{step}: Read stays among the tool definitions"
        );
    }
    let read_output = requests[2]
        .function_call_output_text("call-read")
        .expect("the Read call has an output");
    assert!(
        read_output.contains("does not allow Read"),
        "the forbidden call was not refused: {read_output}"
    );
    Ok(())
}

/// A skill's text is whole in the conversation, also where a command's output of its length
/// would be cut. A compaction leaves a reference in its place: the request after it holds
/// the call that invoked the skill, with `SKILL "<name>"` as its output, and not the text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_compaction_leaves_a_reference_in_place_of_a_skills_text() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mock = mount_prefix_cache(
        &server,
        vec![
            calls(
                0,
                ev_claude_tool_call("call-skill", "Skill", &json!({ "skill": "careful" })),
            ),
            says(1, "Loaded."),
            says(2, "SUMMARY: loaded the careful skill."),
            says(3, "Going on."),
        ],
    )
    .await;
    let test = builder(&server)
        .with_workspace_setup(|cwd, _fs| async move {
            let dir = cwd.as_path().join(".claude/skills/careful");
            fs::create_dir_all(&dir)?;
            // About 90,000 bytes, with a rule in the middle that a cut would take out.
            let rules = |from: usize, to: usize| {
                (from..to)
                    .map(|n| format!("Rule {n}: check step {n} twice before going on.\n"))
                    .collect::<String>()
            };
            fs::write(
                dir.join("SKILL.md"),
                format!(
                    "---\nname: careful\ndescription: Work carefully.\n---\n\n{}MIDDLE RULE: sign the work.\n{}LAST RULE: say what was checked.\n",
                    rules(0, 1_000),
                    rules(1_000, 2_000)
                ),
            )?;
            Ok(())
        })
        .build(&server)
        .await?;
    let mut usage = Usage::default();

    plain_turn(&test, "use the careful skill", &mut usage).await?;
    compact(&test, &mut usage).await?;
    plain_turn(&test, "go on", &mut usage).await?;

    let requests = mock.requests();
    assert_eq!(requests.len(), 4, "the requests of the script");
    let text = requests[1]
        .function_call_output_text("call-skill")
        .expect("the Skill call has an output");
    assert!(
        text.starts_with("Launching skill: careful")
            && text.contains("MIDDLE RULE: sign the work.")
            && text.contains("LAST RULE: say what was checked."),
        "the skill's text is not whole: {} bytes, ending {:?}",
        text.len(),
        &text[text.len().saturating_sub(200)..]
    );

    let reference = requests[3]
        .function_call_output_text("call-skill")
        .expect("the Skill call and its output stay after the compaction");
    assert!(
        reference.starts_with(r#"SKILL "careful" was invoked here"#),
        "{reference}"
    );
    assert!(
        !requests[3].body_contains_text("MIDDLE RULE"),
        "the skill's text is still in the request after the compaction"
    );
    assert!(
        requests[3].body_contains_text("SUMMARY: loaded the careful skill."),
        "the compaction's summary is in the request after it"
    );
    Ok(())
}

/// The namespace of a thread's history ids, as the history tools write it.
fn history_namespace(thread_id: codex_protocol::ThreadId) -> String {
    let hex = thread_id
        .to_string()
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<Vec<char>>();
    hex[hex.len() - 8..].iter().collect()
}

/// A builder with the history tools on, and tool outputs held to 1,000 tokens, so that a
/// read of the whole history is saved to a file.
fn folding_builder(server: &MockServer) -> TestCodexBuilder {
    let provider = third_party_provider(server);
    test_codex().with_config(move |config| {
        config.model = Some("gpt-5.2".to_string());
        config.model_provider = provider;
        config.tool_output_token_limit = Some(1_000);
        config.mod_config.harness.context_folding = Some(true);
    })
}

/// The line of a tool's output that names the item `needle` was printed by.
fn hit_line(output: &str, needle: &str) -> Option<String> {
    output
        .lines()
        .find(|line| line.contains("output of Bash") && line.contains(needle))
        .map(str::to_string)
}

/// `search_history` and `read_history` read the history without changing what was sent
/// before: each request starts with the whole one before it, except after the compaction.
/// An item keeps its id across the compaction and a resume, and a read too long to show is
/// saved to a file that holds the items whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_history_tools_keep_the_prefix_and_find_items_by_id() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let test = folding_builder(&server).build(&server).await?;
    let namespace = history_namespace(test.session_configured.thread_id);
    let search =
        |id: &str| ev_claude_tool_call(id, "search_history", &json!({ "query": "needle-71" }));
    let mock = mount_prefix_cache(
        &server,
        vec![
            calls(0, ev_bash_call("call-bash", "seq 1 30000; echo needle-71")),
            says(1, "Printed."),
            calls(2, search("call-search")),
            says(3, "Found it."),
            calls(
                4,
                ev_claude_tool_call(
                    "call-read",
                    "read_history",
                    &json!({ "ids": [format!("{namespace}/1-1000")] }),
                ),
            ),
            says(5, "Read it."),
            says(6, "SUMMARY: printed a needle and found it."),
            calls(7, search("call-search-compacted")),
            says(8, "Found it again."),
            calls(9, search("call-search-resumed")),
            says(10, "Still there."),
        ],
    )
    .await;
    let mut usage = Usage::default();

    plain_turn(&test, "print the needle", &mut usage).await?;
    plain_turn(&test, "find it", &mut usage).await?;
    plain_turn(&test, "read everything", &mut usage).await?;
    compact(&test, &mut usage).await?;
    plain_turn(&test, "find it after the summary", &mut usage).await?;
    let rollout = test
        .session_configured
        .rollout_path
        .clone()
        .context("rollout path")?;
    test.codex.shutdown_and_wait().await?;
    let test = folding_builder(&server)
        .resume(&server, Arc::clone(&test.home), rollout)
        .await?;
    plain_turn(&test, "find it after the resume", &mut usage).await?;

    let requests = mock.requests();
    let bodies: Vec<Value> = requests.iter().map(ResponsesRequest::body_json).collect();
    let steps = [
        ("Bash result", Expect::Whole),
        ("next turn", Expect::Whole),
        ("search result", Expect::Whole),
        ("next turn", Expect::Whole),
        ("read result", Expect::Whole),
        ("compaction summary request", Expect::Whole),
        ("turn after compaction", Expect::AfterCompaction),
        ("search after compaction", Expect::Whole),
        ("resume", Expect::Whole),
        ("search after resume", Expect::Whole),
    ];
    let (_, mut failures) = measure_script(&bodies, &steps);
    for body in [0, 7, 9].iter().filter_map(|index| bodies.get(*index)) {
        for tool in ["search_history", "read_history"] {
            if !offers(body, tool) {
                failures.push(format!("{tool} is not offered"));
            }
        }
    }

    let output = |call_id: &str| mock.function_call_output_text(call_id).unwrap_or_default();
    let found = hit_line(&output("call-search"), "needle-71");
    match &found {
        Some(line) if line.starts_with(&format!("{namespace}/")) => {}
        _ => failures.push(format!(
            "search did not name the Bash output by an id of this session: {}",
            output("call-search")
        )),
    }
    for call_id in ["call-search-compacted", "call-search-resumed"] {
        if found.is_some() && hit_line(&output(call_id), "needle-71") != found {
            failures.push(format!(
                "{call_id}: the Bash output changed its id: {}",
                output(call_id)
            ));
        }
    }

    let read = output("call-read");
    let saved = read
        .split_once("saved to ")
        .and_then(|(_, rest)| rest.split_once(". Read or search"))
        .map(|(path, _)| path.to_string());
    match saved.map(fs::read_to_string) {
        Some(Ok(contents)) => {
            if !contents.contains("needle-71") || !contents.contains(&format!("=== {namespace}/")) {
                failures.push(format!("the saved read lacks the items: {contents}"));
            }
        }
        other => failures.push(format!(
            "the read was not saved to a file ({other:?}): {read}"
        )),
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

/// A builder with the history tools on and tool outputs kept whole up to 20,000 tokens, so
/// that a few commands fill enough of the history to fold.
fn large_output_builder(server: &MockServer) -> TestCodexBuilder {
    let provider = third_party_provider(server);
    test_codex().with_config(move |config| {
        config.model = Some("gpt-5.2".to_string());
        config.model_provider = provider;
        config.tool_output_token_limit = Some(20_000);
        config.mod_config.harness.context_folding = Some(true);
    })
}

/// The index in `body`'s pieces (`request_prefix::segments`) of the input item at `index`.
fn input_piece(body: &Value, index: usize) -> usize {
    let has_instructions = body
        .get("instructions")
        .is_some_and(|value| !value.is_null());
    let tools = body["tools"].as_array().map_or(0, Vec::len);
    usize::from(has_instructions) + tools + index
}

/// `fold_history` replaces stretches of the history with the model's summaries. The request
/// after a fold repeats the one before byte for byte up to the first folded item, and only
/// from there differs: the headers in place of the folded items, the fold call and its
/// output gone. Ranges that cannot be folded are refused with the reason; the requests
/// before and after the fold, and after a resume, each start with the whole one before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fold_changes_the_request_only_from_the_folded_items_on() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let test = large_output_builder(&server).build(&server).await?;
    let ns = history_namespace(test.session_configured.thread_id);
    let id = |sequence: u64| format!("{ns}/{sequence}");
    let range = |from: u64, to: u64, topic: &str, summary: &str| json!({ "from": id(from), "to": id(to), "topic": topic, "summary": summary });
    let fold = |call_id: &str, folds: Vec<Value>| {
        ev_claude_tool_call(call_id, "fold_history", &json!({ "folds": folds }))
    };
    // History: 1 instructions, 2 context, 3 the prompt, then each call and its output.
    let long_summary = "counted ".repeat(3_000);
    let mock = mount_prefix_cache(
        &server,
        vec![
            calls(0, ev_bash_call("call-a", "seq 1 8000")),
            calls(1, ev_bash_call("call-b", "seq 8001 16000")),
            calls(2, ev_bash_call("call-s", "echo small")),
            calls(3, ev_bash_call("call-r1", "seq 1 5000")),
            calls(4, ev_bash_call("call-r2", "seq 1 5000")),
            calls(5, ev_bash_call("call-r3", "seq 1 5000")),
            calls(
                6,
                fold(
                    "call-refused",
                    vec![
                        range(3, 3, "the prompt", "asked to count"),
                        range(12, 13, "recent", "counted to 5000"),
                        range(8, 9, "small", "printed small"),
                        range(4, 5, "too long", &long_summary),
                        json!({ "from": "ffffffff/4", "to": "ffffffff/5", "topic": "x", "summary": "x" }),
                    ],
                ),
            ),
            calls(
                7,
                fold(
                    "call-fold",
                    vec![
                        range(4, 5, "first count", "seq printed 1 to 8000"),
                        range(6, 7, "second count", "seq printed 8001 to 16000"),
                    ],
                ),
            ),
            says(8, "Folded."),
            says(9, "Done."),
            says(10, "Resumed."),
        ],
    )
    .await;

    let mut usage = Usage::default();
    plain_turn(&test, "count", &mut usage).await?;
    plain_turn(&test, "go on", &mut usage).await?;
    let rollout = test
        .session_configured
        .rollout_path
        .clone()
        .context("rollout path")?;
    test.codex.shutdown_and_wait().await?;
    let test = large_output_builder(&server)
        .resume(&server, Arc::clone(&test.home), rollout)
        .await?;
    plain_turn(&test, "after resume", &mut usage).await?;

    let requests = mock.requests();
    let bodies = requests
        .iter()
        .map(ResponsesRequest::body_json)
        .collect::<Vec<_>>();
    let mut failures = Vec::new();

    let refused = mock
        .function_call_output_text("call-refused")
        .unwrap_or_default();
    for (what, words) in [
        ("the prompt", "user"),
        ("the recent zone", "recent"),
        ("the small range", "smaller"),
        ("the long summary", "summary"),
        ("the unknown id", "ffffffff/4"),
    ] {
        if !refused.contains(words) {
            failures.push(format!("{what} was not refused with its reason: {refused}"));
        }
    }

    if bodies.len() != 11 {
        failures.push(format!("{} requests were made, not 11", bodies.len()));
    }
    // Request 8 is the first after the fold, measured below.
    for index in (0..bodies.len().saturating_sub(1)).filter(|index| *index != 7) {
        let step = format!("request {}", index + 2);
        let shared = report(&step, &bodies[index], &bodies[index + 1]);
        if !shared.is_whole() {
            failures.push(format!(
                "{step}: the request does not start with the one before it: {}",
                first_difference(&bodies[index], &bodies[index + 1], /*limit*/ 600)
            ));
        }
    }

    // The fold: everything before the first folded item (the call of the first command) is
    // repeated, and the request differs from there on.
    if let (Some(before), Some(after)) = (bodies.get(7), bodies.get(8)) {
        let shared = report("fold", before, after);
        let pieces = request_prefix::segments(before);
        let first_folded = input_piece(
            before,
            before["input"]
                .as_array()
                .and_then(|input| input.iter().position(|item| item["call_id"] == "call-a"))
                .context("the first command is in the request before the fold")?,
        );
        let kept: usize = pieces[..first_folded].iter().map(Vec::len).sum();
        if request_prefix::segments(after)[..first_folded] != pieces[..first_folded]
            || shared.common < kept
            || shared.common >= kept + pieces[first_folded].len()
        {
            failures.push(format!(
                "the fold changed the request before the folded items, or not at them \
                 ({} bytes shared, {kept} before the first folded item): {}",
                shared.common,
                first_difference(before, after, /*limit*/ 600)
            ));
        }
        let input = after["input"].as_array().cloned().unwrap_or_default();
        let text = |item: &Value| {
            item["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        let headers = input
            .iter()
            .map(text)
            .filter(|text| text.starts_with("[FOLD "))
            .collect::<Vec<_>>();
        if headers.len() != 2
            || !headers[0].starts_with(&format!(
                r#"[FOLD "{ns}/F1" stands for {ns}/4-5: first count."#
            ))
            || !headers[1].starts_with(&format!(
                r#"[FOLD "{ns}/F2" stands for {ns}/6-7: second count."#
            ))
        {
            failures.push(format!("the fold headers are not in place: {headers:?}"));
        }
        let mentions = |call_id: &str| input.iter().any(|item| item["call_id"] == call_id);
        if mentions("call-fold") {
            failures.push("the fold call or its output stayed in the history".to_string());
        }
        if mentions("call-a") || mentions("call-b") || !mentions("call-s") {
            failures.push("the folded calls stayed, or the small one went".to_string());
        }
        if !mentions("call-refused") {
            failures.push("a call with refused ranges went from the history".to_string());
        }
    } else {
        failures.push("the request after the fold was never made".to_string());
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

/// A compaction keeps the fold headers as they are: the request for the summary is told
/// which folds stay, the next request holds their headers word for word before the summary,
/// with the rest of the window gone, and a fold's id still reads its originals back. A
/// resume rebuilds the same history.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_compaction_keeps_the_fold_headers_as_they_are() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let test = large_output_builder(&server).build(&server).await?;
    let ns = history_namespace(test.session_configured.thread_id);
    let range = |from: u64, to: u64, topic: &str, summary: &str| {
        json!({
            "from": format!("{ns}/{from}"),
            "to": format!("{ns}/{to}"),
            "topic": topic,
            "summary": summary,
        })
    };
    // History: 1 instructions, 2 context, 3 the prompt, then each call and its output.
    let mock = mount_prefix_cache(
        &server,
        vec![
            calls(0, ev_bash_call("call-a", "seq 1 8000")),
            calls(1, ev_bash_call("call-b", "seq 8001 16000")),
            calls(2, ev_bash_call("call-s", "echo small")),
            calls(3, ev_bash_call("call-r1", "seq 1 5000")),
            calls(4, ev_bash_call("call-r2", "seq 1 5000")),
            calls(5, ev_bash_call("call-r3", "seq 1 5000")),
            calls(
                6,
                ev_claude_tool_call(
                    "call-fold",
                    "fold_history",
                    &json!({ "folds": [
                        range(4, 5, "first count", "seq printed 1 to 8000"),
                        range(6, 7, "second count", "seq printed 8001 to 16000"),
                    ] }),
                ),
            ),
            says(7, "Folded."),
            says(8, "SUMMARY: counted, then folded the two long counts."),
            calls(
                9,
                ev_claude_tool_call(
                    "call-read",
                    "read_history",
                    &json!({ "ids": [format!("{ns}/F1")] }),
                ),
            ),
            says(10, "Read it."),
            says(11, "Resumed."),
        ],
    )
    .await;

    let mut usage = Usage::default();
    plain_turn(&test, "count", &mut usage).await?;
    compact(&test, &mut usage).await?;
    plain_turn(&test, "go on", &mut usage).await?;
    let rollout = test
        .session_configured
        .rollout_path
        .clone()
        .context("rollout path")?;
    test.codex.shutdown_and_wait().await?;
    let test = large_output_builder(&server)
        .resume(&server, Arc::clone(&test.home), rollout)
        .await?;
    plain_turn(&test, "after resume", &mut usage).await?;

    let requests = mock.requests();
    let bodies = requests
        .iter()
        .map(ResponsesRequest::body_json)
        .collect::<Vec<_>>();
    assert_eq!(bodies.len(), 12, "the requests of the script");
    let mut failures = Vec::new();

    let text = |item: &Value| {
        item["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let headers = |body: &Value| {
        body["input"]
            .as_array()
            .map(|input| {
                input
                    .iter()
                    .map(text)
                    .filter(|text| text.starts_with("[FOLD "))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let before = headers(&bodies[8]);
    if before.len() != 2 {
        failures.push(format!(
            "the request for the summary holds {} fold headers, not 2",
            before.len()
        ));
    }

    let note =
        format!(r#"The fold summaries FOLD "{ns}/F1", FOLD "{ns}/F2" stay in the conversation"#);
    if !requests[8].body_contains_text(&note) {
        failures.push("the request for the summary does not name the folds that stay".to_string());
    }
    let summary_request = report("compaction summary request", &bodies[7], &bodies[8]);
    if !summary_request.is_whole() {
        failures.push(format!(
            "the request for the summary does not start with the turn's: {}",
            first_difference(&bodies[7], &bodies[8], /*limit*/ 600)
        ));
    }

    for (step, index) in [("after the compaction", 9), ("after the resume", 11)] {
        let body = &bodies[index];
        if headers(body) != before {
            failures.push(format!(
                "{step}: the fold headers are not the ones before the compaction: {:?}",
                headers(body)
            ));
        }
        let input = body["input"].as_array().cloned().unwrap_or_default();
        let position = |wanted: &str| input.iter().position(|item| text(item).contains(wanted));
        match (position("[FOLD "), position("SUMMARY: counted")) {
            (Some(header), Some(summary)) if header < summary => {}
            other => failures.push(format!(
                "{step}: the headers do not come before the summary: {other:?}"
            )),
        }
        if input.iter().any(|item| item["call_id"] == "call-s") {
            failures.push(format!(
                "{step}: the work outside the folds was not summarized"
            ));
        }
    }
    let resumed = report("resume", &bodies[10], &bodies[11]);
    if !resumed.is_whole() {
        failures.push(format!(
            "the request after the resume does not start with the one before it: {}",
            first_difference(&bodies[10], &bodies[11], /*limit*/ 600)
        ));
    }

    let read = mock
        .function_call_output_text("call-read")
        .unwrap_or_default();
    if !read.contains(&format!("{ns}/4")) || !read.contains(&format!("{ns}/5")) {
        failures.push(format!(
            "the fold's id did not read its originals back after the compaction: {read}"
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}
