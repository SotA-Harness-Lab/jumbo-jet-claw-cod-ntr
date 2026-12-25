// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code; shared the
// `environment_id` description and the Windows shell guidance with the Claude tools

use super::ENVIRONMENT_ID_DESCRIPTION;
use super::LEGACY_ENVIRONMENT_ID_DESCRIPTION;
use super::unified_exec::ExecCommandHandlerOptions;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiNamespace;
use codex_tools::ResponsesApiNamespaceTool;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolSpec;
use serde_json::Value;
use serde_json::json;
use std::collections::BTreeMap;

/// Description of the `environment_id` parameter of a Claude tool that runs in one of the
/// turn's environments, which it offers only when the turn has several.
pub(crate) const ENVIRONMENT_ID_PARAM_DESCRIPTION: &str = ENVIRONMENT_ID_DESCRIPTION;

pub(crate) enum ShellToolContext {
    Direct,
    CodeMode,
}

impl ShellToolContext {
    fn max_output_tokens(self) -> JsonSchema {
        let description = match self {
            Self::Direct => {
                "Output token budget. Defaults to 10000 tokens; larger requests may be capped by policy."
            }
            Self::CodeMode => {
                "Output token budget. If omitted, return all captured output up to policy limits."
            }
        };
        JsonSchema::number(Some(description.to_string()))
    }
}

pub(crate) fn create_exec_command_tool(
    options: ExecCommandHandlerOptions,
    context: ShellToolContext,
) -> ToolSpec {
    let yield_time_ms_description =
        "Wait before yielding output. Defaults to 10000 ms; effective range is 250-30000 ms.";
    let mut properties = BTreeMap::from([
        (
            "cmd".to_string(),
            JsonSchema::string(Some("Shell command to execute.".to_string())),
        ),
        (
            "workdir".to_string(),
            JsonSchema::string(Some(
                "Working directory for the command. Defaults to the turn cwd.".to_string(),
            )),
        ),
        (
            "tty".to_string(),
            JsonSchema::boolean(Some(
                "True allocates a PTY for the command; false or omitted uses plain pipes."
                    .to_string(),
            )),
        ),
        (
            "yield_time_ms".to_string(),
            JsonSchema::number(Some(yield_time_ms_description.to_string())),
        ),
        ("max_output_tokens".to_string(), context.max_output_tokens()),
    ]);
    properties.insert(
        "shell".to_string(),
        JsonSchema::string(Some(
            "Shell binary to launch. Defaults to the user's default shell.".to_string(),
        )),
    );
    properties.insert(
        "login".to_string(),
        JsonSchema::boolean(Some(
            if options.has_powershell {
                codex_prompt_texts::text!(
                    "core/tools/handlers/shell_spec/login_description_powershell.md"
                )
            } else {
                "Request login-shell startup. Omit to inherit."
            }
            .to_string(),
        )),
    );
    if let Some(description) = options.environment_id_description {
        properties.insert(
            "environment_id".to_string(),
            JsonSchema::string(Some(description.to_string())),
        );
    }
    properties.extend(create_approval_parameters(
        options.exec_permission_approvals_enabled,
    ));

    ToolSpec::Function(ResponsesApiTool {
        name: "exec_command".to_string(),
        description: if options.include_windows_shell_guidance {
            format!(
                "Runs a command in a PTY, returning output or a session ID for ongoing interaction.\n\n{}",
                windows_shell_guidance()
            )
        } else {
            "Runs a command in a PTY, returning output or a session ID for ongoing interaction."
                .to_string()
        },
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(
            properties,
            Some(vec!["cmd".to_string()]),
            Some(false.into()),
        ),
        output_schema: Some(unified_exec_output_schema().into()),
    })
}

pub(super) fn create_write_stdin_tool(context: ShellToolContext) -> ToolSpec {
    let properties = BTreeMap::from([
        (
            "session_id".to_string(),
            JsonSchema::number(Some(
                "Identifier of the running unified exec session.".to_string(),
            )),
        ),
        (
            "chars".to_string(),
            JsonSchema::string(Some(
                "Bytes to write to stdin. Defaults to empty, which polls without writing."
                    .to_string(),
            )),
        ),
        (
            "yield_time_ms".to_string(),
            JsonSchema::number(Some(
                codex_prompt_texts::text!(
                    "core/tools/handlers/shell_spec/write_stdin_yield_time_description.md"
                )
                .to_string(),
            )),
        ),
        ("max_output_tokens".to_string(), context.max_output_tokens()),
    ]);

    ToolSpec::Function(ResponsesApiTool {
        name: "write_stdin".to_string(),
        description:
            "Writes characters to an existing unified exec session and returns recent output."
                .to_string(),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(
            properties,
            Some(vec!["session_id".to_string()]),
            Some(false.into()),
        ),
        output_schema: Some(unified_exec_output_schema().into()),
    })
}

pub(crate) const PERMISSIONS_NAMESPACE: &str = "permissions";
pub(crate) const REQUEST_PERMISSIONS_TOOL_NAME: &str = "request_permissions";

pub(crate) fn create_request_permissions_tool(per_environment_context: bool) -> ToolSpec {
    let (targeting, id_description) = if per_environment_context {
        (
            "`environment_id` is required when more than one environment is attached.",
            ENVIRONMENT_ID_DESCRIPTION,
        )
    } else {
        (
            "Use environment_id to target a specific attached environment; omit it to use the primary environment.",
            LEGACY_ENVIRONMENT_ID_DESCRIPTION,
        )
    };
    let properties = BTreeMap::from([
        (
            "reason".to_string(),
            JsonSchema::string(Some(
                "Optional short explanation for why additional permissions are needed.".to_string(),
            )),
        ),
        (
            "environment_id".to_string(),
            JsonSchema::string(Some(id_description.to_string())),
        ),
        ("permissions".to_string(), permission_profile_schema()),
    ]);

    let tool = ResponsesApiTool {
        name: REQUEST_PERMISSIONS_TOOL_NAME.to_string(),
        description: format!(
            codex_prompt_texts::text!(
                "core/tools/handlers/shell_spec/request_permissions_description.md"
            ),
            targeting = targeting
        ),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(
            properties,
            Some(vec!["permissions".to_string()]),
            Some(false.into()),
        ),
        output_schema: None,
    };
    ToolSpec::Namespace(ResponsesApiNamespace {
        name: PERMISSIONS_NAMESPACE.to_string(),
        description: "Request additional filesystem or network permissions.".to_string(),
        tools: vec![ResponsesApiNamespaceTool::Function(tool)],
    })
}

fn unified_exec_output_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "chunk_id": {
                "type": "string",
                "description": "Chunk identifier included when the response reports one."
            },
            "wall_time_seconds": {
                "type": "number",
                "description": "Elapsed wall time spent waiting for output in seconds."
            },
            "exit_code": {
                "type": "number",
                "description": "Process exit code when the command finished during this call."
            },
            "session_id": {
                "type": "number",
                "description": "Session identifier to pass to write_stdin when the process is still running."
            },
            "original_token_count": {
                "type": "number",
                "description": "Approximate token count before output truncation."
            },
            "output": {
                "type": "string",
                "description": "Command output text, possibly truncated."
            }
        },
        "required": ["wall_time_seconds", "output"],
        "additionalProperties": false
    })
}

fn create_approval_parameters(
    exec_permission_approvals_enabled: bool,
) -> BTreeMap<String, JsonSchema> {
    let mut sandbox_permission_values = vec![json!("use_default")];
    if exec_permission_approvals_enabled {
        sandbox_permission_values.push(json!("with_additional_permissions"));
    }
    sandbox_permission_values.push(json!("require_escalated"));
    let sandbox_permissions_description = if exec_permission_approvals_enabled {
        codex_prompt_texts::text!(
            "core/tools/handlers/shell_spec/sandbox_permissions_description_additional.md"
        )
    } else {
        codex_prompt_texts::text!(
            "core/tools/handlers/shell_spec/sandbox_permissions_description.md"
        )
    };

    let mut properties = BTreeMap::from([
        (
            "sandbox_permissions".to_string(),
            JsonSchema::string_enum(
                sandbox_permission_values,
                Some(sandbox_permissions_description.to_string()),
            ),
        ),
        (
            "justification".to_string(),
            JsonSchema::string(Some(
                "User-facing approval question for `require_escalated`; omit otherwise."
                    .to_string(),
            )),
        ),
        (
            "prefix_rule".to_string(),
            JsonSchema::array(
                JsonSchema::string(/*description*/ None),
                Some(
                    codex_prompt_texts::text!(
                        "core/tools/handlers/shell_spec/prefix_rule_description.md"
                    )
                    .to_string(),
                ),
            ),
        ),
    ]);

    if exec_permission_approvals_enabled {
        let mut additional_permissions = permission_profile_schema();
        additional_permissions.description = Some(
            codex_prompt_texts::text!(
                "core/tools/handlers/shell_spec/additional_permissions_description.md"
            )
            .into(),
        );
        properties.insert("additional_permissions".to_string(), additional_permissions);
    }

    properties
}

/// The schema of a request for filesystem or network access with one command, described by
/// `description`.
pub(crate) fn additional_permissions_schema(description: &str) -> JsonSchema {
    let mut schema = permission_profile_schema();
    schema.description = Some(description.into());
    schema
}

/// The schema of a rule the model proposes with a command: the command's leading words.
pub(crate) fn prefix_rule_schema(description: &str) -> JsonSchema {
    JsonSchema::array(
        JsonSchema::string(/*description*/ None),
        Some(description.to_string()),
    )
}

fn permission_profile_schema() -> JsonSchema {
    let mut schema = JsonSchema::object(
        BTreeMap::from([
            ("network".to_string(), network_permissions_schema()),
            ("file_system".to_string(), file_system_permissions_schema()),
        ]),
        /*required*/ None,
        Some(false.into()),
    );
    schema.description = Some("Filesystem or network access request.".into());
    schema
}

fn network_permissions_schema() -> JsonSchema {
    let mut schema = JsonSchema::object(
        BTreeMap::from([(
            "enabled".to_string(),
            JsonSchema::boolean(Some(
                "True requests network access; false or omitted requests none.".to_string(),
            )),
        )]),
        /*required*/ None,
        Some(false.into()),
    );
    schema.description = Some("Network access request.".into());
    schema
}

fn file_system_permissions_schema() -> JsonSchema {
    let mut schema = JsonSchema::object(
        BTreeMap::from([
            (
                "read".to_string(),
                JsonSchema::array(
                    JsonSchema::string(/*description*/ None),
                    Some(
                        "Absolute paths to grant read access; omit when none are needed."
                            .to_string(),
                    ),
                ),
            ),
            (
                "write".to_string(),
                JsonSchema::array(
                    JsonSchema::string(/*description*/ None),
                    Some(
                        "Absolute paths to grant write access; omit when none are needed."
                            .to_string(),
                    ),
                ),
            ),
        ]),
        /*required*/ None,
        Some(false.into()),
    );
    schema.description = Some("Filesystem access request.".into());
    schema
}

pub(crate) fn windows_shell_guidance() -> &'static str {
    codex_prompt_texts::text!("core/tools/handlers/shell_spec/windows_shell_guidance.md")
}

#[cfg(test)]
#[path = "shell_spec_tests.rs"]
mod tests;
