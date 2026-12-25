// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! File access shared by the Claude file tools. Reading goes through the turn
//! environment's executor filesystem under the turn's sandbox, as Codex's own tools read;
//! writing goes through Codex's `apply_patch` runtime, which `Write` and `Edit` have write
//! each file's bytes exactly as they give them.

use std::io;
use std::sync::Arc;

use codex_apply_patch::ExactContent;
use codex_claude_compat::tools::read;
use codex_exec_server::ExecutorFileSystem;
use codex_exec_server::FileMetadata;
use codex_exec_server::FileSystemSandboxContext;
use codex_exec_server::GetMetadataOptions;
use codex_exec_server::ReadFileOptions;
use codex_utils_path_uri::PathUri;
use futures::StreamExt;
use serde_json::Value;

use super::delegated;
use super::environment::EnvironmentSelector;
use super::failed;
use super::file_state::ContentDigest;
use super::file_state::FileRecord;
use super::file_state::FileStamp;
use super::file_state::ReadFiles;
use super::file_state::write_refusal;
use crate::function_tool::FunctionCallError;
use crate::session::turn_context::TurnEnvironment;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::handlers::selected_executor;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::PostToolUsePayload;
use crate::tools::registry::PreToolUsePayload;
use crate::tools::registry::function_post_tool_use_payload;
use crate::tools::registry::function_pre_tool_use_payload;

/// A file a Claude tool works on, in the environment the call runs in.
pub(crate) struct FileTarget<'a> {
    pub(crate) environment: &'a TurnEnvironment,
    pub(crate) uri: PathUri,
    /// The directory a relative path resolves against.
    cwd: PathUri,
    fs: Arc<dyn ExecutorFileSystem>,
    sandbox: FileSystemSandboxContext,
}

impl<'a> FileTarget<'a> {
    /// Resolves `file_path` (absolute, or relative to the working directory, as Claude Code
    /// expands it: where `Bash`'s `cd` left the session) in the call's environment.
    pub(crate) fn resolve(
        invocation: &'a ToolInvocation,
        file_path: &str,
    ) -> Result<Self, FunctionCallError> {
        let environment = selected_executor(
            &invocation.environments,
            &invocation.step_context.environments,
        )?;
        let cwd = super::shell_cwd::working_directory(invocation, environment);
        let uri = cwd.join(file_path).map_err(|err| {
            failed(format!(
                "unable to resolve `{file_path}` against the working directory `{cwd}`: {err}"
            ))
        })?;
        Ok(Self {
            environment,
            uri,
            cwd,
            fs: environment.environment().get_filesystem(),
            sandbox: environment.sandbox_context(/*additional_permissions*/ None),
        })
    }

    /// Key of the file in the session's [`ReadFiles`]: the file in its environment, so that
    /// a file read in one environment is not taken as read in another.
    pub(crate) fn key(&self) -> String {
        super::file_state::key(&self.environment.selection.environment_id, &self.uri)
    }

    /// The path as the executor's operating system writes it.
    pub(crate) fn native_path(&self) -> String {
        self.uri.inferred_native_path_string()
    }

    /// The working directory, for Claude Code's "file does not exist" message.
    pub(crate) fn cwd_display(&self) -> String {
        self.cwd.inferred_native_path_string()
    }

    /// Claude Code's suggestion for this path, which does not exist
    /// ([`codex_claude_compat::tools::path_suggestion`]); on the local executor only.
    pub(crate) fn not_found_suggestion(&self, similar_name: bool) -> Option<String> {
        if self.environment.environment().is_remote() {
            return None;
        }
        let requested = self.uri.to_abs_path().ok()?;
        let cwd = self.cwd.to_abs_path().ok()?;
        codex_claude_compat::tools::path_suggestion(
            requested.as_path(),
            cwd.as_path(),
            similar_name,
        )
    }

    /// Claude Code's message for a file that does not exist, with its suggestion.
    pub(crate) fn file_not_found_message(&self) -> String {
        codex_claude_compat::tools::with_suggestion(
            codex_claude_compat::tools::file_not_found_message(&self.cwd_display()),
            self.not_found_suggestion(/*similar_name*/ true),
        )
    }

    /// The modification time of each of `paths` (resolved as this target's path is), in
    /// milliseconds; 0 for one that cannot be read, as Claude Code sorts a file it cannot stat.
    pub(crate) async fn modified_times(&self, paths: &[String]) -> Vec<i64> {
        let times = paths.iter().map(|path| async move {
            let Ok(uri) = self.cwd.join(path) else {
                return 0;
            };
            self.fs
                .get_metadata(&uri, GetMetadataOptions::default(), Some(&self.sandbox))
                .await
                .map_or(0, |metadata| metadata.modified_at_ms)
        });
        futures::future::join_all(times).await
    }

    /// The file's metadata, `None` when it does not exist.
    pub(crate) async fn metadata(&self) -> Result<Option<FileMetadata>, FunctionCallError> {
        match self
            .fs
            .get_metadata(
                &self.uri,
                GetMetadataOptions::default(),
                Some(&self.sandbox),
            )
            .await
        {
            Ok(metadata) => Ok(Some(metadata)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(failed(format!(
                "unable to access {}: {err}",
                self.native_path()
            ))),
        }
    }

    pub(crate) async fn read_bytes(&self) -> Result<Vec<u8>, FunctionCallError> {
        self.fs
            .read_file(&self.uri, ReadFileOptions::default(), Some(&self.sandbox))
            .await
            .map_err(|err| failed(format!("unable to read {}: {err}", self.native_path())))
    }

    /// Selects lines of the file as [`read::slice_text`] does, reading it in chunks so that
    /// only the selected lines are held, as Claude Code reads a range of a large file.
    pub(crate) async fn read_lines(
        &self,
        offset: Option<usize>,
        limit: Option<usize>,
        max_tokens: usize,
        usual: usize,
    ) -> Result<read::TextSlice, FunctionCallError> {
        let unreadable =
            |err: io::Error| failed(format!("unable to read {}: {err}", self.native_path()));
        let mut stream = self
            .fs
            .read_file_stream(&self.uri, Some(&self.sandbox))
            .await
            .map_err(unreadable)?;
        let mut slicer = read::LineSlicer::new(offset, limit).with_max_tokens(max_tokens);
        // A file that starts with UTF-16's byte-order mark is read as UTF-16, as Claude Code
        // reads it.
        let mut utf16: Option<read::Utf16LeDecoder> = None;
        let mut first = true;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(unreadable)?;
            if first {
                first = false;
                if read::Utf16LeDecoder::applies_to(&chunk) {
                    utf16 = Some(read::Utf16LeDecoder::default());
                }
            }
            match utf16.as_mut() {
                Some(decoder) => slicer.push(&decoder.push(&chunk)),
                None => slicer.push(&chunk),
            }
            if slicer.too_long() {
                break;
            }
        }
        if let Some(decoder) = utf16.as_mut() {
            slicer.push(&decoder.finish());
        }
        slicer.finish().map_err(|bytes| {
            failed(super::read::limit_message(
                bytes.div_ceil(4),
                max_tokens,
                usual,
            ))
        })
    }

    /// The file as text; a file that is not UTF-8 cannot be edited.
    pub(crate) async fn read_text(&self) -> Result<String, FunctionCallError> {
        String::from_utf8(self.read_bytes().await?).map_err(|_| {
            failed(format!(
                "{} is not a UTF-8 text file and cannot be edited.",
                self.native_path()
            ))
        })
    }

    /// Remembers the file as the session now knows it, after a write: its whole content.
    pub(crate) async fn record_written(&self, invocation: &ToolInvocation) {
        let Ok(Some(metadata)) = self.metadata().await else {
            return;
        };
        // Known as `Read` shows it, a file that is not UTF-8 too.
        let record = match self.read_bytes().await {
            Ok(bytes) => FileRecord::Whole(ContentDigest::of(&read::decode_text(&bytes))),
            Err(_) => FileRecord::Part(FileStamp::of(&metadata)),
        };
        ReadFiles::of(&invocation.session).insert(self.key(), record);
    }
}

/// The `PreToolUse` payload of `Read`, `Write` or `Edit`: Claude Code's input, with
/// `file_path` made absolute as Claude Code gives it to hooks. A hook may answer with either
/// form in `updatedInput`.
pub(crate) fn pre_tool_use_payload(invocation: &ToolInvocation) -> Option<PreToolUsePayload> {
    let mut payload = function_pre_tool_use_payload(invocation)?;
    absolute_file_path(invocation, &mut payload.tool_input);
    Some(payload)
}

/// The `PostToolUse` payload of `Read`, `Write` or `Edit`, with `file_path` made absolute.
pub(crate) fn post_tool_use_payload(
    invocation: &ToolInvocation,
    result: &dyn ToolOutput,
) -> Option<PostToolUsePayload> {
    let mut payload = function_post_tool_use_payload(invocation, result)?;
    absolute_file_path(invocation, &mut payload.tool_input);
    Some(payload)
}

/// Replaces a relative `file_path` of a hook's input by the path the tool works on.
fn absolute_file_path(invocation: &ToolInvocation, tool_input: &mut Value) {
    let Some(file_path) = tool_input.get("file_path").and_then(Value::as_str) else {
        return;
    };
    let Ok(target) = FileTarget::resolve(invocation, file_path) else {
        return;
    };
    tool_input["file_path"] = Value::String(target.native_path());
}

/// Whether a write of an existing file holds to Claude Code's rule that the session read
/// the file and the file has not changed since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadFirst {
    /// A call the model makes.
    Required,
    /// A call whose patch is worked out for review and not applied
    /// (`CoreToolRuntime::delegated_payload`). The rule is about what the session knew when
    /// the model made the call; the session that prepares a recorded call may never have
    /// read the file, or has since recorded the file as that very call left it, so what it
    /// knows says nothing about the call.
    Waived,
}

impl ReadFirst {
    /// Why a write of the existing file `target` is refused, if it is; `metadata` and
    /// `content` (with `\n` line ends) are the file's now.
    pub(crate) fn refusal(
        self,
        invocation: &ToolInvocation,
        target: &FileTarget<'_>,
        metadata: &FileMetadata,
        content: &str,
    ) -> Option<&'static str> {
        match self {
            Self::Required => {
                let record = ReadFiles::of(&invocation.session).get(&target.key());
                write_refusal(record.as_ref(), FileStamp::of(metadata), content)
            }
            Self::Waived => None,
        }
    }
}

/// What a file tool hands Codex's `apply_patch` runtime for `patch`. In a turn with several
/// environments the patch names the call's.
pub(crate) fn patch_payload(
    invocation: &ToolInvocation,
    environment: EnvironmentSelector,
    patch: String,
) -> ToolPayload {
    ToolPayload::Custom {
        input: patch_input(invocation, environment, patch),
    }
}

/// `patch` as a file tool hands it to Codex's `apply_patch` runtime: naming the call's
/// environment in a turn with several.
fn patch_input(
    invocation: &ToolInvocation,
    environment: EnvironmentSelector,
    patch: String,
) -> String {
    match environment.delegated_id(invocation) {
        Some(environment_id) => {
            codex_claude_compat::tools::patch::in_environment(&patch, environment_id)
        }
        None => patch,
    }
}

/// What a file tool answers a request for its patch when the call would leave `path` as it
/// is: there is no patch to prepare.
pub(crate) fn nothing_to_patch(tool: &str, path: &str) -> FunctionCallError {
    failed(format!(
        "{tool} would leave {path} as it is: the call has no change to review"
    ))
}

/// Applies `patch` through Codex's `apply_patch` runtime, under the model's call: the patch
/// is approved, sandboxed, shown and tracked as any `apply_patch` call.
pub(crate) async fn apply_patch(
    apply_patch: &Arc<dyn CoreToolRuntime>,
    invocation: &ToolInvocation,
    environment: EnvironmentSelector,
    patch: String,
) -> Result<(), FunctionCallError> {
    apply_patch
        .handle(delegated(
            invocation,
            patch_payload(invocation, environment, patch),
        ))
        .await
        .map(|_| ())
}

/// Applies `patch`, a patch of the file at `path` (as the patch names it), as
/// [`apply_patch`] does, writing the file with `content` exactly: the patch says what the
/// approval and the turn's diff show, and has to apply to the file as it is, while the file
/// gets `content` with its line endings, its last line break or the lack of one, and its
/// encoding.
pub(crate) async fn apply_exact_patch(
    invocation: &ToolInvocation,
    environment: EnvironmentSelector,
    patch: String,
    path: &str,
    content: ExactContent,
) -> Result<(), FunctionCallError> {
    let input = patch_input(invocation, environment, patch);
    let call = delegated(
        invocation,
        ToolPayload::Custom {
            input: input.clone(),
        },
    );
    crate::tools::handlers::apply_patch::apply_patch_with_exact_contents(
        call,
        &input,
        vec![(path.to_string(), content)],
    )
    .await
}
