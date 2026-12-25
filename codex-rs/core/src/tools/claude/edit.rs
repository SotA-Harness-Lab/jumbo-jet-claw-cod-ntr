// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Edit`: Claude Code's exact string replacement tool.
//!
//! Delegated: the write, to Codex's `apply_patch` runtime (approval, sandbox, patch events,
//! the turn's diff and the checkpoints for rewinding), which writes the whole file back,
//! each line in the line ending it had and the file in its encoding (UTF-8, or UTF-16 by
//! its byte-order mark), as Claude Code does. Added: Claude Code's parameters, its exact
//! match and uniqueness rules (`codex_claude_compat::tools::edit`), the rule that the file
//! is read first and not changed since, and its messages.

use std::collections::BTreeMap;

use codex_apply_patch::ExactContent;
use codex_claude_compat::tools::EDIT;
use codex_claude_compat::tools::edit;
use codex_claude_compat::tools::edit::EditError;
use codex_claude_compat::tools::edit::TextEncoding;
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
use super::files::apply_exact_patch;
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

/// Offers `Edit` in place of `apply_patch`.
pub(super) fn install(swap: &mut ToolSwap<'_>, environment: EnvironmentSelector) {
    if patch_runtime(swap).is_some() {
        swap.add(EditHandler { environment });
    }
}

struct EditHandler {
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
}

impl ToolExecutor<ToolInvocation> for EditHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(EDIT)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "file_path".to_string(),
                JsonSchema::string(Some(edit::FILE_PATH_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "old_string".to_string(),
                JsonSchema::string(Some(edit::OLD_STRING_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "new_string".to_string(),
                JsonSchema::string(Some(edit::NEW_STRING_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "replace_all".to_string(),
                JsonSchema::boolean(Some(edit::REPLACE_ALL_PARAM_DESCRIPTION.to_string())),
            ),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: EDIT.to_string(),
            description: edit::description(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec![
                    "file_path".to_string(),
                    "old_string".to_string(),
                    "new_string".to_string(),
                ]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for EditHandler {
    /// Takes a `PreToolUse` hook's input only when the tool can read it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started.
    fn with_updated_hook_input(
        &self,
        invocation: &ToolInvocation,
        updated_input: serde_json::Value,
    ) -> Result<ToolPayload, FunctionCallError> {
        super::with_validated_hook_input(
            Some(self.environment),
            invocation,
            updated_input,
            |arguments| edit::EditInput::parse(arguments).map_err(|message| rejected(&message)),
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
            let call = EditCall::parse(self, invocation)?;
            let planned = call.plan(invocation, ReadFirst::Waived).await?;
            match planned.patch {
                Some(patch) => Ok(Some(files::patch_payload(
                    invocation,
                    self.environment,
                    patch,
                ))),
                None => Err(files::nothing_to_patch(EDIT, &call.path)),
            }
        })
    }

    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment.environments_for_input(EDIT, invocation)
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

/// An `Edit` call's input and the file it names.
struct EditCall<'a> {
    args: edit::EditInput,
    replace_all: bool,
    target: FileTarget<'a>,
    /// The file's path as the executor's operating system writes it.
    path: String,
}

/// The file an `Edit` call changes, as it is before the call.
struct CurrentFile {
    bytes: Vec<u8>,
    encoding: TextEncoding,
    /// The content as text.
    raw: String,
    /// The content with `\n` line ends, as the model knows it.
    normalized: String,
}

/// What an `Edit` call does to its file.
struct PlannedEdit {
    /// The patch that makes the edit; `None` when the edit leaves the file as it is.
    patch: Option<String>,
    /// The file's content before the call, as it is and with `\n` line ends; `None` for a
    /// file the call creates.
    current: Option<(String, String)>,
    /// The file's content after the call, with `\n` line ends.
    updated: String,
    /// What the file is to hold: `updated` in the file's line endings and encoding.
    written: ExactContent,
}

impl<'a> EditCall<'a> {
    /// Reads the call and finds its file, changing nothing.
    fn parse(
        handler: &EditHandler,
        invocation: &'a ToolInvocation,
    ) -> Result<Self, FunctionCallError> {
        let arguments = handler.environment.arguments(EDIT, invocation)?;
        let args = edit::EditInput::parse(arguments).map_err(|message| rejected(&message))?;
        let replace_all = args.replace_all.unwrap_or(false);
        if args.old_string == args.new_string {
            return Err(rejected(&EditError::NoChange.message()));
        }
        let target = FileTarget::resolve(invocation, &args.file_path)?;
        let path = target.native_path();
        if !patch::is_patchable_path(&path) {
            return Err(rejected(&format!(
                "Cannot edit '{}': the path has a line break or leading or trailing spaces.",
                args.file_path
            )));
        }
        Ok(Self {
            args,
            replace_all,
            target,
            path,
        })
    }

    /// Works out the edit and its patch from the file as it is, changing nothing.
    async fn plan(
        &self,
        invocation: &ToolInvocation,
        read_first: ReadFirst,
    ) -> Result<PlannedEdit, FunctionCallError> {
        let args = &self.args;
        let current = match self.target.metadata().await? {
            None => None,
            Some(metadata) if metadata.is_directory => {
                return Err(rejected(&edit::directory_message(&args.file_path)));
            }
            Some(metadata) => {
                let bytes = self.target.read_bytes().await?;
                let (raw, encoding) =
                    edit::decode(&bytes).map_err(|reason| failed(reason.message(&self.path)))?;
                let normalized = raw.replace("\r\n", "\n");
                if let Some(message) =
                    read_first.refusal(invocation, &self.target, &metadata, &normalized)
                {
                    return Err(rejected(message));
                }
                Some(CurrentFile {
                    bytes,
                    encoding,
                    raw,
                    normalized,
                })
            }
        };
        // Claude Code edits a notebook's cells with `NotebookEdit` only, once the file exists
        // and the edit is not the creation of an empty one.
        if current.is_some() && !args.old_string.is_empty() && args.file_path.ends_with(".ipynb") {
            return Err(rejected(
                &codex_claude_compat::tools::notebook_edit::use_notebook_edit_message(),
            ));
        }

        let edited = match &current {
            Some(file) => edit::edit_file(
                &file.raw,
                &args.old_string,
                &args.new_string,
                self.replace_all,
            ),
            None => edit::apply_edit(
                /*content*/ None,
                &args.old_string,
                &args.new_string,
                self.replace_all,
            )
            .map(|updated| edit::EditedFile {
                written: updated.clone(),
                updated,
            }),
        };
        let edit::EditedFile { updated, written } = edited.map_err(|error| match error {
            EditError::FileMissing => rejected(&self.target.file_not_found_message()),
            error => rejected(&error.message()),
        })?;
        let (patch, written) = match &current {
            Some(file) => {
                match file.encoding {
                    TextEncoding::Utf8 => (
                        patch::exact_update_file_patch(&self.path, &file.raw, &written),
                        ExactContent::utf8(written),
                    ),
                    // A patch cannot update a file that is not UTF-8: the file is replaced
                    // whole, in its encoding, as an update of what it holds (see `Write`).
                    TextEncoding::Utf16Le => (
                        (written != file.raw).then(|| patch::add_file_patch(&self.path, &written)),
                        ExactContent {
                            bytes: edit::encode(&written, file.encoding),
                            text: written,
                            replaced: None,
                        }
                        .replacing(file.bytes.clone(), file.raw.clone()),
                    ),
                }
            }
            None => (
                Some(patch::add_file_patch(&self.path, &written)),
                ExactContent::utf8(written),
            ),
        };
        Ok(PlannedEdit {
            patch,
            current: current.map(|file| (file.raw, file.normalized)),
            updated,
            written,
        })
    }
}

impl EditHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let call = EditCall::parse(self, &invocation)?;
        let _permission =
            check_permission(&invocation, EDIT, PermissionInput::EditPath(&call.path)).await?;
        let PlannedEdit {
            patch: patch_text,
            current,
            updated,
            written,
        } = call.plan(&invocation, ReadFirst::Required).await?;
        if let Some(patch_text) = patch_text {
            apply_exact_patch(
                &invocation,
                self.environment,
                patch_text,
                &call.path,
                written,
            )
            .await?;
        }
        let EditCall {
            args,
            replace_all,
            target,
            ..
        } = call;
        target.record_written(&invocation).await;
        // As Claude Code's tool does once it has written: the file's language server is told.
        super::lsp::file_edited(&invocation, &args.file_path);

        let tool_response = json!({
            "filePath": args.file_path,
            "oldString": args.old_string,
            "newString": args.new_string,
            "structuredPatch": super::structured_patch::structured_patch(
                current.as_ref().map(|(_, normalized)| normalized.as_str()).unwrap_or_default(),
                &updated,
            ),
            "originalFile": current.map(|(_, normalized)| normalized).unwrap_or_default(),
            "userModified": false,
            "replaceAll": replace_all,
        });
        Ok(boxed_tool_output(ClaudeToolOutput::new(
            edit::success_message(&args.file_path, replace_all),
            tool_response,
        )))
    }
}
