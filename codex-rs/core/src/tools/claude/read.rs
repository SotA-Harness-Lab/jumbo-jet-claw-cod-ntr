// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Read`: Claude Code's file reading tool.
//!
//! Delegated: reading through the executor filesystem under the turn's sandbox, and images
//! to Codex's `view_image` runtime (which checks the model takes images, sanitizes and
//! resizes them, and emits the image event). Added: Claude Code's parameters, its line
//! selection and `N<TAB>line` numbering, its size limits and messages, remembering the read
//! for `Edit` and `Write`, notebooks shown cell by cell, and PDFs shown page by page. In a
//! turn with several environments a call names the one it reads in (`environment`). Kept
//! from `view_image`: `detail`, by which a call asks for an image at its original
//! resolution, offered in the turns in which `view_image` offers it.
//!
//! A PDF is rendered as Claude Code renders one for a model that cannot take PDF documents:
//! each page an image made with poppler's `pdftoppm`, here with the page's text from
//! `pdftotext` beside it, since Codex's models take no PDF document. Without images (a
//! text-only model) the text alone is returned.

use std::sync::Arc;

use codex_claude_compat::tools::READ;
use codex_claude_compat::tools::format_file_size;
use codex_claude_compat::tools::notebook;
use codex_claude_compat::tools::notebook::NotebookPart;
use codex_claude_compat::tools::read;
use codex_protocol::models::DEFAULT_IMAGE_DETAIL;
use codex_protocol::models::FunctionCallOutputContentItem;
use codex_protocol::models::ImageReference;
use codex_protocol::openai_models::InputModality;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use serde_json::json;
use std::collections::BTreeMap;

use super::PermissionInput;
use super::ToolSwap;
use super::check_permission;
use super::delegated;
use super::environment::EnvironmentSelector;
use super::failed;
use super::file_state::ContentDigest;
use super::file_state::FileRecord;
use super::file_state::FileStamp;
use super::file_state::ReadFiles;
use super::files;
use super::files::FileTarget;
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

/// The parameter by which a call asks for an image's resolution, `view_image`'s and `Read`'s.
const DETAIL: &str = "detail";

/// Offers `Read` in place of `view_image`, whose runtime shows image files.
pub(super) fn install(swap: &mut ToolSwap<'_>, environment: EnvironmentSelector) {
    let view_image = swap.take("view_image");
    let detail_offered = view_image
        .as_deref()
        .is_some_and(|view_image| takes_parameter(&view_image.spec(), DETAIL));
    swap.add(ReadHandler {
        view_image,
        detail_offered,
        environment,
    });
}

struct ReadHandler {
    view_image: Option<Arc<dyn CoreToolRuntime>>,
    /// Whether the turn's `view_image` offers `detail`: the model takes images at their
    /// original resolution, and the images of the turn are not all sent that way already
    /// (the unified image budget). `Read` then offers it too.
    detail_offered: bool,
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
}

/// Whether the schema of a function tool has the parameter `name`.
fn takes_parameter(spec: &ToolSpec, name: &str) -> bool {
    match spec {
        ToolSpec::Function(tool) => tool
            .parameters
            .properties
            .as_ref()
            .is_some_and(|properties| properties.contains_key(name)),
        _ => false,
    }
}

/// What a call hands to `view_image` for the image at `path`: `detail` as the call gave it,
/// which the runtime follows where the model takes the original resolution.
fn view_image_arguments(path: &str, detail: Option<read::ImageDetail>) -> serde_json::Value {
    let mut arguments = json!({ "path": path });
    if let Some(detail) = detail {
        arguments[DETAIL] = json!(detail.as_str());
    }
    arguments
}

/// An error of the `view_image` runtime as the model reads it, which called `Read`.
fn image_error(error: FunctionCallError) -> FunctionCallError {
    match error {
        FunctionCallError::RespondToModel(message) => {
            FunctionCallError::RespondToModel(read::image_message(&message))
        }
        other => other,
    }
}

mod pdf;

/// The tokens left in the model's context, nine tenths of it counted, so that the reply
/// still fits; `None` when the model's context window is not known.
async fn available_context_tokens(invocation: &ToolInvocation) -> Option<usize> {
    let window = invocation
        .step_context
        .settings
        .model_info
        .usable_context_window()?;
    let used = invocation.session.get_total_token_usage().await;
    usize::try_from(window.saturating_mul(9) / 10 - used).ok()
}

/// The message for a read past `max_tokens`: Claude Code's for the `usual` limit, or, past
/// it (`allow_large`), one that says how much of the context is left.
pub(crate) fn limit_message(tokens: usize, max_tokens: usize, usual: usize) -> String {
    if max_tokens > usual {
        read::context_limit_message(tokens, max_tokens)
    } else {
        read::token_limit_message_for(tokens, usual)
    }
}

impl ToolExecutor<ToolInvocation> for ReadHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(READ)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "file_path".to_string(),
                JsonSchema::string(Some(read::FILE_PATH_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "offset".to_string(),
                JsonSchema::integer(Some(read::OFFSET_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "limit".to_string(),
                JsonSchema::integer(Some(read::LIMIT_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "pages".to_string(),
                JsonSchema::string(Some(read::pages_param_description())),
            ),
            (
                "allow_large".to_string(),
                JsonSchema::boolean(Some(read::ALLOW_LARGE_PARAM_DESCRIPTION.to_string())),
            ),
        ]);
        if self.detail_offered {
            properties.insert(
                DETAIL.to_string(),
                JsonSchema::string_enum(
                    read::ImageDetail::VALUES
                        .iter()
                        .map(|value| json!(value))
                        .collect(),
                    Some(read::DETAIL_PARAM_DESCRIPTION.to_string()),
                ),
            );
        }
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: READ.to_string(),
            description: read::description(self.view_image.is_some()),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["file_path".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    fn handle<'a>(&'a self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'a>
    where
        ToolInvocation: 'a,
    {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for ReadHandler {
    /// A control tool, as `view_image` is: its calls get the structured tool-call event.
    fn is_builtin_control_tool(&self) -> bool {
        true
    }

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
            |arguments| read::ReadInput::parse(arguments).map_err(|message| rejected(&message)),
        )
    }

    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment.environments_for_input(READ, invocation)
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

impl ReadHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let arguments = self.environment.arguments(READ, &invocation)?;
        let args = read::ReadInput::parse(arguments).map_err(|message| rejected(&message))?;
        // An empty `pages` is taken as left out, as Claude Code takes it.
        let pages = args
            .pages
            .as_deref()
            .filter(|pages| !pages.trim().is_empty())
            .map(read::validate_pages)
            .transpose()
            .map_err(|message| rejected(&message))?;
        let target = FileTarget::resolve(&invocation, &args.file_path)?;
        let _permission = check_permission(
            &invocation,
            READ,
            PermissionInput::ReadPath(&target.native_path()),
        )
        .await?;

        if read::is_image(&args.file_path) {
            let Some(view_image) = &self.view_image else {
                return Err(rejected(read::IMAGES_OFF_MESSAGE));
            };
            if !model_takes_images(&invocation) {
                return Err(failed(read::IMAGES_UNSUPPORTED_MESSAGE));
            }
            let mut arguments = view_image_arguments(&target.native_path(), args.detail);
            self.environment.pass_on(&invocation, &mut arguments);
            let arguments = arguments.to_string();
            return view_image
                .handle(delegated(&invocation, ToolPayload::Function { arguments }))
                .await
                .map_err(image_error);
        }
        if read::is_pdf(&args.file_path) {
            return pdf::read(&invocation, &target, &args.file_path, pages).await;
        }
        if let Some(extension) = read::binary_extension(&args.file_path) {
            return Err(rejected(&read::binary_message(&extension)));
        }

        let Some(metadata) = target.metadata().await? else {
            return Err(failed(target.file_not_found_message()));
        };
        if metadata.is_directory {
            return Err(rejected(&read::directory_message(&args.file_path)));
        }
        if !metadata.is_file {
            return Err(rejected(&read::not_a_regular_file_message(&args.file_path)));
        }
        // A notebook's limit applies to its cells as shown, not to the file.
        if read::is_notebook(&args.file_path) {
            let bytes = target.read_bytes().await?;
            let text = String::from_utf8_lossy(&bytes);
            return read_notebook(&invocation, &target, &args.file_path, &text);
        }
        // The usual limit, which Claude Code's environment may move; `allow_large` lifts it up
        // to what is left of the model's context.
        let usual = read::max_tokens_from_env(&crate::claude_env::claude_env_lookup(
            &invocation.turn.config,
        ));
        let max_tokens = if args.allow_large {
            available_context_tokens(&invocation)
                .await
                .map_or(usual, |available| available.max(usual))
        } else {
            usual
        };
        if args.limit.is_none() && metadata.size > read::MAX_SIZE_BYTES && !args.allow_large {
            return Err(failed(read::too_large_message(metadata.size)));
        }
        // A file too large to read whole is read in chunks, keeping only the lines asked for.
        // A read of every line remembers the content, so that a later change of the
        // modification time alone does not count as a change.
        let (slice, digest) = if metadata.size > read::MAX_SIZE_BYTES {
            (
                target
                    .read_lines(args.offset, args.limit, max_tokens, usual)
                    .await?,
                None,
            )
        } else {
            let bytes = target.read_bytes().await?;
            let text = String::from_utf8_lossy(&bytes);
            let slice = read::slice_text(&text, args.offset, args.limit);
            let whole = slice.start_line == 1 && slice.num_lines == slice.total_lines;
            (slice, whole.then(|| ContentDigest::of(&text)))
        };
        if read::exceeds_tokens(&slice.content, max_tokens) {
            return Err(failed(limit_message(
                read::estimated_tokens(&slice.content),
                max_tokens,
                usual,
            )));
        }

        let record = match digest {
            Some(digest) => FileRecord::Whole(digest),
            None => FileRecord::Part(FileStamp::of(&metadata)),
        };
        let partial_read = match &record {
            FileRecord::Part(stamp) => Some(*stamp),
            FileRecord::Whole(_) => None,
        };
        ReadFiles::of(&invocation.session).insert(target.key(), record);

        let tool_response = json!({
            "type": "text",
            "file": {
                "filePath": args.file_path,
                "content": slice.content,
                "numLines": slice.num_lines,
                "startLine": slice.start_line,
                "totalLines": slice.total_lines,
            }
        });
        let output = ClaudeToolOutput::new(read::render(&slice), tool_response);
        Ok(boxed_tool_output(match partial_read {
            Some(stamp) => output.with_partial_read(stamp.modified_at_ms, stamp.size),
            None => output,
        }))
    }
}

/// Whether the session's model takes images.
fn model_takes_images(invocation: &ToolInvocation) -> bool {
    invocation
        .step_context
        .settings
        .model_info
        .input_modalities
        .contains(&InputModality::Image)
}

fn image_item(media_type: &str, base64: &str) -> FunctionCallOutputContentItem {
    FunctionCallOutputContentItem::InputImage {
        image: ImageReference::Inline {
            image_url: format!("data:{media_type};base64,{base64}"),
        },
        detail: Some(DEFAULT_IMAGE_DETAIL),
    }
}

/// A notebook, cell by cell, as Claude Code reads one.
fn read_notebook(
    invocation: &ToolInvocation,
    target: &FileTarget<'_>,
    file_path: &str,
    text: &str,
) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
    let cells = notebook::read_cells(text).map_err(failed)?;
    let cells_json = serde_json::to_string(&cells).unwrap_or_default();
    if cells_json.len() as u64 > read::MAX_SIZE_BYTES {
        return Err(failed(notebook::too_large_message(
            &format_file_size(cells_json.len() as u64),
            &format_file_size(read::MAX_SIZE_BYTES),
            file_path,
        )));
    }
    if read::exceeds_token_limit(&cells_json) {
        return Err(failed(read::token_limit_message(read::estimated_tokens(
            &cells_json,
        ))));
    }
    ReadFiles::of(&invocation.session)
        .insert(target.key(), FileRecord::Whole(ContentDigest::of(text)));

    let images = model_takes_images(invocation);
    let parts = notebook::render(&cells);
    let mut log_text = String::new();
    let mut content = Vec::new();
    for part in parts {
        match part {
            NotebookPart::Text(text) => {
                log_text.push_str(&text);
                content.push(FunctionCallOutputContentItem::InputText { text });
            }
            NotebookPart::Image(image) if images => {
                log_text.push_str("\n[image]");
                content.push(image_item(&image.media_type, &image.image_data));
            }
            NotebookPart::Image(_) => {}
        }
    }
    let tool_response = json!({
        "type": "notebook",
        "file": { "filePath": file_path, "cells": cells },
    });
    Ok(boxed_tool_output(ClaudeToolOutput::with_content(
        log_text,
        content,
        tool_response,
    )))
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
