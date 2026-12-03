// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Grep`: Claude Code's content search tool.
//!
//! Delegated: the search, a ripgrep command run through Codex's `exec_command` runtime
//! (sandbox, approval, execution policy, command events), and reading the path through the
//! executor filesystem. Added: Claude Code's parameters, the ripgrep arguments it builds,
//! `head_limit` and `offset`, shortened paths and its result text.

use std::collections::BTreeMap;

use codex_claude_compat::tools::GREP;
use codex_claude_compat::tools::grep;
use codex_claude_compat::tools::ripgrep::note_timeout;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use serde_json::Value;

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

/// Offers `Grep` where commands can run, that is where `Bash` is offered. It replaces no
/// Codex tool.
pub(super) fn install(swap: &mut ToolSwap<'_>, environment: EnvironmentSelector) {
    if swap.offers(codex_claude_compat::tools::BASH) {
        swap.add(GrepHandler {
            ripgrep: Ripgrep::new(environment),
            environment,
        });
    }
}

struct GrepHandler {
    ripgrep: Ripgrep,
    /// Whether a call may name its environment.
    environment: EnvironmentSelector,
}

impl ToolExecutor<ToolInvocation> for GrepHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(GREP)
    }

    fn spec(&self) -> ToolSpec {
        let string = |description: &str| JsonSchema::string(Some(description.to_string()));
        let number = |description: &str| JsonSchema::number(Some(description.to_string()));
        let boolean = |description: &str| JsonSchema::boolean(Some(description.to_string()));
        let mut properties = BTreeMap::from([
            (
                "pattern".to_string(),
                string(grep::PATTERN_PARAM_DESCRIPTION),
            ),
            ("path".to_string(), string(grep::PATH_PARAM_DESCRIPTION)),
            ("glob".to_string(), string(grep::GLOB_PARAM_DESCRIPTION)),
            (
                "output_mode".to_string(),
                JsonSchema::string_enum(
                    grep::OUTPUT_MODES
                        .iter()
                        .map(|mode| Value::String((*mode).to_string()))
                        .collect(),
                    Some(grep::OUTPUT_MODE_PARAM_DESCRIPTION.to_string()),
                ),
            ),
            ("-B".to_string(), number(grep::BEFORE_PARAM_DESCRIPTION)),
            ("-A".to_string(), number(grep::AFTER_PARAM_DESCRIPTION)),
            ("-C".to_string(), number(grep::C_PARAM_DESCRIPTION)),
            (
                "context".to_string(),
                number(grep::CONTEXT_PARAM_DESCRIPTION),
            ),
            (
                "-n".to_string(),
                boolean(grep::LINE_NUMBERS_PARAM_DESCRIPTION),
            ),
            (
                "-i".to_string(),
                boolean(grep::CASE_INSENSITIVE_PARAM_DESCRIPTION),
            ),
            ("type".to_string(), string(grep::TYPE_PARAM_DESCRIPTION)),
            (
                "head_limit".to_string(),
                number(grep::HEAD_LIMIT_PARAM_DESCRIPTION),
            ),
            ("offset".to_string(), number(grep::OFFSET_PARAM_DESCRIPTION)),
            (
                "multiline".to_string(),
                boolean(grep::MULTILINE_PARAM_DESCRIPTION),
            ),
        ]);
        self.environment.add_parameter(&mut properties);
        ToolSpec::Function(ResponsesApiTool {
            name: GREP.to_string(),
            description: grep::description(OFFERED_TOOLS),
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

impl CoreToolRuntime for GrepHandler {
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
            |arguments| grep::GrepInput::parse(arguments).map_err(|message| rejected(&message)),
        )
    }

    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        self.environment.environments_for_input(GREP, invocation)
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl GrepHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let arguments = self.environment.arguments(GREP, &invocation)?;
        let input = grep::GrepInput::parse(arguments).map_err(|message| rejected(&message))?;
        let target = FileTarget::resolve(&invocation, input.path.as_deref().unwrap_or_default())?;
        if let Some(path) = &input.path
            && target.metadata().await?.is_none()
        {
            return Err(rejected(&codex_claude_compat::tools::with_suggestion(
                grep::path_not_found_message(path, &target.cwd_display()),
                target.not_found_suggestion(/*similar_name*/ false),
            )));
        }

        let _permission = check_permission(
            &invocation,
            GREP,
            PermissionInput::ReadPath(&target.native_path()),
        )
        .await?;
        // Files a `Read` deny rule covers are left out, as Claude Code leaves them out; the
        // search then runs in the directory searched (the file's own for a file), which the
        // exclusions are relative to.
        let search_dir = match target.metadata().await {
            Ok(Some(metadata)) if !metadata.is_directory => target
                .uri
                .parent()
                .map(|parent| parent.inferred_native_path_string())
                .unwrap_or_else(|| target.native_path()),
            _ => target.native_path(),
        };
        let exclusions = read_deny_args(&invocation, &search_dir);
        let mut args = grep::rg_args(&input);
        args.extend(exclusions.iter().cloned());
        let (lines, timed_out) = self
            .ripgrep
            .run(
                &invocation,
                target.environment,
                &args,
                &target.native_path(),
                (!exclusions.is_empty()).then_some(search_dir.as_str()),
            )
            .await?;
        // As Claude Code does, files with matches are sorted afterwards: newest first, by name
        // among files of the same time.
        let lines = if input.output_mode == grep::OutputMode::FilesWithMatches {
            let times = target.modified_times(&lines).await;
            grep::newest_first(lines, &times)
        } else {
            lines
        };
        let mut result = grep::format_result(&input, lines, &target.cwd_display());
        note_timeout(&mut result.text, timed_out);
        Ok(boxed_tool_output(ClaudeToolOutput::new(
            result.text,
            result.tool_response,
        )))
    }
}
