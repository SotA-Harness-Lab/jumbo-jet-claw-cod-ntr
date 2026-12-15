// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;
use std::time::Duration;

use codex_claude_compat::HooksModConfig;
use codex_claude_compat::tools::AGENT;
use codex_login::CodexAuth;
use codex_model_provider_info::built_in_model_providers;
use codex_protocol::protocol::AgentStatus;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::MultiAgentVersion;
use codex_protocol::protocol::Op;
use codex_protocol::protocol::TurnCompleteEvent;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use pretty_assertions::assert_eq;

use super::super::ToolSwap;
use super::AgentHandler;
use super::agent_exposure;
use super::close_when_finished;
use super::fork_turns;
use super::install;
use super::models_listing;
use super::spawn_model;
use crate::StartThreadOptions;
use crate::ThreadManager;
use crate::session::tests::make_session_and_context;
use crate::tools::handlers::multi_agents::SpawnAgentHandler;
use crate::tools::handlers::multi_agents_spec::MULTI_AGENT_V1_NAMESPACE;
use crate::tools::registry::NativeReview;
use crate::tools::registry::ToolExecutor;
use crate::tools::registry::ToolExposure;
use crate::tools::registry::ToolRegistry;

fn handler(version: MultiAgentVersion, roles: &[&str], model_overrides: bool) -> AgentHandler {
    AgentHandler {
        spawn_agent: Arc::new(SpawnAgentHandler::default()),
        version,
        agent_types: Vec::new(),
        roles: roles.iter().map(ToString::to_string).collect(),
        model_overrides,
        service_tier: false,
        models: None,
        usage_hint: None,
        fork_mode: true,
    }
}

/// The tool's description and the names of its parameters, as the model is given them.
fn offered(handler: &AgentHandler) -> (String, Vec<String>) {
    let ToolSpec::Function(tool) = handler.spec() else {
        panic!("Agent is a function tool");
    };
    let parameters = serde_json::to_value(&tool.parameters).expect("parameters");
    let names = parameters["properties"]
        .as_object()
        .expect("properties")
        .keys()
        .cloned()
        .collect();
    (tool.description, names)
}

#[test]
fn the_schema_holds_only_what_the_turn_can_use() {
    let (description, names) = offered(&handler(
        MultiAgentVersion::V1,
        &[],
        /*model_overrides*/ true,
    ));
    assert_eq!(
        names,
        vec![
            "description",
            "effort",
            "model",
            "prompt",
            "run_in_background",
            "subagent_type"
        ]
    );
    assert!(description.contains("`\"fork\"` forks yourself"));

    // Agents have names the model may choose under multi-agent v2 only.
    let (_, names) = offered(&handler(
        MultiAgentVersion::V2,
        &[],
        /*model_overrides*/ true,
    ));
    assert_eq!(
        names,
        vec![
            "description",
            "effort",
            "model",
            "name",
            "prompt",
            "run_in_background",
            "subagent_type"
        ]
    );

    // `multi_agent_v2.expose_spawn_agent_model_overrides = false` takes the overrides away.
    let (_, names) = offered(&handler(
        MultiAgentVersion::V2,
        &[],
        /*model_overrides*/ false,
    ));
    assert_eq!(
        names,
        vec![
            "description",
            "name",
            "prompt",
            "run_in_background",
            "subagent_type"
        ]
    );

    // `multi_agent_v2.expose_spawn_agent_service_tier` offers `service_tier`, as on
    // `spawn_agent`.
    let mut tiered = handler(MultiAgentVersion::V2, &[], /*model_overrides*/ true);
    tiered.service_tier = true;
    let (_, names) = offered(&tiered);
    assert!(names.contains(&"service_tier".to_string()));
}

#[test]
fn a_role_named_fork_takes_the_name() {
    let plain = handler(
        MultiAgentVersion::V2,
        &["worker"],
        /*model_overrides*/ true,
    );
    assert!(plain.is_fork(Some("fork")));
    assert!(!plain.is_fork(Some("worker")));
    assert!(!plain.is_fork(None));

    let with_role = handler(
        MultiAgentVersion::V2,
        &["fork"],
        /*model_overrides*/ true,
    );
    assert!(!with_role.is_fork(Some("fork")));
    let (description, _) = offered(&with_role);
    assert!(!description.contains("forks yourself"));
    assert!(!description.contains("## When to fork"));
}

#[test]
fn fork_mode_turned_off_takes_the_fork_away() {
    let mut no_fork = handler(MultiAgentVersion::V1, &[], /*model_overrides*/ true);
    no_fork.fork_mode = false;
    // `fork` is then an agent type like any other, which no role has here.
    assert!(!no_fork.is_fork(Some("fork")));
    let (description, _) = offered(&no_fork);
    assert!(!description.contains("forks yourself"));
    assert!(!description.contains("## When to fork"));
    assert!(description.contains("preserved. Each Agent invocation starts fresh"));
}

#[test]
fn the_usage_hint_of_the_configuration_ends_the_description() {
    let mut hinted = handler(MultiAgentVersion::V2, &[], /*model_overrides*/ true);
    hinted.usage_hint = Some("Delegate reviews only.".to_string());
    let (description, _) = offered(&hinted);
    assert!(description.ends_with("\nDelegate reviews only."));
}

#[test]
fn the_models_are_listed_where_spawn_agent_listed_them() {
    // `spawn_agent`'s own text, here for a turn with no model loaded.
    let listing = models_listing(
        /*model_overrides*/ true,
        /*catalog_in_context*/ false,
        &[],
        MultiAgentVersion::V2,
    )
    .expect("the turn lists its models");
    assert_eq!(
        listing,
        "No picker-visible model overrides are currently loaded."
    );
    let mut listed = handler(MultiAgentVersion::V2, &[], /*model_overrides*/ true);
    listed.models = Some(listing.clone());
    let (description, _) = offered(&listed);
    assert!(description.contains(&format!("\n\n{listing}\n\nWhen NOT to use the Agent tool:")));

    // Not where the catalog goes into the conversation, nor where `model` is not offered.
    assert_eq!(
        models_listing(
            /*model_overrides*/ true,
            /*catalog_in_context*/ true,
            &[],
            MultiAgentVersion::V2,
        ),
        None
    );
    assert_eq!(
        models_listing(
            /*model_overrides*/ false,
            /*catalog_in_context*/ false,
            &[],
            MultiAgentVersion::V2,
        ),
        None
    );
}

#[test]
fn a_fork_inherits_the_whole_history() {
    assert_eq!(fork_turns(/*fork*/ true), "all");
    assert_eq!(fork_turns(/*fork*/ false), "none");
}

#[test]
fn agent_is_shown_where_spawn_agent_is() {
    // Multi-agent v2: `multi_agent_v2.non_code_mode_only` keeps the tool out of code mode.
    assert_eq!(
        agent_exposure(MultiAgentVersion::V2, ToolExposure::DirectModelOnly),
        ToolExposure::DirectModelOnly
    );
    assert_eq!(
        agent_exposure(MultiAgentVersion::V2, ToolExposure::Direct),
        ToolExposure::Direct
    );
    // Multi-agent v1 may leave `spawn_agent` to tool search; `Agent` stays in the list.
    assert_eq!(
        agent_exposure(MultiAgentVersion::V1, ToolExposure::Deferred),
        ToolExposure::Direct
    );
    assert_eq!(
        agent_exposure(MultiAgentVersion::V1, ToolExposure::Direct),
        ToolExposure::Direct
    );
}

#[tokio::test]
async fn agent_is_reviewed_where_spawn_agent_is() {
    let (_session, mut turn) = make_session_and_context().await;
    turn.multi_agent_version = MultiAgentVersion::V1;
    let spawn_agent = ToolName::namespaced(MULTI_AGENT_V1_NAMESPACE, "spawn_agent");
    for native_review in [NativeReview::Required, NativeReview::Disabled] {
        let mut registry = ToolRegistry::default();
        registry.register_trusted_with_native_review(
            Arc::new(SpawnAgentHandler::default()),
            ToolExposure::Deferred,
            native_review,
        );
        let mut swap = ToolSwap::new(&mut registry);
        install(&mut swap, &turn);

        let agent = registry
            .registered_tool(&ToolName::plain(AGENT))
            .expect("Agent is offered");
        assert_eq!(agent.native_review, native_review);
        assert_eq!(agent.exposure, ToolExposure::Direct);
        assert!(registry.registered_tool(&spawn_agent).is_none());
    }
}

#[tokio::test]
async fn agent_is_not_offered_without_spawn_agent() {
    let (_session, mut turn) = make_session_and_context().await;
    turn.multi_agent_version = MultiAgentVersion::V1;
    let mut registry = ToolRegistry::default();
    let mut swap = ToolSwap::new(&mut registry);
    install(&mut swap, &turn);
    assert!(registry.registered_tool(&ToolName::plain(AGENT)).is_none());
}

#[tokio::test]
async fn a_finished_background_agent_gives_back_its_thread() {
    let (_session, turn) = make_session_and_context().await;
    let manager = ThreadManager::with_models_provider_for_tests(
        CodexAuth::from_api_key("dummy"),
        built_in_model_providers(/*openai_base_url*/ None)["openai"].clone(),
    );
    let agent = manager
        .start_thread(StartThreadOptions::new(turn.config.as_ref().clone()))
        .await
        .expect("start thread");
    let thread_id = agent.thread_id;
    // One control for the whole test: each `agent_control()` is an agent tree of its own, with
    // its own record of completion notices. It acts for the agent's session, which alone may
    // close it.
    let control = manager
        .agent_control()
        .runtime
        .control(agent.thread.session.session_id());
    close_when_finished(control.clone(), thread_id);
    assert_ne!(control.get_status(thread_id).await, AgentStatus::NotFound);

    let agent_turn = agent.thread.session.new_default_turn().await;
    agent
        .thread
        .session
        .send_event(
            agent_turn.as_ref(),
            EventMsg::TurnComplete(TurnCompleteEvent {
                root_turn_id: None,
                client_turn_id: None,
                turn_id: agent_turn.sub_id.clone(),
                started_at: None,
                last_agent_message: Some("done".to_string()),
                error: None,
                completed_at: None,
                duration_ms: None,
                time_to_first_token_ms: None,
            }),
        )
        .await;

    // Finished, but not closed before its completion notice is in.
    let done = AgentStatus::Completed(Some("done".to_string()));
    tokio::time::timeout(Duration::from_secs(5), async {
        while control.get_status(thread_id).await != done {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the agent should finish");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(control.get_status(thread_id).await, done);

    control.completion_watcher_finished(thread_id);
    tokio::time::timeout(Duration::from_secs(5), async {
        while control.get_status(thread_id).await != AgentStatus::NotFound {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the finished agent should be closed");
    assert!(
        manager
            .captured_ops()
            .iter()
            .any(|(id, op)| *id == thread_id && matches!(op, Op::Shutdown))
    );
    // `wait_agent` still finds the result.
    assert_eq!(control.closed_result(thread_id), Some(done));
}

#[test]
fn the_model_comes_from_the_call_then_the_subagent_mapped_by_hooks_models() {
    let hooks = HooksModConfig {
        models: [
            ("haiku".to_string(), "gpt-5.5-mini".to_string()),
            ("claude-opus".to_string(), "gpt-5.5".to_string()),
            ("default".to_string(), "gpt-5.5-nano".to_string()),
        ]
        .into(),
    };
    // The call's model first, mapped when the table knows it, else as given.
    assert_eq!(
        spawn_model(&hooks, Some("haiku"), Some("claude-opus-5-5")),
        Some("gpt-5.5-mini".to_string())
    );
    assert_eq!(
        spawn_model(&hooks, Some("gpt-5.5"), Some("haiku")),
        Some("gpt-5.5".to_string())
    );
    // Then the subagent's, by the longest entry it contains.
    assert_eq!(
        spawn_model(&hooks, None, Some("claude-opus-5-5")),
        Some("gpt-5.5".to_string())
    );
    assert_eq!(
        spawn_model(&hooks, Some(" "), Some("haiku")),
        Some("gpt-5.5-mini".to_string())
    );
    // A subagent's model the table does not map, `inherit`, or none: the parent's model;
    // `default` is for hooks, not for subagents that name no model.
    assert_eq!(spawn_model(&hooks, None, Some("sonnet")), None);
    assert_eq!(spawn_model(&hooks, None, Some("inherit")), None);
    assert_eq!(spawn_model(&hooks, None, None), None);
}
