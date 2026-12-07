// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's tool set, offered to the model in place of Codex's own tools when
//! `[claude] tools = true` in `$CODEX_HOME/ccn-config.toml` (see `docs/claude-compat.md`, "Claude tool
//! set").
//!
//! The Claude tools are a translation layer, not a second implementation: each one takes
//! Claude Code's parameters, turns them into a call of the Codex tool runtime it stands in
//! for (`exec_command`, `apply_patch`, `view_image`, the executor filesystem) and turns the
//! result into Claude Code's text. Approval, sandboxing, execution policy, events, the TUI
//! and diff tracking stay Codex's. Only what the Codex tool cannot do is added here.
//!
//! Each tool lives in its own file with an `install` (or `register`) function; the pure
//! parts (descriptions, formatting, edits) are in `codex_claude_compat::tools`. A new tool
//! is a new file plus one line in [`replace_codex_tools`].

mod agent;
mod ask_user_question;
mod bash;
mod edit;
mod environment;
mod file_state;
mod files;
mod glob;
mod grep;
mod lsp;
mod mcp_resources;
mod notebook_edit;
mod output;
mod permissions;
mod read;
mod ripgrep;
mod scratch_file;
mod shell_cwd;
mod skill;
mod structured_patch;
mod subagent_tools;
mod todo_write;
mod web_fetch;
mod web_search;
mod write;

use std::collections::HashMap;
use std::sync::Arc;

use codex_tools::ToolName;
use serde::Deserialize;
use serde_json::Value;

use environment::EnvironmentSelector;

use crate::function_tool::FunctionCallError;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolRegistry;

pub(crate) use bash::register as register_bash;
pub(crate) use bash::take_zsh_prelude;
pub(crate) use file_state::restore as restore_read_files;
pub(crate) use permissions::PermissionGuard;
pub(crate) use permissions::PermissionInput;
pub(crate) use permissions::apply_hook_permission;
pub(crate) use permissions::apply_rule_decision;
pub(crate) use permissions::check_permission;
pub(crate) use permissions::remove_denied_tools;
pub(crate) use permissions::rule_allows;
pub(crate) use shell_cwd::take_cwd_report;
pub(crate) use subagent_tools::apply_subagent_mcp_servers;
pub(crate) use subagent_tools::apply_subagent_permission_mode;
pub(crate) use subagent_tools::restrict_to_skill_tools;
pub(crate) use subagent_tools::restrict_to_subagent_tools;
pub(crate) use subagent_tools::subagent_max_turns;

/// Whether the model is offered Claude Code's tools instead of Codex's: `[claude] tools = true`
/// in `$CODEX_HOME/ccn-config.toml`, and `CCN_CLAUDE_COMPAT` is not `0`.
pub(crate) fn enabled(turn_context: &TurnContext) -> bool {
    turn_context.config.mod_config.claude_tools()
}

/// Names of the Claude Code tools offered next to each other, for descriptions that refer
/// to one another. A tool is listed once its file installs it.
pub(crate) const OFFERED_TOOLS: &[&str] = &[
    codex_claude_compat::tools::BASH,
    codex_claude_compat::tools::READ,
    codex_claude_compat::tools::WRITE,
    codex_claude_compat::tools::EDIT,
    codex_claude_compat::tools::NOTEBOOK_EDIT,
    codex_claude_compat::tools::GLOB,
    codex_claude_compat::tools::GREP,
    codex_claude_compat::tools::WEB_FETCH,
    codex_claude_compat::tools::WEB_SEARCH,
    codex_claude_compat::tools::TODO_WRITE,
    codex_claude_compat::tools::ASK_USER_QUESTION,
    codex_claude_compat::tools::AGENT,
    codex_claude_compat::tools::SKILL,
];

/// Replaces Codex tools by Claude Code's in a registry that holds Codex's core tools.
/// `Bash` is registered by `add_shell_tools` itself, which owns the shell options.
/// `LSP` replaces no Codex tool and needs none of the others, so it is offered beside
/// Codex's own tools too, whenever a plugin in use declares a language server.
/// `environment_id_description` is how the turn describes the `environment_id` of the Codex
/// tools that touch files (`apply_patch`, `view_image`), `None` where they take none: the
/// Claude tools that work in one environment then take it too (see `environment`).
pub(crate) fn replace_codex_tools(
    turn_context: &TurnContext,
    registry: &mut ToolRegistry,
    environment_id_description: Option<&'static str>,
) {
    let mut swap = ToolSwap::new(registry);
    if !enabled(turn_context) {
        lsp::install(&mut swap, turn_context);
        return;
    }
    let environment = EnvironmentSelector::new(environment_id_description);
    read::install(&mut swap, environment);
    write::install(&mut swap, environment);
    edit::install(&mut swap, environment);
    notebook_edit::install(&mut swap, environment);
    mcp_resources::install(&mut swap);
    glob::install(&mut swap, environment);
    grep::install(&mut swap, environment);
    web_fetch::install(&mut swap, environment);
    todo_write::install(&mut swap);
    ask_user_question::install(&mut swap);
    agent::install(&mut swap, turn_context);
    skill::install(&mut swap);
    lsp::install(&mut swap, turn_context);
}

/// Replaces Codex's standalone search (`web.run`) by `WebSearch`. Extension tools, that
/// search among them, join the registry after the core tools, so this runs once they are
/// in; the hosted `web_search` tool is executed by the model provider and stays as it is.
pub(crate) fn replace_codex_search(turn_context: &TurnContext, registry: &mut ToolRegistry) {
    if enabled(turn_context) {
        web_search::install(registry);
    }
}

/// Takes Codex tools out of what the model is offered, keeping their runtimes for the
/// Claude tools that delegate to them.
pub(crate) struct ToolSwap<'a> {
    registry: &'a mut ToolRegistry,
    taken: HashMap<&'static str, Option<Arc<dyn CoreToolRuntime>>>,
}

impl<'a> ToolSwap<'a> {
    fn new(registry: &'a mut ToolRegistry) -> Self {
        Self {
            registry,
            taken: HashMap::new(),
        }
    }

    /// Removes the Codex tool `name` from the registry and returns its runtime, or `None`
    /// when this turn does not have it. Taking a tool again returns the same runtime, so
    /// that several Claude tools can delegate to one Codex tool.
    pub(crate) fn take(&mut self, name: &'static str) -> Option<Arc<dyn CoreToolRuntime>> {
        let registry = &mut *self.registry;
        self.taken
            .entry(name)
            .or_insert_with(|| registry.remove(&ToolName::plain(name)))
            .clone()
    }

    /// Removes a Codex tool given with its namespace (the multi-agent tools) and returns its
    /// runtime, or `None` when this turn does not have it.
    pub(crate) fn take_named(&mut self, name: ToolName) -> Option<Arc<dyn CoreToolRuntime>> {
        self.registry.remove(&name)
    }

    /// Whether the session's tool policy lets the model use the Codex tool `name`: a Claude
    /// tool that builds its own runtime for a missing Codex tool checks this first, so that
    /// a policy that removes a Codex tool removes its Claude counterpart too.
    pub(crate) fn allows(&self, name: &str) -> bool {
        self.registry.tool_policy.allows(&ToolName::plain(name))
    }

    /// Whether the registry offers the tool `name`, Claude's or Codex's.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.registry.tool(&ToolName::plain(name)).is_some()
    }

    pub(crate) fn add(&mut self, runtime: impl CoreToolRuntime + 'static) {
        self.registry.add(runtime);
    }

    /// Whether the model is offered the tool `name`, such as a Claude tool registered
    /// before the swap.
    pub(crate) fn offers(&self, name: &str) -> bool {
        self.registry.tool(&ToolName::plain(name)).is_some()
    }
}

/// Remembers the file a `Write` or `Edit` call wrote as its `PostToolUse` hooks left it,
/// once they have run: a hook that formats the file it was given (prettier, rustfmt, black)
/// does not make the next edit of it refused as changed since read, as in Claude Code.
pub(crate) async fn record_after_post_tool_use(invocation: &ToolInvocation) {
    if !enabled(&invocation.turn) || !invocation.tool_name.is_default_namespace() {
        return;
    }
    let ToolPayload::Function { arguments } = &invocation.payload else {
        return;
    };
    let Some(file_path) = written_file_path(&invocation.tool_name.name, arguments) else {
        return;
    };
    if let Ok(target) = files::FileTarget::resolve(invocation, &file_path) {
        target.record_written(invocation).await;
    }
}

/// Run after every tool call, once its `PostToolUse` hooks are done: tells the language
/// servers of the files the call changed (`Write` or `Edit` with the Claude tool set on,
/// Codex's `apply_patch` with it off), and adds to the conversation what the servers have
/// reported since (see `lsp::after_tool_call`).
pub(crate) async fn after_tool_call(invocation: &ToolInvocation) {
    let edited = if !invocation.tool_name.is_default_namespace() {
        Vec::new()
    } else if enabled(&invocation.turn) {
        match &invocation.payload {
            ToolPayload::Function { arguments } => {
                written_file_path(&invocation.tool_name.name, arguments)
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    } else if invocation.tool_name.name == "apply_patch" {
        match &invocation.payload {
            ToolPayload::Custom { input } => {
                codex_claude_compat::tools::patch::patched_paths(input)
            }
            ToolPayload::Function { arguments } => {
                serde_json::from_str::<serde_json::Value>(arguments)
                    .ok()
                    .and_then(|arguments| {
                        let patch = arguments.get("input").or_else(|| arguments.get("patch"))?;
                        Some(codex_claude_compat::tools::patch::patched_paths(
                            patch.as_str()?,
                        ))
                    })
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };
    lsp::after_tool_call(invocation, &edited).await;
}

/// The `file_path` of a `Write` or `Edit` call, from its arguments.
fn written_file_path(tool: &str, arguments: &str) -> Option<String> {
    let arguments = environment::without_environment_id(
        serde_json::from_str::<serde_json::Value>(arguments).ok()?,
    );
    match tool {
        codex_claude_compat::tools::EDIT => {
            codex_claude_compat::tools::edit::EditInput::parse(arguments)
                .ok()
                .map(|input| input.file_path)
        }
        codex_claude_compat::tools::WRITE => {
            codex_claude_compat::tools::write::WriteInput::parse(arguments)
                .ok()
                .map(|input| input.file_path)
        }
        codex_claude_compat::tools::NOTEBOOK_EDIT => {
            codex_claude_compat::tools::notebook_edit::NotebookEditInput::parse(arguments)
                .ok()
                .map(|input| input.notebook_path)
        }
        _ => None,
    }
}

/// Parses a Claude tool's arguments; Claude Code reports an invalid input wrapped as a
/// tool use error.
pub(crate) fn parse_claude_arguments<T>(
    tool: &str,
    invocation: &ToolInvocation,
) -> Result<T, FunctionCallError>
where
    T: for<'de> Deserialize<'de>,
{
    let ToolPayload::Function { arguments } = &invocation.payload else {
        return Err(FunctionCallError::RespondToModel(format!(
            "{tool} received an unsupported payload"
        )));
    };
    serde_json::from_str(arguments).map_err(|err| invalid_input(tool, &err))
}

/// Reads `input` as `tool` reads a call's arguments, reporting what it cannot read as Claude
/// Code does.
pub(crate) fn claude_input<T>(tool: &str, input: Value) -> Result<T, FunctionCallError>
where
    T: for<'de> Deserialize<'de>,
{
    serde_json::from_value(input).map_err(|err| invalid_input(tool, &err))
}

/// Claude Code's report of an input `tool` cannot read.
fn invalid_input(tool: &str, err: &serde_json::Error) -> FunctionCallError {
    FunctionCallError::RespondToModel(codex_claude_compat::tools::tool_use_error(&format!(
        "InputValidationError: {tool} failed due to the following issue: {err}"
    )))
}

/// Takes the input a `PreToolUse` hook rewrote a Claude tool's call to only when the tool
/// can run it: `validate` reads the rewritten input as the tool reads a call's, so that a
/// rewrite the tool cannot take stops the call before the tool is said to have started.
/// `environment` is the selector of a tool that works in one environment, which the hook
/// cannot change (see [`EnvironmentSelector::hook_rewrite_arguments`]); `validate` then
/// gets the input without `environment_id`.
pub(crate) fn with_validated_hook_input<T>(
    environment: EnvironmentSelector,
    invocation: &ToolInvocation,
    updated_input: Value,
    validate: impl FnOnce(Value) -> Result<T, FunctionCallError>,
) -> Result<ToolPayload, FunctionCallError> {
    let arguments = environment.hook_rewrite_arguments(invocation, updated_input.clone())?;
    validate(environment::without_environment_id(arguments))?;
    let names_environment = |arguments: &Value| {
        arguments
            .get(environment::ENVIRONMENT_ID)
            .is_some_and(|value| !value.is_null())
    };
    let call_named_environment = match &invocation.payload {
        ToolPayload::Function { arguments } => serde_json::from_str::<Value>(arguments)
            .is_ok_and(|arguments| names_environment(&arguments)),
        _ => false,
    };
    let rewrite_names_environment = names_environment(&updated_input);
    let payload = crate::tools::registry::with_updated_function_input(invocation, updated_input)?;
    // The registry keeps the call's environment in a rewrite by naming it. A call that named
    // none ran in the turn's only one: the rewrite keeps it unnamed, as the call was.
    if call_named_environment || rewrite_names_environment {
        return Ok(payload);
    }
    let ToolPayload::Function { arguments } = &payload else {
        return Ok(payload);
    };
    let Ok(arguments) = serde_json::from_str::<Value>(arguments) else {
        return Ok(payload);
    };
    Ok(ToolPayload::Function {
        arguments: environment::without_environment_id(arguments).to_string(),
    })
}

/// A refusal Claude Code makes before running the tool.
pub(crate) fn rejected(message: &str) -> FunctionCallError {
    FunctionCallError::RespondToModel(codex_claude_compat::tools::tool_use_error(message))
}

/// A failure while the tool ran, reported as Claude Code reports a thrown error.
pub(crate) fn failed(message: impl Into<String>) -> FunctionCallError {
    FunctionCallError::RespondToModel(message.into())
}

/// The same invocation with another payload, for the Codex runtime a Claude tool delegates
/// to. Everything else (session, turn, cancellation, diff tracker, call id) is kept, so the
/// Codex runtime reports its events under the model's call.
pub(crate) fn delegated(invocation: &ToolInvocation, payload: ToolPayload) -> ToolInvocation {
    ToolInvocation {
        payload,
        ..invocation.clone()
    }
}

#[cfg(test)]
#[path = "claude_tests.rs"]
mod tests;
