// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Write`: Claude Code's file writing tool.
//!
//! Delegated: the write itself, to Codex's `apply_patch` runtime (approval, sandbox, patch
//! events, the turn's diff and the checkpoints for rewinding), which writes the content as
//! given: its line endings, a last line without a line break, and UTF-16 for a file that is
//! UTF-16 with a byte-order mark. Added: Claude Code's parameters, the rule that an existing
//! file is read first and not changed since, and its messages.

use std::collections::BTreeMap;
use std::sync::Arc;

use codex_apply_patch::ExactContent;
use codex_claude_compat::tools::WRITE;
use codex_claude_compat::tools::patch;
use codex_claude_compat::tools::read;
use codex_claude_compat::tools::write;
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
use super::files;
use super::files::FileTarget;
use super::files::ReadFirst;
use super::files::apply_exact_patch;
use super::output::ClaudeToolOutput;
use super::rejected;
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

/// Offers `Write` in place of `apply_patch`.
pub(super) fn install(swap: &mut ToolSwap<'_>, environment: EnvironmentSelector) {
    if patch_runtime(swap).is_some() {
        swap.add(WriteHandler { environment });
    }
}

/// Codex's `apply_patch` runtime, taken from the registry; when the model's catalog does not
/// offer `apply_patch`, a runtime of its own, unless the tool policy forbids patches.
pub(super) fn patch_runtime(swap: &mut ToolSwap<'_>) -> Option<Arc<dyn CoreToolRuntime>> {
    swap.take("apply_patch").or_else(|| {
        swap.allows("apply_patch").then(|| {
            Arc::new(crate::tools::handlers::ApplyPatchHandler::default())
                as Arc<dyn CoreToolRuntime>
        })
    })
}

struct WriteHandler {
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
}

impl ToolExecutor<ToolInvocation> for WriteHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(WRITE)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "file_path".to_string(),
                JsonSchema::string(Some(write::FILE_PATH_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "content".to_string(),
                JsonSchema::string(Some(write::CONTENT_PARAM_DESCRIPTION.to_string())),
            ),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: WRITE.to_string(),
            description: write::description(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["file_path".to_string(), "content".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for WriteHandler {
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
            |arguments| write::WriteInput::parse(arguments).map_err(|message| rejected(&message)),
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
            let call = WriteCall::parse(self, invocation)?;
            let planned = call.plan(invocation, ReadFirst::Waived).await?;
            match planned.patch {
                Some(patch) => Ok(Some(files::patch_payload(
                    invocation,
                    self.environment,
                    patch,
                ))),
                None => Err(files::nothing_to_patch(WRITE, &call.path)),
            }
        })
    }

    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment.environments_for_input(WRITE, invocation)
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

/// A `Write` call's input and the file it names.
struct WriteCall<'a> {
    args: write::WriteInput,
    target: FileTarget<'a>,
    /// The file's path as the executor's operating system writes it.
    path: String,
}

/// What a `Write` call does to its file.
struct PlannedWrite {
    /// The patch that writes the content; `None` when the file has it already.
    patch: Option<String>,
    /// What the file is to hold.
    written: ExactContent,
    /// The file's content before the call, as `Read` shows it; `None` for a file the call
    /// creates.
    original: Option<String>,
}

impl<'a> WriteCall<'a> {
    /// Reads the call and finds its file, changing nothing.
    fn parse(
        handler: &WriteHandler,
        invocation: &'a ToolInvocation,
    ) -> Result<Self, FunctionCallError> {
        let arguments = handler.environment.arguments(WRITE, invocation)?;
        let args = write::WriteInput::parse(arguments).map_err(|message| rejected(&message))?;
        let target = FileTarget::resolve(invocation, &args.file_path)?;
        let path = target.native_path();
        if !patch::is_patchable_path(&path) {
            return Err(rejected(&format!(
                "Cannot write to '{}': the path has a line break or leading or trailing spaces.",
                args.file_path
            )));
        }
        Ok(Self { args, target, path })
    }

    /// Works out the patch from the file as it is, changing nothing.
    async fn plan(
        &self,
        invocation: &ToolInvocation,
        read_first: ReadFirst,
    ) -> Result<PlannedWrite, FunctionCallError> {
        let content = &self.args.content;
        match self.target.metadata().await? {
            None => Ok(PlannedWrite {
                patch: Some(patch::add_file_patch(&self.path, content)),
                written: ExactContent::utf8(content.clone()),
                original: None,
            }),
            Some(metadata) if metadata.is_directory => {
                Err(rejected(&write::directory_message(&self.args.file_path)))
            }
            Some(metadata) => {
                let bytes = self.target.read_bytes().await?;
                // A file that is not UTF-8 is known as `Read` shows it.
                let current = read::decode_text(&bytes).into_owned();
                if let Some(message) = read_first.refusal(
                    invocation,
                    &self.target,
                    &metadata,
                    &current.replace("\r\n", "\n"),
                ) {
                    return Err(rejected(message));
                }
                let written = ExactContent {
                    bytes: write::encoded_content(Some(&bytes), content),
                    text: content.clone(),
                    replaced: None,
                };
                let (patch, written) = match std::str::from_utf8(&bytes) {
                    Ok(text) => (
                        patch::exact_update_file_patch(&self.path, text, content),
                        written,
                    ),
                    // A patch cannot update a file that is not UTF-8 (a UTF-16 one among
                    // them): it is replaced whole, by a patch that adds it, and what the
                    // content replaces makes the change an update of the file all the same,
                    // in the approval, the patch events and the summary.
                    Err(_) => (
                        (written.bytes != bytes)
                            .then(|| patch::add_file_patch(&self.path, content)),
                        written.replacing(bytes, current.clone()),
                    ),
                };
                Ok(PlannedWrite {
                    patch,
                    written,
                    original: Some(current),
                })
            }
        }
    }
}

impl WriteHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let call = WriteCall::parse(self, &invocation)?;
        let _permission =
            check_permission(&invocation, WRITE, PermissionInput::EditPath(&call.path)).await?;
        let PlannedWrite {
            patch: patch_text,
            written,
            original,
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
        let WriteCall { args, target, .. } = call;
        target.record_written(&invocation).await;
        // As Claude Code's tool does once it has written: the file's language server is told.
        super::lsp::file_edited(&invocation, &args.file_path);

        let (text, kind) = match &original {
            None => (write::created_message(&args.file_path), "create"),
            Some(_) => (write::updated_message(&args.file_path), "update"),
        };
        let tool_response = json!({
            "type": kind,
            "filePath": args.file_path,
            "content": args.content,
            // A new file has no hunks, as in Claude Code.
            "structuredPatch": match &original {
                Some(original) => super::structured_patch::structured_patch(original, &args.content),
                None => serde_json::json!([]),
            },
            "originalFile": original,
        });
        Ok(boxed_tool_output(ClaudeToolOutput::new(
            text,
            tool_response,
        )))
    }
}
