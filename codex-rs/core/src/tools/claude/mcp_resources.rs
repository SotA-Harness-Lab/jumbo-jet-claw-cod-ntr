// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `ListMcpResourcesTool` and `ReadMcpResourceTool`: Claude Code's tools for the resources of
//! MCP servers, in place of Codex's `list_mcp_resources` and `read_mcp_resource`.
//!
//! Delegated: the request to the servers, to Codex's tools, and with it which environment
//! owns the server a call names, so that the hooks of that environment alone run for the
//! call. Added: Claude Code's names, parameters and result text, and the binary content of a
//! resource saved to a file, as Claude Code saves it, rather than put into the conversation.
//! Kept from Codex's tools: the list's `cursor`, `environment_id` where servers of the
//! same name in several environments are told apart by it, and the servers a list of every
//! server leaves out because they have not started.
//!
//! A read resource is held to the model's budget here, not by Codex's tool: this tool asks
//! that one for the whole result and shortens the text of each content, so that a resource
//! over the budget still has Claude Code's shape and its binary content is saved whole.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::Arc;

use codex_claude_compat::tools::mcp_resources;
use codex_claude_compat::tools::mcp_resources::LIST_MCP_RESOURCES;
use codex_claude_compat::tools::mcp_resources::READ_MCP_RESOURCE;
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
use super::environment::ENVIRONMENT_ID;
use super::environment::EnvironmentSelector;
use super::output::ClaudeToolOutput;
use super::rejected;
use crate::function_tool::FunctionCallError;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::handlers::ReadMcpResourceHandler;
use crate::tools::handlers::mcp_resource_spec::MCP_RESOURCE_NAMESPACE;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;

/// Offers the two tools in place of Codex's, when the turn has those.
///
/// For a model that declares `deferred_mcp_resource_tools` Codex puts its tools into the
/// `mcp_utils` namespace, found through tool search: the Claude tools then take their place
/// there too, found the same way, as Claude Code defers them behind its own tool search.
pub(super) fn install(swap: &mut ToolSwap<'_>) {
    if let Some(list) = swap.take("list_mcp_resources") {
        swap.add(ListHandler {
            environment: ServerEnvironment::of(list.as_ref()),
            codex: list,
        });
    } else if let Some((list, exposure)) = swap.take_named_with_exposure(ToolName::namespaced(
        MCP_RESOURCE_NAMESPACE,
        "list_mcp_resources",
    )) {
        swap.add_with_exposure(
            ListHandler {
                environment: ServerEnvironment::of(list.as_ref()),
                codex: list,
            },
            exposure,
        );
    }
    if let Some(read) = swap.take("read_mcp_resource") {
        swap.add(ReadHandler {
            environment: ServerEnvironment::of(read.as_ref()),
            codex: read,
        });
    } else if let Some((read, exposure)) = swap.take_named_with_exposure(ToolName::namespaced(
        MCP_RESOURCE_NAMESPACE,
        "read_mcp_resource",
    )) {
        swap.add_with_exposure(
            ReadHandler {
                environment: ServerEnvironment::of(read.as_ref()),
                codex: read,
            },
            exposure,
        );
    }
}

struct ListHandler {
    codex: Arc<dyn CoreToolRuntime>,
    /// Whether a call may name the environment of its server.
    environment: ServerEnvironment,
}

struct ReadHandler {
    codex: Arc<dyn CoreToolRuntime>,
    /// Whether a call may name the environment of its server.
    environment: ServerEnvironment,
}

/// The `environment_id` of the two tools. Codex's tools take it where servers are told apart
/// by their environment, which is not every turn with several environments, and describe it
/// for a server, not for a command; so it is offered when the Codex tool offers it, with the
/// Codex tool's description. A call's `environment_id` is otherwise read as the other Claude
/// tools read theirs.
#[derive(Clone)]
struct ServerEnvironment {
    /// The parameter as the Codex tool describes it, in a turn that offers it.
    parameter: Option<JsonSchema>,
    selector: EnvironmentSelector,
}

impl ServerEnvironment {
    /// What `codex`, the Codex tool a Claude tool stands for, offers in this turn.
    fn of(codex: &dyn CoreToolRuntime) -> Self {
        let parameter = match codex.spec() {
            ToolSpec::Function(tool) => tool
                .parameters
                .properties
                .and_then(|mut properties| properties.remove(ENVIRONMENT_ID)),
            _ => None,
        };
        Self {
            selector: EnvironmentSelector::new(parameter.is_some()),
            parameter,
        }
    }

    /// Adds the parameter to a tool's schema when the turn offers it.
    fn add_parameter(&self, properties: &mut BTreeMap<String, JsonSchema>) {
        if let Some(parameter) = &self.parameter {
            properties.insert(ENVIRONMENT_ID.to_string(), parameter.clone());
        }
    }

    /// The arguments of a call of `tool` without `environment_id`, for the tool's own
    /// parser, and the environment the call names for its server. In a turn that does not
    /// offer the parameter no call names one: the selector refuses an environment the turn
    /// does not have, and the turn's only one tells no servers apart.
    fn split(
        &self,
        tool: &str,
        invocation: &ToolInvocation,
    ) -> Result<(Value, Option<String>), FunctionCallError> {
        let arguments = self.selector.arguments(tool, invocation)?;
        // The selector has checked the id, which it does not hand out.
        let environment_id = match &invocation.payload {
            _ if self.parameter.is_none() => None,
            ToolPayload::Function { arguments: given } => {
                serde_json::from_str::<Value>(given).ok().and_then(|given| {
                    given
                        .get(ENVIRONMENT_ID)
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
            }
            _ => None,
        };
        Ok((arguments, environment_id))
    }
}

/// The call handed to a Codex resource tool: `arguments` are that tool's, to which the
/// environment the call names is added.
fn delegated_call(
    invocation: &ToolInvocation,
    mut arguments: Value,
    environment_id: Option<String>,
) -> ToolInvocation {
    if let Some(environment_id) = environment_id {
        arguments[ENVIRONMENT_ID] = json!(environment_id);
    }
    delegated(
        invocation,
        ToolPayload::Function {
            arguments: arguments.to_string(),
        },
    )
}

impl ListHandler {
    /// The call's input and the call of Codex's `list_mcp_resources` it stands for.
    fn codex_call(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<(mcp_resources::ListInput, ToolInvocation), FunctionCallError> {
        let (arguments, environment_id) = self.environment.split(LIST_MCP_RESOURCES, invocation)?;
        let input =
            mcp_resources::ListInput::parse(arguments).map_err(|message| rejected(&message))?;
        let call = delegated_call(invocation, input.codex_arguments(), environment_id);
        Ok((input, call))
    }
}

impl ToolExecutor<ToolInvocation> for ListHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(LIST_MCP_RESOURCES)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "server".to_string(),
                JsonSchema::string(Some(
                    mcp_resources::LIST_SERVER_PARAM_DESCRIPTION.to_string(),
                )),
            ),
            (
                "cursor".to_string(),
                JsonSchema::string(Some(
                    mcp_resources::LIST_CURSOR_PARAM_DESCRIPTION.to_string(),
                )),
            ),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: LIST_MCP_RESOURCES.to_string(),
            description: mcp_resources::LIST_DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(properties, None, Some(false.into())),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(async move {
            let (_input, call) = self.codex_call(&invocation)?;
            let _permission =
                check_permission(&invocation, LIST_MCP_RESOURCES, PermissionInput::Tool).await?;
            let output = self.codex.handle(call).await?;
            let text = output.log_output();
            let (text, response) = match mcp_resources::listed_resources(&text) {
                Some(listed) => (
                    mcp_resources::list_result_text(&listed),
                    Value::Array(listed.resources),
                ),
                None => (text.clone(), Value::String(text)),
            };
            Ok(boxed_tool_output(ClaudeToolOutput::new(text, response)))
        })
    }
}

impl CoreToolRuntime for ListHandler {
    /// Takes a `PreToolUse` hook's input only when the tool can read it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started. The server and
    /// its environment are the call's own: the registry holds a rewrite to them.
    fn with_updated_hook_input(
        &self,
        invocation: &ToolInvocation,
        updated_input: Value,
    ) -> Result<ToolPayload, FunctionCallError> {
        super::with_validated_hook_input(
            /*environment*/ None,
            invocation,
            updated_input,
            |arguments| {
                mcp_resources::ListInput::parse(arguments).map_err(|message| rejected(&message))
            },
        )
    }

    /// The environment that owns the server the call names, as Codex's tool finds it. A
    /// call for a server the turn does not have is refused here, before its hooks run.
    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        let (_input, call) = self.codex_call(invocation)?;
        self.codex.environments_for_input(&call)
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl ReadHandler {
    /// The call's input and the call of Codex's `read_mcp_resource` it stands for.
    fn codex_call(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<(mcp_resources::ReadInput, ToolInvocation), FunctionCallError> {
        let (arguments, environment_id) = self.environment.split(READ_MCP_RESOURCE, invocation)?;
        let input =
            mcp_resources::ReadInput::parse(arguments).map_err(|message| rejected(&message))?;
        let call = delegated_call(invocation, input.codex_arguments(), environment_id);
        Ok((input, call))
    }
}

impl ToolExecutor<ToolInvocation> for ReadHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(READ_MCP_RESOURCE)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "server".to_string(),
                JsonSchema::string(Some(
                    mcp_resources::READ_SERVER_PARAM_DESCRIPTION.to_string(),
                )),
            ),
            (
                "uri".to_string(),
                JsonSchema::string(Some(mcp_resources::READ_URI_PARAM_DESCRIPTION.to_string())),
            ),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: READ_MCP_RESOURCE.to_string(),
            description: mcp_resources::READ_DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["server".to_string(), "uri".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(async move {
            let (input, call) = self.codex_call(&invocation)?;
            let _permission =
                check_permission(&invocation, READ_MCP_RESOURCE, PermissionInput::Tool).await?;
            // The result comes whole and is held to the model's budget below.
            ReadMcpResourceHandler::request_whole_result(&invocation.session, &invocation.call_id);
            let output = self.codex.handle(call).await;
            // The runtime took the request unless it refused the call before reading.
            let _ = ReadMcpResourceHandler::take_whole_result_request(
                &invocation.session,
                &invocation.call_id,
            );
            let text = output?.log_output();
            let contents = mcp_resources::read_contents(&text, &input.server, save_resource_blob);
            let (text, response) = match contents {
                Some(mut contents) => {
                    fit_to_budget(
                        &mut contents,
                        invocation
                            .step_context
                            .settings
                            .model_info
                            .truncation_policy
                            .into(),
                    );
                    (contents.to_string(), contents)
                }
                None => (text.clone(), Value::String(text)),
            };
            Ok(boxed_tool_output(ClaudeToolOutput::new(text, response)))
        })
    }
}

impl CoreToolRuntime for ReadHandler {
    /// Takes a `PreToolUse` hook's input only when the tool can read it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started. The server and
    /// its environment are the call's own: the registry holds a rewrite to them.
    fn with_updated_hook_input(
        &self,
        invocation: &ToolInvocation,
        updated_input: Value,
    ) -> Result<ToolPayload, FunctionCallError> {
        super::with_validated_hook_input(
            /*environment*/ None,
            invocation,
            updated_input,
            |arguments| {
                mcp_resources::ReadInput::parse(arguments).map_err(|message| rejected(&message))
            },
        )
    }

    /// The environment that owns the server the call names, as Codex's tool finds it. A
    /// call for a server the turn does not have is refused here, before its hooks run.
    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        let (_input, call) = self.codex_call(invocation)?;
        self.codex.environments_for_input(&call)
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

/// Holds a read resource (`result`, Claude Code's `contents`) to the budget the history
/// holds a tool result to under `policy`, so that the history does not cut the result in the
/// middle: each content keeps its fields, and a text too long for its share of the budget
/// is cut in its middle as Codex cuts text, with Codex's marker of what was left out, in the
/// policy's unit.
fn fit_to_budget(result: &mut Value, policy: TruncationPolicy) {
    let Some(contents) = result.get_mut("contents").and_then(Value::as_array_mut) else {
        return;
    };
    let budget = with_serialization_allowance(policy).byte_budget();
    mcp_resources::fit_read_contents(contents, budget, |text, bytes| {
        let policy = match policy {
            TruncationPolicy::Bytes(_) => TruncationPolicy::Bytes(bytes),
            TruncationPolicy::Tokens(_) => {
                TruncationPolicy::Tokens(TruncationPolicy::Bytes(bytes).token_budget())
            }
        };
        truncate_text(text, policy)
    });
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

#[cfg(test)]
#[path = "mcp_resources_tests.rs"]
mod tests;
