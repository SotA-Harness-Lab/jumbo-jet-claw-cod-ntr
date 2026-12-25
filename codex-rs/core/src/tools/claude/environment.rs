// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The `environment_id` parameter of the Claude tools. A turn with several execution
//! environments offers it on every Claude tool that runs a command or touches files, as
//! Codex's own tools (`exec_command`, `apply_patch`, `view_image`) offer theirs: the model
//! names the environment a call works in, and a call without it works in the primary one.
//!
//! The registry asks a tool which environment a call names before the call's hooks and the
//! tool itself run ([`EnvironmentSelector::environments_for_input`]); the tool, its
//! permission checks and the Codex runtime it delegates to then all find that environment in
//! the invocation.

use std::collections::BTreeMap;

use codex_claude_compat::tools::input::Input;
use codex_tools::JsonSchema;
use serde_json::Value;
use serde_json::json;

use super::parse_claude_arguments;
use super::rejected;
use crate::environment_selection::ResolveEnvError;
use crate::function_tool::FunctionCallError;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::handlers::shell_spec::ENVIRONMENT_ID_PARAM_DESCRIPTION;

/// The parameter's name, the one Codex's tools use.
pub(crate) const ENVIRONMENT_ID: &str = "environment_id";

/// Whether a Claude tool takes `environment_id` in this turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EnvironmentSelector {
    offered: bool,
}

impl EnvironmentSelector {
    /// `offered` is whether the turn has several environments.
    pub(crate) fn new(offered: bool) -> Self {
        Self { offered }
    }

    /// Adds the parameter to a tool's schema when the turn offers it, described as Codex's
    /// tools describe theirs.
    pub(crate) fn add_parameter(self, properties: &mut BTreeMap<String, JsonSchema>) {
        if self.offered {
            properties.insert(
                ENVIRONMENT_ID.to_string(),
                JsonSchema::string(Some(ENVIRONMENT_ID_PARAM_DESCRIPTION.to_string())),
            );
        }
    }

    /// Takes the selector out of a tool's `arguments`: what is left is for the tool's own
    /// parser, which does not know the parameter.
    fn split(
        self,
        tool: &str,
        mut arguments: Value,
    ) -> Result<(Value, Option<String>), FunctionCallError> {
        let value = arguments
            .as_object_mut()
            .and_then(|object| object.remove(ENVIRONMENT_ID))
            .filter(|value| !value.is_null());
        let Some(value) = value else {
            return Ok((arguments, None));
        };
        let mut input = Input::new(tool, json!({ "environment_id": value }), &[ENVIRONMENT_ID]);
        let environment_id = input.string(ENVIRONMENT_ID);
        input.finish().map_err(|message| rejected(&message))?;
        Ok((arguments, environment_id))
    }

    /// [`Self::split`] for a call of the turn `invocation` belongs to. A turn that does not
    /// offer the parameter has one environment: a call that names it is taken as one that
    /// names none, as Codex's own tools take it, and a call that names another is refused.
    fn split_for_turn(
        self,
        tool: &str,
        invocation: &ToolInvocation,
        arguments: Value,
    ) -> Result<(Value, Option<String>), FunctionCallError> {
        let (arguments, environment_id) = self.split(tool, arguments)?;
        if self.offered {
            return Ok((arguments, environment_id));
        }
        let only = invocation
            .step_context
            .environments
            .resolve_env(/*target*/ None)
            .ok()
            .map(|environment| environment.selection.environment_id.as_str());
        match environment_id {
            Some(environment_id) if only != Some(environment_id.as_str()) => {
                // The turn's own environment that cannot be used yet is reported as Codex's
                // tools report it; any other id is refused by the tool's own name.
                match invocation
                    .step_context
                    .resolve_env(Some(environment_id.as_str()))
                {
                    Err(
                        err @ (ResolveEnvError::Starting(_)
                        | ResolveEnvError::Failed { .. }
                        | ResolveEnvError::Unavailable(_)),
                    ) => Err(err.into()),
                    _ => Err(FunctionCallError::RespondToModel(format!(
                        "{tool} environment selection is unavailable for this turn"
                    ))),
                }
            }
            _ => Ok((arguments, None)),
        }
    }

    /// The arguments of a call of `tool` without the selector, for the tool's own parser.
    pub(crate) fn arguments(
        self,
        tool: &str,
        invocation: &ToolInvocation,
    ) -> Result<Value, FunctionCallError> {
        let arguments: Value = parse_claude_arguments(tool, invocation)?;
        self.split_for_turn(tool, invocation, arguments)
            .map(|(arguments, _environment_id)| arguments)
    }

    /// The environment a call of `tool` works in. Where the parameter is offered, that is
    /// the environment the call names, or the turn's only one, resolved as Codex's tools resolve
    /// theirs: an id the turn does not have is an error for the model. Elsewhere the call is
    /// left to the turn's only environment, which it may name.
    pub(crate) fn environments_for_input(
        self,
        tool: &str,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        // Arguments that cannot be read are reported by the tool itself.
        let environment_id = match &invocation.payload {
            ToolPayload::Function { arguments } => match serde_json::from_str(arguments) {
                Ok(arguments) => self.split_for_turn(tool, invocation, arguments)?.1,
                Err(_) => None,
            },
            _ => None,
        };
        let environments = &invocation.step_context.environments;
        if !self.offered {
            // The turn's only environment, as Codex's tools select it, so that hooks see
            // where the call runs; a turn without one leaves the call to all of them.
            return Ok(environments
                .resolve_env(environment_id.as_deref())
                .map_or(ToolEnvironments::All, ToolEnvironments::single_executor));
        }
        let environment = environments.resolve_env(environment_id.as_deref())?;
        Ok(ToolEnvironments::single_executor(environment))
    }

    /// The input a `PreToolUse` hook rewrote a call's to, without the selector, for the
    /// tool's own parser. The environment of a call is settled before its hooks run and a
    /// hook cannot move the call to another one: a rewrite that names another environment
    /// than the call's is refused, also in a turn with one environment.
    pub(crate) fn hook_rewrite_arguments(
        self,
        invocation: &ToolInvocation,
        mut updated_input: Value,
    ) -> Result<Value, FunctionCallError> {
        let rewritten_environment = updated_input
            .as_object_mut()
            .and_then(|object| object.remove(ENVIRONMENT_ID))
            .filter(|value| !value.is_null());
        if let Some(rewritten_environment) = rewritten_environment {
            let call_environment = self.delegated_id(invocation).or_else(|| {
                invocation
                    .step_context
                    .environments
                    .resolve_env(/*target*/ None)
                    .ok()
                    .map(|environment| environment.selection.environment_id.as_str())
            });
            if rewritten_environment.as_str() != call_environment {
                return Err(FunctionCallError::RespondToModel(
                    "PreToolUse hook cannot change the tool environment (environment_id)"
                        .to_string(),
                ));
            }
        }
        Ok(updated_input)
    }

    /// The id to name in what the call hands to a Codex runtime (`exec_command`,
    /// `view_image`, a patch): the call's environment where the parameter is offered.
    pub(crate) fn delegated_id(self, invocation: &ToolInvocation) -> Option<&str> {
        if self.offered {
            invocation.environments.single_id()
        } else {
            None
        }
    }

    /// Names the call's environment in the `arguments` of a Codex function tool the call
    /// is handed to.
    pub(crate) fn pass_on(self, invocation: &ToolInvocation, arguments: &mut Value) {
        set_environment_id(arguments, self.delegated_id(invocation));
    }
}

/// Sets `environment_id` in the arguments of a Codex function tool.
fn set_environment_id(arguments: &mut Value, environment_id: Option<&str>) {
    if let Some(environment_id) = environment_id {
        arguments[ENVIRONMENT_ID] = json!(environment_id);
    }
}

/// `arguments` of a Claude tool call without its `environment_id`, for a parser that does
/// not know the parameter.
pub(crate) fn without_environment_id(mut arguments: Value) -> Value {
    if let Some(object) = arguments.as_object_mut() {
        object.remove(ENVIRONMENT_ID);
    }
    arguments
}

#[cfg(test)]
#[path = "environment_tests.rs"]
mod tests;
