// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use codex_claude_compat::tools::AGENT;
use codex_claude_compat::tools::SEND_MESSAGE;
use codex_claude_compat::tools::send_message::StoppedStatus;
use codex_protocol::protocol::AgentStatus;
use codex_protocol::protocol::MultiAgentVersion;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use pretty_assertions::assert_eq;

use super::super::ToolSwap;
use super::install;
use super::is_running;
use super::stopped_status;
use crate::session::tests::make_session_and_context;
use crate::tools::handlers::multi_agents::ResumeAgentHandler;
use crate::tools::handlers::multi_agents::SendInputHandler;
use crate::tools::handlers::multi_agents::SpawnAgentHandler;
use crate::tools::registry::NativeReview;
use crate::tools::registry::ToolExposure;
use crate::tools::registry::ToolRegistry;

fn v1_tool(name: &str) -> ToolName {
    ToolName::namespaced(
        crate::tools::handlers::multi_agents_spec::MULTI_AGENT_V1_NAMESPACE,
        name,
    )
}

/// A registry with multi-agent v1's tools, `resume_agent` included or not.
fn v1_registry(with_resume: bool) -> ToolRegistry {
    let mut registry = ToolRegistry::default();
    registry.register_trusted_with_native_review(
        Arc::new(SpawnAgentHandler::default()),
        ToolExposure::Direct,
        NativeReview::Required,
    );
    registry.register_trusted_with_native_review(
        Arc::new(SendInputHandler),
        ToolExposure::Direct,
        NativeReview::Required,
    );
    if with_resume {
        registry.register_trusted_with_native_review(
            Arc::new(ResumeAgentHandler),
            ToolExposure::Direct,
            NativeReview::Disabled,
        );
    }
    registry
}

#[tokio::test]
async fn send_message_is_offered_beside_agent() {
    let (_session, mut turn) = make_session_and_context().await;
    turn.multi_agent_version = MultiAgentVersion::V1;
    let mut registry = v1_registry(/*with_resume*/ true);
    let mut swap = ToolSwap::new(&mut registry);
    super::super::agent::install(&mut swap, &turn);
    install(&mut swap, &turn);

    let tool = registry
        .registered_tool(&ToolName::plain(SEND_MESSAGE))
        .expect("SendMessage is offered");
    // Reviewed as `send_input`, the tool a message goes through.
    assert_eq!(tool.native_review, NativeReview::Required);
    assert_eq!(tool.exposure, ToolExposure::Direct);
    let ToolSpec::Function(spec) = tool.runtime.spec() else {
        panic!("SendMessage is a function tool");
    };
    let parameters = serde_json::to_value(&spec.parameters).expect("parameters");
    assert_eq!(parameters["required"], serde_json::json!(["to", "message"]));
    let mut names = parameters["properties"]
        .as_object()
        .expect("properties")
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, vec!["message", "summary", "to"]);
    // The tools it delivers through are no longer offered; it keeps their runtimes.
    for name in ["send_input", "resume_agent"] {
        assert!(registry.registered_tool(&v1_tool(name)).is_none(), "{name}");
    }
}

#[tokio::test]
async fn send_message_needs_agent_and_the_tools_it_delegates_to() {
    let (_session, mut turn) = make_session_and_context().await;
    turn.multi_agent_version = MultiAgentVersion::V1;
    // Without `Agent` there is no agent to message.
    let mut registry = v1_registry(/*with_resume*/ true);
    let mut swap = ToolSwap::new(&mut registry);
    install(&mut swap, &turn);
    assert!(
        registry
            .registered_tool(&ToolName::plain(SEND_MESSAGE))
            .is_none()
    );
    // Then the Codex tools stay offered.
    assert!(registry.registered_tool(&v1_tool("send_input")).is_some());
    assert!(registry.registered_tool(&v1_tool("resume_agent")).is_some());

    // Without `resume_agent` a finished agent cannot be continued.
    let mut registry = v1_registry(/*with_resume*/ false);
    let mut swap = ToolSwap::new(&mut registry);
    super::super::agent::install(&mut swap, &turn);
    install(&mut swap, &turn);
    assert!(registry.registered_tool(&ToolName::plain(AGENT)).is_some());
    assert!(
        registry
            .registered_tool(&ToolName::plain(SEND_MESSAGE))
            .is_none()
    );
    assert!(registry.registered_tool(&v1_tool("send_input")).is_some());
}

#[test]
fn a_stopped_agent_is_described_in_claude_codes_words() {
    assert_eq!(
        stopped_status(&AgentStatus::Completed(None)),
        StoppedStatus::Completed
    );
    assert_eq!(
        stopped_status(&AgentStatus::Errored("boom".to_string())),
        StoppedStatus::Failed
    );
    assert_eq!(
        stopped_status(&AgentStatus::Interrupted),
        StoppedStatus::Killed
    );
    // A closed agent whose result was not kept had answered in the foreground.
    assert_eq!(
        stopped_status(&AgentStatus::Shutdown),
        StoppedStatus::Completed
    );
    assert!(is_running(&AgentStatus::Running));
    assert!(is_running(&AgentStatus::PendingInit));
    assert!(!is_running(&AgentStatus::Interrupted));
    assert!(!is_running(&AgentStatus::Completed(None)));
}
