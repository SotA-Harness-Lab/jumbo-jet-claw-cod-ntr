// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's tool set, the tools the model is offered in place of the Codex tools they
//! stand for (see `docs/claude-compat.md`, "Claude tool set").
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
mod hook_output;
mod lsp;
mod mcp_resources;
mod notebook_edit;
mod output;
mod permissions;
mod read;
mod ripgrep;
mod running_forks;
mod scratch_file;
mod send_message;
mod shell_cwd;
mod skill;
mod skill_shell;
mod structured_patch;
mod subagent_tools;
mod todo_write;
mod tool_text;
mod web_fetch;
mod web_search;
mod write;

use std::collections::HashMap;
use std::sync::Arc;

use codex_tools::ToolName;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use environment::EnvironmentSelector;

use crate::function_tool::FunctionCallError;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolRegistry;

pub(crate) use bash::ClientAttendance;
pub(crate) use bash::register as register_bash;
pub(crate) use bash::take_zsh_prelude;
pub(crate) use file_state::restore as restore_read_files;
pub(crate) use hook_output::replacement_tool_output;
pub(crate) use permissions::PermissionGuard;
pub(crate) use permissions::PermissionInput;
pub(crate) use permissions::PermissionRewriteOffer;
pub(crate) use permissions::accept_permission_rewrite;
pub(crate) use permissions::allow_rewritten_call;
pub(crate) use permissions::allow_rule_covers;
pub(crate) use permissions::apply_hook_permission;
pub(crate) use permissions::apply_hook_permission_updates;
pub(crate) use permissions::apply_rule_decision;
pub(crate) use permissions::check_permission;
pub(crate) use permissions::offer_permission_rewrite;
pub(crate) use permissions::remove_denied_tools;
pub(crate) use permissions::rule_allows;
pub(crate) use permissions::take_permission_rewrite;
pub(crate) use shell_cwd::take_cwd_report;
pub(crate) use skill::apply_skill_turn_settings;
pub(crate) use skill::register_skill_hooks;
pub(crate) use skill_shell::SkillShell;
pub(crate) use skill_shell::StepShellHost;
pub(crate) use skill_shell::refuse_retry as refuse_skill_shell_retry;
pub(crate) use subagent_tools::apply_subagent_mcp_servers;
pub(crate) use subagent_tools::apply_subagent_memory;
pub(crate) use subagent_tools::apply_subagent_permission_mode;
pub(crate) use subagent_tools::make_memory_writable;
pub(crate) use subagent_tools::refuse_skill_denied_tool;
pub(crate) use subagent_tools::restrict_to_subagent_tools;
pub(crate) use subagent_tools::role_subagent;
pub(crate) use subagent_tools::subagent_frontmatter_hooks;
pub(crate) use subagent_tools::subagent_max_turns;
pub(crate) use subagent_tools::subagent_memory;
pub(crate) use tool_text::forget_tool_text;
pub(crate) use tool_text::keep_tool_text;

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
    codex_claude_compat::tools::SEND_MESSAGE,
    codex_claude_compat::tools::SKILL,
];

/// Replaces Codex tools by Claude Code's in a registry that holds Codex's core tools.
/// `Bash` is registered by `add_shell_tools` itself, which owns the shell options.
/// `LSP` replaces no Codex tool and needs none of the others, so it is offered beside
/// Codex's own tools too, whenever a plugin in use declares a language server.
/// `multi_environment` is whether the turn has several environments: the tools that work in
/// one then take an `environment_id` (see `environment`).
pub(crate) fn replace_codex_tools(
    turn_context: &TurnContext,
    registry: &mut ToolRegistry,
    multi_environment: bool,
) {
    // A turn whose settings leave it no core tool at all (a thread started only to answer
    // from a transcript, with every tool switched off) gets none of Claude Code's either:
    // several of them build a runtime of their own when the Codex tool is missing.
    if registry.is_empty() {
        return;
    }
    let environment = EnvironmentSelector::new(multi_environment);
    let mut swap = ToolSwap::new(registry);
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
    send_message::install(&mut swap, turn_context);
    skill::install(&mut swap);
    lsp::install(&mut swap, turn_context, environment);
}

/// Replaces Codex's standalone search (`web.run`) by `WebSearch`. Extension tools, that
/// search among them, join the registry after the core tools, so this runs once they are
/// in; the hosted `web_search` tool is executed by the model provider and stays as it is.
pub(crate) fn replace_codex_search(registry: &mut ToolRegistry) {
    web_search::install(registry);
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

    /// As `take_named`, with how the Codex tool was shown to the model, for a Claude tool
    /// that is to be shown the same way (found through tool search where the Codex tool was).
    pub(crate) fn take_named_with_exposure(
        &mut self,
        name: ToolName,
    ) -> Option<(
        Arc<dyn CoreToolRuntime>,
        crate::tools::registry::ToolExposure,
    )> {
        let exposure = self.registry.registered_tool(&name)?.exposure;
        Some((self.registry.remove(&name)?, exposure))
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

    /// Adds a tool shown to the model as `exposure` says, such as one found through tool
    /// search.
    pub(crate) fn add_with_exposure(
        &mut self,
        runtime: impl CoreToolRuntime + 'static,
        exposure: crate::tools::registry::ToolExposure,
    ) {
        self.registry.add_with_exposure(runtime, exposure);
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
    if !invocation.tool_name.is_default_namespace() {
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

pub(crate) use lsp::record_diagnostics as record_lsp_diagnostics;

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

/// Reads a Claude tool's input that is JSON already (what a hook rewrote a call's to), as
/// [`parse_claude_arguments`] reads a call's.
pub(crate) fn claude_input<T>(tool: &str, input: Value) -> Result<T, FunctionCallError>
where
    T: DeserializeOwned,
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
    environment: Option<EnvironmentSelector>,
    invocation: &ToolInvocation,
    updated_input: Value,
    validate: impl FnOnce(Value) -> Result<T, FunctionCallError>,
) -> Result<ToolPayload, FunctionCallError> {
    let arguments = match environment {
        Some(environment) => {
            environment.hook_rewrite_arguments(invocation, updated_input.clone())?
        }
        None => updated_input.clone(),
    };
    validate(arguments)?;
    crate::tools::registry::with_updated_function_input(invocation, updated_input)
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
