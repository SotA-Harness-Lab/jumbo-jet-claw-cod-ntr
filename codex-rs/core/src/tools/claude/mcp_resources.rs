// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `ListMcpResourcesTool` and `ReadMcpResourceTool`: Claude Code's tools for the resources of
//! MCP servers, in place of Codex's `list_mcp_resources` and `read_mcp_resource`.
//!
//! Delegated: the request to the servers, to Codex's tools. Added: Claude Code's names,
//! parameters and result text, and the binary content of a resource saved to a file, as
//! Claude Code saves it, rather than put into the conversation.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::Arc;

use codex_claude_compat::tools::mcp_resources;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use codex_utils_output_truncation::TruncationPolicy;
use codex_utils_output_truncation::truncate_text;
use codex_utils_output_truncation::with_serialization_allowance;
use serde_json::Value;
use serde_json::json;

use super::PermissionInput;
use super::ToolSwap;
use super::check_permission;
use super::delegated;
use super::output::ClaudeToolOutput;
use super::rejected;
use crate::function_tool::FunctionCallError;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;

/// Offers the two tools in place of Codex's, when the turn has those.
pub(super) fn install(swap: &mut ToolSwap<'_>) {
    if let Some(list) = swap.take("list_mcp_resources") {
        swap.add(ListHandler { codex: list });
    }
    if let Some(read) = swap.take("read_mcp_resource") {
        swap.add(ReadHandler { codex: read });
    }
}

struct ListHandler {
    codex: Arc<dyn CoreToolRuntime>,
}

struct ReadHandler {
    codex: Arc<dyn CoreToolRuntime>,
}

fn arguments(
    invocation: &ToolInvocation,
) -> Result<serde_json::Map<String, Value>, FunctionCallError> {
    let ToolPayload::Function { arguments } = &invocation.payload else {
        return Err(rejected("expected function arguments"));
    };
    match serde_json::from_str::<Value>(arguments) {
        Ok(Value::Object(object)) => Ok(object),
        _ => Err(rejected(
            "InputValidationError: the input is expected as `object`",
        )),
    }
}

impl ToolExecutor<ToolInvocation> for ListHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(mcp_resources::LIST_MCP_RESOURCES)
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::Function(ResponsesApiTool {
            name: mcp_resources::LIST_MCP_RESOURCES.to_string(),
            description: mcp_resources::LIST_DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                BTreeMap::from([(
                    "server".to_string(),
                    JsonSchema::string(Some(
                        mcp_resources::LIST_SERVER_PARAM_DESCRIPTION.to_string(),
                    )),
                )]),
                None,
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(async move {
            let arguments = arguments(&invocation)?;
            let _permission = check_permission(
                &invocation,
                mcp_resources::LIST_MCP_RESOURCES,
                PermissionInput::Tool,
            )
            .await?;
            let server = arguments.get("server").and_then(Value::as_str);
            let codex_arguments = match server {
                Some(server) => json!({ "server": server }),
                None => json!({}),
            };
            let output = self
                .codex
                .handle(delegated(
                    &invocation,
                    ToolPayload::Function {
                        arguments: codex_arguments.to_string(),
                    },
                ))
                .await?;
            let text = output.log_output();
            let (text, response) = match mcp_resources::listed_resources(&text) {
                Some(resources) => (
                    mcp_resources::list_result_text(&resources),
                    Value::Array(resources),
                ),
                None => (text.clone(), Value::String(text)),
            };
            Ok(boxed_tool_output(ClaudeToolOutput::new(text, response)))
        })
    }
}

impl CoreToolRuntime for ListHandler {
    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl ToolExecutor<ToolInvocation> for ReadHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(mcp_resources::READ_MCP_RESOURCE)
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::Function(ResponsesApiTool {
            name: mcp_resources::READ_MCP_RESOURCE.to_string(),
            description: mcp_resources::READ_DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                BTreeMap::from([
                    (
                        "server".to_string(),
                        JsonSchema::string(Some(
                            mcp_resources::READ_SERVER_PARAM_DESCRIPTION.to_string(),
                        )),
                    ),
                    (
                        "uri".to_string(),
                        JsonSchema::string(Some(
                            mcp_resources::READ_URI_PARAM_DESCRIPTION.to_string(),
                        )),
                    ),
                ]),
                Some(vec!["server".to_string(), "uri".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(async move {
            let arguments = arguments(&invocation)?;
            let server = arguments
                .get("server")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let uri = arguments
                .get("uri")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let _permission = check_permission(
                &invocation,
                mcp_resources::READ_MCP_RESOURCE,
                PermissionInput::Tool,
            )
            .await?;
            let payload = ToolPayload::Function {
                arguments: json!({ "server": server, "uri": uri }).to_string(),
            };
            let output = self
                .codex
                .handle(delegated(&invocation, payload.clone()))
                .await?;
            // The resource as the server gave it, not cut to the model's budget, so that its
            // binary content is saved whole; what the model reads is cut here instead.
            let whole = match output.post_tool_use_response(&invocation.call_id, &payload) {
                Some(Value::String(whole)) => whole,
                _ => output.log_output(),
            };
            let (text, response) =
                match mcp_resources::read_contents(&whole, &server, save_resource_blob) {
                    Some(contents) => (contents.to_string(), contents),
                    None => (whole.clone(), Value::String(whole)),
                };
            let policy: TruncationPolicy = invocation
                .step_context
                .settings
                .model_info
                .truncation_policy
                .into();
            let text = truncate_text(&text, with_serialization_allowance(policy));
            Ok(boxed_tool_output(ClaudeToolOutput::new(text, response)))
        })
    }
}

impl CoreToolRuntime for ReadHandler {
    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

/// Saves a resource's binary content to a new file of this machine's temporary directory,
/// named with an extension for its type; returns the file's path.
fn save_resource_blob(bytes: &[u8], mime_type: Option<&str>) -> Result<String, String> {
    save_binary(bytes, mime_type, "ccn-mcp-resources", "mcp-resource")
}

/// Writes `bytes` to a new file in `dir` under the system's temporary directory, named
/// `<prefix>-<id>.<extension of mime_type>`, and returns its path.
pub(super) fn save_binary(
    bytes: &[u8],
    mime_type: Option<&str>,
    dir: &str,
    prefix: &str,
) -> Result<String, String> {
    let dir = std::env::temp_dir().join(dir);
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let path = dir.join(format!(
        "{prefix}-{}.{}",
        uuid::Uuid::new_v4().simple(),
        mcp_resources::blob_extension(mime_type)
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|err| err.to_string())?;
    file.write_all(bytes).map_err(|err| err.to_string())?;
    Ok(path.display().to_string())
}
