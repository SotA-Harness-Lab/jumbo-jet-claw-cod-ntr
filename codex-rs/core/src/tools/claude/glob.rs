// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Glob`: Claude Code's file search tool.
//!
//! Delegated: listing the files, a ripgrep command (`rg --files`, which matches the glob
//! and sorts by modification time) run through Codex's `exec_command` runtime (sandbox,
//! approval, execution policy, command events), and checking the directory through the
//! executor filesystem. Added: Claude Code's parameters, the split of an absolute pattern,
//! the 100-file limit, shortened paths and its result text.

use std::collections::BTreeMap;
use std::time::Instant;

use codex_claude_compat::tools::GLOB;
use codex_claude_compat::tools::glob;
use codex_claude_compat::tools::ripgrep::note_timeout;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;

use super::OFFERED_TOOLS;
use super::PermissionInput;
use super::ToolSwap;
use super::check_permission;
use super::environment::EnvironmentSelector;
use super::files::FileTarget;
use super::output::ClaudeToolOutput;
use super::permissions::read_deny_args;
use super::rejected;
use super::ripgrep::Ripgrep;
use crate::function_tool::FunctionCallError;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;

/// Offers `Glob` where commands can run, that is where `Bash` is offered. It replaces no
/// Codex tool.
pub(super) fn install(swap: &mut ToolSwap<'_>, environment: EnvironmentSelector) {
    if swap.offers(codex_claude_compat::tools::BASH) {
        swap.add(GlobHandler {
            ripgrep: Ripgrep::new(environment),
            environment,
        });
    }
}

struct GlobHandler {
    ripgrep: Ripgrep,
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
}

impl ToolExecutor<ToolInvocation> for GlobHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(GLOB)
    }

    fn spec(&self) -> ToolSpec {
        let mut properties = BTreeMap::from([
            (
                "pattern".to_string(),
                JsonSchema::string(Some(glob::PATTERN_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "path".to_string(),
                JsonSchema::string(Some(glob::PATH_PARAM_DESCRIPTION.to_string())),
            ),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: GLOB.to_string(),
            description: glob::description(OFFERED_TOOLS),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["pattern".to_string()]),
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

impl CoreToolRuntime for GlobHandler {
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
            |arguments| glob::GlobInput::parse(arguments).map_err(|message| rejected(&message)),
        )
    }

    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment.environments_for_input(GLOB, invocation)
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl GlobHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let start = Instant::now();
        let arguments = self.environment.arguments(GLOB, &invocation)?;
        let input = glob::GlobInput::parse(arguments).map_err(|message| rejected(&message))?;
        if let Some(path) = &input.path {
            let directory = FileTarget::resolve(&invocation, path)?;
            match directory.metadata().await? {
                None => {
                    return Err(rejected(&codex_claude_compat::tools::with_suggestion(
                        glob::directory_not_found_message(path, &directory.cwd_display()),
                        directory.not_found_suggestion(/*similar_name*/ false),
                    )));
                }
                Some(metadata) if !metadata.is_directory => {
                    return Err(rejected(&glob::not_a_directory_message(path)));
                }
                Some(_) => {}
            }
        }

        // An absolute pattern names its own directory, as in Claude Code.
        let (directory, pattern) = match glob::split_absolute_pattern(&input.pattern) {
            Some((directory, pattern)) => (Some(directory), pattern),
            None => (input.path.clone(), input.pattern.clone()),
        };
        let target = FileTarget::resolve(&invocation, directory.as_deref().unwrap_or_default())?;
        let _permission = check_permission(
            &invocation,
            GLOB,
            PermissionInput::ReadPath(&target.native_path()),
        )
        .await?;
        // Files a `Read` deny rule covers are left out, as Claude Code leaves them out; the
        // search then runs in its directory, which the exclusions are relative to.
        let search_dir = target.native_path();
        let exclusions = read_deny_args(&invocation, &search_dir);
        let mut args = glob::rg_args(&pattern);
        args.extend(exclusions.iter().cloned());
        let (paths, timed_out) = self
            .ripgrep
            .run(
                &invocation,
                target.environment,
                &args,
                &search_dir,
                (!exclusions.is_empty()).then_some(search_dir.as_str()),
            )
            .await?;
        let duration_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        let mut result = glob::format_result(paths, &target.cwd_display(), duration_ms);
        note_timeout(&mut result.text, timed_out);
        Ok(boxed_tool_output(ClaudeToolOutput::new(
            result.text,
            result.tool_response,
        )))
    }
}
