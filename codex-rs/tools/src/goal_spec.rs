// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: prompts live in prompts/

//! Responses API tool definitions for persisted thread goals.

use crate::JsonSchema;
use crate::ResponsesApiNamespace;
use crate::ResponsesApiNamespaceTool;
use crate::ResponsesApiTool;
use crate::ToolSpec;
use crate::default_namespace_description;
use serde_json::json;
use std::collections::BTreeMap;

pub const GOALS_NAMESPACE: &str = "goals";
pub const GET_GOAL_TOOL_NAME: &str = "get_goal";
pub const CREATE_GOAL_TOOL_NAME: &str = "create_goal";
pub const UPDATE_GOAL_TOOL_NAME: &str = "update_goal";

fn goal_tool(tool: ResponsesApiTool) -> ToolSpec {
    ToolSpec::Namespace(ResponsesApiNamespace {
        name: GOALS_NAMESPACE.to_string(),
        description: default_namespace_description(GOALS_NAMESPACE),
        tools: vec![ResponsesApiNamespaceTool::Function(tool)],
    })
}

pub fn create_get_goal_tool() -> ToolSpec {
    goal_tool(ResponsesApiTool {
        name: GET_GOAL_TOOL_NAME.to_string(),
        description: codex_prompt_texts::text!("ext/goal/spec/get_goal_description.md").to_string(),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(BTreeMap::new(), Some(Vec::new()), Some(false.into())),
        output_schema: None,
    })
}

pub fn create_create_goal_tool() -> ToolSpec {
    let properties = BTreeMap::from([
        (
            "objective".to_string(),
            JsonSchema::string(Some(
                codex_prompt_texts::text!(
                    "ext/goal/spec/create_goal_objective_param_description.md"
                )
                .to_string(),
            )),
        ),
        (
            "token_budget".to_string(),
            JsonSchema::integer(Some(
                "Positive token budget for the new goal. Omit unless explicitly requested."
                    .to_string(),
            )),
        ),
    ]);

    goal_tool(ResponsesApiTool {
        name: CREATE_GOAL_TOOL_NAME.to_string(),
        description: format!(
            codex_prompt_texts::text!("ext/goal/spec/create_goal_description.md"),
            UPDATE_GOAL_TOOL_NAME = UPDATE_GOAL_TOOL_NAME
        ),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(
            properties,
            /*required*/ Some(vec!["objective".to_string()]),
            Some(false.into()),
        ),
        output_schema: None,
    })
}

pub fn create_update_goal_tool() -> ToolSpec {
    let properties = BTreeMap::from([(
        "status".to_string(),
        JsonSchema::string_enum(
            vec![json!("complete"), json!("blocked"), json!("paused")],
            Some(
                codex_prompt_texts::text!("ext/goal/spec/update_goal_status_param_description.md")
                    .to_string(),
            ),
        ),
    )]);

    goal_tool(ResponsesApiTool {
        name: UPDATE_GOAL_TOOL_NAME.to_string(),
        description: codex_prompt_texts::text!("ext/goal/spec/update_goal_description.md")
            .to_string(),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(
            properties,
            /*required*/ Some(vec!["status".to_string()]),
            Some(false.into()),
        ),
        output_schema: None,
    })
}
