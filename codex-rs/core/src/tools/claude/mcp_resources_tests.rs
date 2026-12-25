// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use codex_tools::ToolName;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::ListHandler;
use super::ReadHandler;
use super::ServerEnvironment;
use super::fit_to_budget;
use super::install;
use crate::function_tool::FunctionCallError;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context;
use crate::tools::claude::ToolSwap;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::handlers::ListMcpResourcesHandler;
use crate::tools::handlers::ReadMcpResourceHandler;
use crate::tools::handlers::mcp_resource_spec::McpResourceToolNamespace;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolRegistry;

const LIST: &str = "ListMcpResourcesTool";
const READ: &str = "ReadMcpResourceTool";

/// Codex's two resource tools, which take `environment_id` when `environment_qualified`.
fn codex_resource_tools(
    environment_qualified: bool,
) -> (Arc<dyn CoreToolRuntime>, Arc<dyn CoreToolRuntime>) {
    (
        Arc::new(ListMcpResourcesHandler::new(
            McpResourceToolNamespace::Functions,
            /*messages*/ None,
            environment_qualified,
        )),
        Arc::new(ReadMcpResourceHandler::new(
            McpResourceToolNamespace::Functions,
            /*messages*/ None,
            environment_qualified,
            /*include_origin_call_id*/ false,
        )),
    )
}

/// A registry in which the Claude tools stand for Codex's.
fn registry(environment_qualified: bool) -> ToolRegistry {
    let (list, read) = codex_resource_tools(environment_qualified);
    let mut registry = ToolRegistry::from_tools([list, read]);
    let mut swap = ToolSwap::new(&mut registry);
    install(&mut swap);
    registry
}

fn list_handler(environment_qualified: bool) -> ListHandler {
    let (codex, _read) = codex_resource_tools(environment_qualified);
    ListHandler {
        environment: ServerEnvironment::of(codex.as_ref()),
        codex,
    }
}

fn read_handler(environment_qualified: bool) -> ReadHandler {
    let (_list, codex) = codex_resource_tools(environment_qualified);
    ReadHandler {
        environment: ServerEnvironment::of(codex.as_ref()),
        codex,
    }
}

/// The parameters of a tool's schema, each with its description.
fn parameters(registry: &ToolRegistry, tool: &str) -> Vec<(String, String)> {
    let tool = registry
        .tool(&ToolName::plain(tool))
        .unwrap_or_else(|| panic!("{tool} is registered"));
    let spec = serde_json::to_value(tool.spec()).expect("tool spec should serialize");
    spec["parameters"]["properties"]
        .as_object()
        .expect("properties")
        .iter()
        .map(|(name, schema)| {
            (
                name.clone(),
                schema["description"]
                    .as_str()
                    .expect("description")
                    .to_string(),
            )
        })
        .collect()
}

fn names(parameters: &[(String, String)]) -> Vec<&str> {
    parameters.iter().map(|(name, _)| name.as_str()).collect()
}

/// A call of `tool` with `arguments`.
async fn invocation(tool: &str, arguments: Value) -> ToolInvocation {
    let (session, turn) = make_session_and_context().await;
    let turn = Arc::new(turn);
    ToolInvocation {
        session: Arc::new(session),
        step_context: StepContext::for_test(turn),
        cancellation_token: tokio_util::sync::CancellationToken::new(),
        tracker: Arc::new(tokio::sync::Mutex::new(
            crate::turn_diff_tracker::TurnDiffTracker::new(),
        )),
        call_id: "call-resource".into(),
        tool_name: ToolName::plain(tool),
        source: crate::tools::context::ToolCallSource::Direct,
        payload: ToolPayload::Function {
            arguments: arguments.to_string(),
        },
        native_call: None,
        environments: Default::default(),
    }
}

/// The arguments of a call payload handed to a Codex tool.
fn arguments_of(payload: &ToolPayload) -> Value {
    let ToolPayload::Function { arguments } = payload else {
        panic!("a Codex resource tool takes function arguments");
    };
    serde_json::from_str(arguments).expect("arguments are JSON")
}

fn refusal(result: Result<ToolEnvironments, FunctionCallError>) -> String {
    match result {
        Err(FunctionCallError::RespondToModel(message)) => message,
        Err(FunctionCallError::Fatal(message)) => panic!("fatal: {message}"),
        Err(
            FunctionCallError::FailedBeforeExecution(message) | FunctionCallError::Blocked(message),
        ) => {
            panic!("not a refusal to the model: {message}")
        }
        Ok(_) => panic!("the call is refused"),
    }
}

#[test]
fn the_tools_replace_codexs_and_the_list_takes_a_cursor() {
    let registry = registry(/*environment_qualified*/ false);
    assert!(
        registry
            .tool(&ToolName::plain("list_mcp_resources"))
            .is_none()
    );
    assert!(
        registry
            .tool(&ToolName::plain("read_mcp_resource"))
            .is_none()
    );
    assert_eq!(
        names(&parameters(&registry, LIST)),
        vec!["cursor", "server"]
    );
    assert_eq!(names(&parameters(&registry, READ)), vec!["server", "uri"]);
}

#[test]
fn the_tools_take_an_environment_where_codexs_do() {
    let registry = registry(/*environment_qualified*/ true);
    let (list, read) = codex_resource_tools(/*environment_qualified*/ true);
    for (tool, codex, expected) in [
        (LIST, list, vec!["cursor", "environment_id", "server"]),
        (READ, read, vec!["environment_id", "server", "uri"]),
    ] {
        let parameters = parameters(&registry, tool);
        assert_eq!(names(&parameters), expected, "{tool}");
        // The parameter is described as Codex's tool describes it.
        let codex_spec = serde_json::to_value(codex.spec()).expect("tool spec should serialize");
        let description = parameters
            .iter()
            .find(|(name, _)| name == "environment_id")
            .map(|(_, description)| description.as_str());
        assert_eq!(
            description,
            codex_spec["parameters"]["properties"]["environment_id"]["description"].as_str(),
            "{tool}"
        );
    }
}

#[tokio::test]
async fn a_call_is_handed_on_with_its_cursor_and_environment() {
    let list = list_handler(/*environment_qualified*/ true);
    let call = invocation(
        LIST,
        json!({ "server": "docs", "cursor": "next", "environment_id": "remote" }),
    )
    .await;
    let (_input, codex_call) = list.codex_call(&call).expect("list call");
    assert_eq!(
        arguments_of(&codex_call.payload),
        json!({ "server": "docs", "cursor": "next", "environment_id": "remote" })
    );
    assert_eq!(codex_call.call_id.as_str(), "call-resource");

    let read = read_handler(/*environment_qualified*/ true);
    let call = invocation(
        READ,
        json!({ "server": "docs", "uri": "file:///a", "environment_id": "remote" }),
    )
    .await;
    let (input, codex_call) = read.codex_call(&call).expect("read call");
    assert_eq!(input.uri, "file:///a");
    assert_eq!(
        arguments_of(&codex_call.payload),
        json!({ "server": "docs", "uri": "file:///a", "environment_id": "remote" })
    );

    // A call that names no environment hands none on.
    let call = invocation(READ, json!({ "server": "docs", "uri": "file:///a" })).await;
    let (_input, codex_call) = read.codex_call(&call).expect("read call");
    assert_eq!(
        arguments_of(&codex_call.payload),
        json!({ "server": "docs", "uri": "file:///a" })
    );
}

#[tokio::test]
async fn an_environment_is_refused_where_the_turn_does_not_offer_it() {
    let read = read_handler(/*environment_qualified*/ false);
    let call = invocation(
        READ,
        json!({ "server": "docs", "uri": "file:///a", "environment_id": "remote" }),
    )
    .await;
    assert_eq!(
        refusal(read.environments_for_input(&call)),
        "ReadMcpResourceTool environment selection is unavailable for this turn"
    );
}

#[tokio::test]
async fn a_call_belongs_to_the_environment_of_its_server() {
    // A list of every server belongs to no environment; it is not a call for all of them.
    let list = list_handler(/*environment_qualified*/ false);
    let call = invocation(LIST, json!({})).await;
    assert!(matches!(
        list.environments_for_input(&call),
        Ok(ToolEnvironments::Mcp {
            server: None,
            owner: None
        })
    ));

    // A server the turn does not have is refused before the call's hooks run.
    let call = invocation(LIST, json!({ "server": "missing" })).await;
    let message = refusal(list.environments_for_input(&call));
    assert!(
        message.contains("unknown MCP server 'missing'"),
        "{message}"
    );
    let read = read_handler(/*environment_qualified*/ false);
    let call = invocation(READ, json!({ "server": "missing", "uri": "file:///a" })).await;
    let message = refusal(read.environments_for_input(&call));
    assert!(
        message.contains("unknown MCP server 'missing'"),
        "{message}"
    );

    // A call that cannot be read is refused in Claude Code's words.
    let call = invocation(READ, json!({ "server": "docs" })).await;
    let message = refusal(read.environments_for_input(&call));
    assert!(
        message.contains("The required parameter `uri` is missing"),
        "{message}"
    );
}

#[test]
fn a_resource_over_the_budget_keeps_claude_codes_shape() {
    for policy in [
        codex_utils_output_truncation::TruncationPolicy::Bytes(400),
        codex_utils_output_truncation::TruncationPolicy::Tokens(100),
    ] {
        let budget =
            codex_utils_output_truncation::with_serialization_allowance(policy).byte_budget();
        let mut result = json!({ "contents": [
            { "uri": "file:///a", "mimeType": "text/plain", "text": "a".repeat(4_000) },
            { "uri": "file:///b", "mimeType": "text/markdown", "text": "short" },
            { "uri": "file:///c", "text": "c\n".repeat(2_000) },
        ]});
        fit_to_budget(&mut result, policy);

        let text = result.to_string();
        assert!(text.len() <= budget, "{policy:?}: {} bytes", text.len());
        let contents = result["contents"].as_array().expect("contents");
        assert_eq!(contents.len(), 3, "{policy:?}");
        assert_eq!(contents[0]["uri"], json!("file:///a"), "{policy:?}");
        assert_eq!(contents[0]["mimeType"], json!("text/plain"), "{policy:?}");
        assert_eq!(
            contents[1],
            json!({ "uri": "file:///b", "mimeType": "text/markdown", "text": "short" }),
            "{policy:?}"
        );
        assert_eq!(contents[2]["uri"], json!("file:///c"), "{policy:?}");
        // Each long text is cut on its own, with Codex's marker of what was left out.
        for index in [0, 2] {
            let text = contents[index]["text"].as_str().expect("text");
            assert!(text.contains("truncated…"), "{policy:?}: {text}");
        }
        assert!(
            contents[0]["text"]
                .as_str()
                .is_some_and(|text| text.starts_with('a') && text.ends_with('a')),
            "{policy:?}"
        );
    }

    // A resource within the budget is left as it is.
    let whole = json!({ "contents": [{ "uri": "file:///a", "text": "hello" }] });
    let mut result = whole.clone();
    fit_to_budget(
        &mut result,
        codex_utils_output_truncation::TruncationPolicy::Bytes(400),
    );
    assert_eq!(result, whole);
}

#[tokio::test]
async fn a_hook_s_rewrite_of_a_resource_call_is_read_as_a_call_is() {
    let read = read_handler(/*environment_qualified*/ false);
    let call = invocation(READ, json!({ "server": "docs", "uri": "file:///a" })).await;
    let Err(FunctionCallError::RespondToModel(message)) =
        read.with_updated_hook_input(&call, json!({ "server": "docs" }))
    else {
        panic!("a rewrite without a uri is refused");
    };
    assert!(
        message.contains("The required parameter `uri` is missing"),
        "{message}"
    );
    let rewritten = json!({ "server": "docs", "uri": "file:///b" });
    let updated = read
        .with_updated_hook_input(&call, rewritten.clone())
        .expect("the rewrite is taken");
    assert_eq!(arguments_of(&updated), rewritten);

    let list = list_handler(/*environment_qualified*/ false);
    let call = invocation(LIST, json!({})).await;
    assert!(
        list.with_updated_hook_input(&call, json!({ "server": 7 }))
            .is_err()
    );
    let rewritten = json!({ "server": "docs" });
    let updated = list
        .with_updated_hook_input(&call, rewritten.clone())
        .expect("the rewrite is taken");
    assert_eq!(arguments_of(&updated), rewritten);
}

#[tokio::test]
async fn a_whole_result_is_asked_for_once_a_call() {
    let call = invocation(READ, json!({ "server": "docs", "uri": "file:///a" })).await;
    assert!(!ReadMcpResourceHandler::take_whole_result_request(
        &call.session,
        &call.call_id
    ));
    ReadMcpResourceHandler::request_whole_result(&call.session, &call.call_id);
    assert!(!ReadMcpResourceHandler::take_whole_result_request(
        &call.session,
        "another-call"
    ));
    assert!(ReadMcpResourceHandler::take_whole_result_request(
        &call.session,
        &call.call_id
    ));
    assert!(!ReadMcpResourceHandler::take_whole_result_request(
        &call.session,
        &call.call_id
    ));
}
