// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `NotebookEdit`: Claude Code's tool for the cells of a Jupyter notebook.
//!
//! Delegated: the write, as a patch applied by Codex's `apply_patch` runtime (approval,
//! sandbox, patch events and the turn's diff). Added: Claude Code's parameters and checks,
//! the rule that the notebook is read first and not changed since, the edit of its cells
//! (`codex_claude_compat::tools::notebook_edit`) and its messages.

use std::collections::BTreeMap;
use std::sync::Arc;

use codex_claude_compat::tools::NOTEBOOK_EDIT;
use codex_claude_compat::tools::notebook_edit;
use codex_claude_compat::tools::patch;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use futures::future::BoxFuture;
use serde_json::json;

use super::PermissionInput;
use super::ToolSwap;
use super::check_permission;
use super::environment::EnvironmentSelector;
use super::failed;
use super::files;
use super::files::FileTarget;
use super::files::ReadFirst;
use super::files::apply_patch;
use super::output::ClaudeToolOutput;
use super::rejected;
use super::write::patch_runtime;
use crate::function_tool::FunctionCallError;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::PostToolUsePayload;
use crate::tools::registry::PreToolUsePayload;
use crate::tools::registry::ToolExecutor;

/// Offers `NotebookEdit`, over the same patch runtime as `Write` and `Edit`.
pub(super) fn install(swap: &mut ToolSwap<'_>, environment: EnvironmentSelector) {
    if let Some(apply_patch) = patch_runtime(swap) {
        swap.add(NotebookEditHandler {
            apply_patch,
            environment,
        });
    }
}

struct NotebookEditHandler {
    apply_patch: Arc<dyn CoreToolRuntime>,
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
}

impl ToolExecutor<ToolInvocation> for NotebookEditHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(NOTEBOOK_EDIT)
    }

    fn spec(&self) -> ToolSpec {
        let string = |description: &str| JsonSchema::string(Some(description.to_string()));
        let choice = |description: &str, values: &[&str]| {
            JsonSchema::string_enum(
                values.iter().map(|value| json!(value)).collect(),
                Some(description.to_string()),
            )
        };
        let mut properties = BTreeMap::from([
            (
                "notebook_path".to_string(),
                string(notebook_edit::NOTEBOOK_PATH_PARAM_DESCRIPTION),
            ),
            (
                "cell_id".to_string(),
                string(notebook_edit::CELL_ID_PARAM_DESCRIPTION),
            ),
            (
                "new_source".to_string(),
                string(notebook_edit::NEW_SOURCE_PARAM_DESCRIPTION),
            ),
            (
                "cell_type".to_string(),
                choice(
                    notebook_edit::CELL_TYPE_PARAM_DESCRIPTION,
                    notebook_edit::CELL_TYPES,
                ),
            ),
            (
                "edit_mode".to_string(),
                choice(
                    notebook_edit::EDIT_MODE_PARAM_DESCRIPTION,
                    notebook_edit::EDIT_MODES,
                ),
            ),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: NOTEBOOK_EDIT.to_string(),
            description: notebook_edit::DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["notebook_path".to_string(), "new_source".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle<'a>(&'a self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'a>
    where
        ToolInvocation: 'a,
    {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for NotebookEditHandler {
    /// Takes a `PreToolUse` hook's input only when the tool can read it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started.
    fn with_updated_hook_input(
        &self,
        invocation: ToolInvocation,
        updated_input: serde_json::Value,
    ) -> Result<ToolInvocation, FunctionCallError> {
        super::with_validated_hook_input(
            Some(self.environment),
            invocation,
            updated_input,
            checked_input,
        )
    }

    /// The patch the call would hand `apply_patch`, worked out from the file as it is and
    /// without changing anything: no permission is asked and nothing is recorded as read
    /// or written. See [`ReadFirst::Waived`] for the rule it leaves out.
    fn delegated_payload<'a>(
        &'a self,
        invocation: &'a ToolInvocation,
    ) -> BoxFuture<'a, Result<Option<ToolPayload>, FunctionCallError>> {
        Box::pin(async move {
            let call = NotebookEditCall::parse(self, invocation)?;
            let planned = call.plan(invocation, ReadFirst::Waived).await?;
            match planned.patch {
                Some(patch) => Ok(Some(files::patch_payload(
                    invocation,
                    self.environment,
                    patch,
                ))),
                None => Err(files::nothing_to_patch(NOTEBOOK_EDIT, &call.path)),
            }
        })
    }

    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment
            .environments_for_input(NOTEBOOK_EDIT, invocation)
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }

    fn pre_tool_use_payload(&self, invocation: &ToolInvocation) -> Option<PreToolUsePayload> {
        files::pre_tool_use_payload(invocation)
    }

    fn post_tool_use_payload(
        &self,
        invocation: &ToolInvocation,
        result: &dyn ToolOutput,
    ) -> Option<PostToolUsePayload> {
        files::post_tool_use_payload(invocation, result)
    }
}

/// A call's input without `environment_id`, read and checked as Claude Code checks it.
fn checked_input(
    arguments: serde_json::Value,
) -> Result<notebook_edit::NotebookEditInput, FunctionCallError> {
    let args =
        notebook_edit::NotebookEditInput::parse(arguments).map_err(|message| rejected(&message))?;
    args.validate().map_err(|message| rejected(&message))?;
    Ok(args)
}

/// A `NotebookEdit` call's input and the notebook it names.
struct NotebookEditCall<'a> {
    args: notebook_edit::NotebookEditInput,
    target: FileTarget<'a>,
    /// The notebook's path as the executor's operating system writes it.
    path: String,
}

/// What a `NotebookEdit` call does to its notebook.
struct PlannedNotebookEdit {
    /// The patch that makes the edit; `None` when the edit leaves the file as it is.
    patch: Option<String>,
    /// The notebook's content before the call.
    current: String,
    edited: notebook_edit::EditedNotebook,
}

impl<'a> NotebookEditCall<'a> {
    /// Reads the call and finds its notebook, changing nothing.
    fn parse(
        handler: &NotebookEditHandler,
        invocation: &'a ToolInvocation,
    ) -> Result<Self, FunctionCallError> {
        let args = checked_input(handler.environment.arguments(NOTEBOOK_EDIT, invocation)?)?;
        let target = FileTarget::resolve(invocation, &args.notebook_path)?;
        let path = target.native_path();
        Ok(Self { args, target, path })
    }

    /// Works out the edit and its patch from the notebook as it is, changing nothing.
    async fn plan(
        &self,
        invocation: &ToolInvocation,
        read_first: ReadFirst,
    ) -> Result<PlannedNotebookEdit, FunctionCallError> {
        let Some(metadata) = self.target.metadata().await? else {
            return Err(rejected(notebook_edit::NOT_FOUND_MESSAGE));
        };
        let current = self.target.read_text().await?;
        if let Some(message) = read_first.refusal(
            invocation,
            &self.target,
            &metadata,
            &current.replace("\r\n", "\n"),
        ) {
            return Err(rejected(message));
        }
        let edited =
            notebook_edit::edit_notebook(&current, &self.args, new_cell_id).map_err(failed)?;
        Ok(PlannedNotebookEdit {
            patch: patch::update_file_patch(&self.path, &current, &edited.content),
            current,
            edited,
        })
    }
}

impl NotebookEditHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let call = NotebookEditCall::parse(self, &invocation)?;
        let _permission = check_permission(
            &invocation,
            NOTEBOOK_EDIT,
            PermissionInput::EditPath(&call.path),
        )
        .await?;
        let PlannedNotebookEdit {
            patch: patch_text,
            current,
            edited,
        } = call.plan(&invocation, ReadFirst::Required).await?;
        if let Some(patch_text) = patch_text {
            apply_patch(&self.apply_patch, &invocation, self.environment, patch_text).await?;
        }
        let NotebookEditCall { args, target, path } = call;
        target.record_written(&invocation).await;

        let tool_response = json!({
            "new_source": args.new_source,
            "cell_id": edited.cell_id,
            "cell_type": edited.cell_type,
            "language": edited.language,
            "edit_mode": edited.edit_mode,
            "error": "",
            "notebook_path": path,
            "original_file": current,
            "updated_file": edited.content,
        });
        Ok(boxed_tool_output(ClaudeToolOutput::new(
            edited.result_text(&args.new_source),
            tool_response,
        )))
    }
}

/// An ID for a new cell, as Claude Code makes one: up to 13 letters and digits.
fn new_cell_id() -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut value = uuid::Uuid::new_v4().as_u128();
    (0..12)
        .map(|_| {
            let digit = DIGITS[(value % 36) as usize];
            value /= 36;
            digit as char
        })
        .collect()
}
