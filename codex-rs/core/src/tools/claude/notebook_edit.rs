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
use serde_json::Value;
use serde_json::json;

use super::PermissionInput;
use super::ToolSwap;
use super::check_permission;
use super::failed;
use super::file_state::FileStamp;
use super::file_state::ReadFiles;
use super::file_state::write_refusal;
use super::files;
use super::files::FileTarget;
use super::files::apply_patch;
use super::output::ClaudeToolOutput;
use super::parse_claude_arguments;
use super::rejected;
use super::write::patch_runtime;
use crate::function_tool::FunctionCallError;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::PostToolUsePayload;
use crate::tools::registry::PreToolUsePayload;
use crate::tools::registry::ToolExecutor;

/// Offers `NotebookEdit`, over the same patch runtime as `Write` and `Edit`.
pub(super) fn install(swap: &mut ToolSwap<'_>) {
    if let Some(apply_patch) = patch_runtime(swap) {
        swap.add(NotebookEditHandler { apply_patch });
    }
}

struct NotebookEditHandler {
    apply_patch: Arc<dyn CoreToolRuntime>,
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
        let properties = BTreeMap::from([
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

impl NotebookEditHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let arguments: Value = parse_claude_arguments(NOTEBOOK_EDIT, &invocation)?;
        let args = notebook_edit::NotebookEditInput::parse(arguments)
            .map_err(|message| rejected(&message))?;
        args.validate().map_err(|message| rejected(&message))?;
        let target = FileTarget::resolve(&invocation, &args.notebook_path)?;
        let path = target.native_path();
        let _permission =
            check_permission(&invocation, NOTEBOOK_EDIT, PermissionInput::EditPath(&path)).await?;

        let Some(metadata) = target.metadata().await? else {
            return Err(rejected(notebook_edit::NOT_FOUND_MESSAGE));
        };
        let current = target.read_text().await?;
        let record = ReadFiles::of(&invocation.session).get(&target.key());
        if let Some(message) = write_refusal(
            record.as_ref(),
            FileStamp::of(&metadata),
            &current.replace("\r\n", "\n"),
        ) {
            return Err(rejected(message));
        }
        let edited = notebook_edit::edit_notebook(&current, &args, new_cell_id).map_err(failed)?;
        if let Some(patch_text) = patch::update_file_patch(&path, &current, &edited.content) {
            apply_patch(&self.apply_patch, &invocation, patch_text).await?;
        }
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
