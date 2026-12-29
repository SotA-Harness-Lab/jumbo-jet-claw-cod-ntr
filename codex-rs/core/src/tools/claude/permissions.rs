// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's permission rules (`permissions.allow`, `ask`, `deny` of the user's, the
//! project's and the local settings files) for the Claude tools.
//!
//! The rules are matched in `codex_claude_compat::PermissionRules`, as Claude Code matches
//! them; what they decide is handed to Codex's own approval path, not to a second one:
//!
//! - Deny: the tool is not run; the model gets Claude Code's denial.
//! - Allow: the call is recorded, and when Codex's orchestrator decides the call's approval
//!   (`exec_command` for `Bash`, `apply_patch` for `Write` and `Edit`), a call Codex would
//!   ask about runs without asking. A rule of the user's own settings file also decides a
//!   request to leave the sandbox (Bash's `dangerouslyDisableSandbox`); a rule of the
//!   project's files, a skill's grant and a hook's `allow` do not, since a sandboxed command
//!   can write what they come from. MCP calls skip their approval. A rule of the settings
//!   files also outranks the user's own Codex command rules: a `Bash` command it covers is
//!   checked without the `forbidden` and `prompt` rules of the `.rules` files (required
//!   rules stay), since Claude Code's configuration wins where the two disagree. A skill's
//!   grant and a hook's `allow` are no permission rules and leave the command rules as they
//!   are.
//! - Ask: for a tool Codex asks about, the orchestrator asks even where Codex would not,
//!   with the rule as the reason and no approval remembered for later calls, and asks the
//!   user, also where approvals are reviewed automatically. A tool Codex
//!   never asks about (`Read`, `Glob`, `Grep`, `WebFetch`, MCP tools, ...) asks here, with
//!   Codex's approval prompt. When the approval policy cannot ask (`never`), it is denied,
//!   as Claude Code denies what it cannot ask about in a non-interactive session; in Full
//!   Access (`never` with no sandbox) it is still asked, as in Claude Code's
//!   `bypassPermissions`.
//! - No rule: Codex decides as for its own tools.
//!
//! A Claude tool calls [`check_permission`] before it delegates, and keeps the returned
//! guard until the delegated call has finished.
//!
//! A `PreToolUse` hook's `permissionDecision` goes the same way, for any tool and whether
//! or not the Claude tool set is on ([`apply_hook_permission`]): `allow` as an allow rule,
//! `ask` as an ask rule. As in Claude Code, a deny rule still denies a call a hook allows,
//! and an ask rule still asks about it.
//!
//! A `PermissionRequest` hook's `allow` may carry permission update entries
//! ([`apply_hook_permission_updates`]): rules for the session are kept here and added to the
//! rules of the files; rules for a settings file are written into it, as Claude Code writes
//! them. Its `updatedInput` is the input the call runs with: the dispatch of a call says
//! that it takes one ([`accept_permission_rewrite`]), the approval hands the hook's input
//! over ([`offer_permission_rewrite`]) and ends the run that asked, and the dispatch runs
//! the call again with the new input ([`take_permission_rewrite`]), so that it meets the
//! deny and ask rules again, as in Claude Code.

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_claude_compat::MAX_LINK_DEPTH;
use codex_claude_compat::PermissionRules;
use codex_claude_compat::RuleVerdict;
use codex_claude_compat::SettingsStamp;
use codex_claude_compat::ToolInput;
use codex_claude_compat::link_target;
use codex_claude_compat::tools::ripgrep;
use codex_protocol::approvals::ExecApprovalKind;
use codex_protocol::protocol::AskForApproval;
use codex_protocol::protocol::ReviewDecision;
use codex_utils_path_uri::PathUri;

use super::failed;
use crate::exec_policy::prompt_is_rejected_by_policy;
use crate::function_tool::FunctionCallError;
use crate::guardian::GuardianReviewContext;
use crate::sandboxing::SandboxPermissions;
use crate::session::session::Session;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::handlers::McpHandler;
use crate::tools::handlers::selected_executor;
use crate::tools::registry::ToolRegistry;
use crate::tools::sandboxing::ExecApprovalRequirement;

/// Claude Code's answer to the model when the user declines a tool call.
const REJECT_MESSAGE: &str =
    codex_prompt_texts::text!("core/tools/claude/permissions/reject_message.md");

/// What a Claude tool call is checked on.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PermissionInput<'a> {
    /// Only the tool's name: `TodoWrite`, `WebSearch`, `AskUserQuestion`, an MCP tool.
    Tool,
    /// The command of `Bash`. Codex's `exec_command` asks about it.
    Command(&'a str),
    /// A file or directory read, as an absolute path: `Read`, `Glob`, `Grep`.
    ReadPath(&'a str),
    /// A file written, as an absolute path: `Write`, `Edit`. Codex's `apply_patch` asks
    /// about it.
    EditPath(&'a str),
    /// The URL of `WebFetch`.
    Url(&'a str),
    /// Content a rule names exactly, such as the subagent type of `Agent`.
    Content(&'a str),
}

impl PermissionInput<'_> {
    /// Whether the Codex tool the call is delegated to has its approval decided by Codex's
    /// orchestrator, which then asks for an `Ask` rule.
    fn codex_asks(self) -> bool {
        matches!(self, Self::Command(_) | Self::EditPath(_))
    }
}

/// What a rule decided for a call, for the Codex runtime it is delegated to.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RuleDecision {
    /// Allowed by a rule of the user's own settings file, which a sandboxed command cannot
    /// write: the last word, on leaving the sandbox too.
    Allow,
    /// Allowed by a rule of the project's settings files or one a hook set for the session. A
    /// sandboxed command can write those files, so this allow skips the question for a call
    /// that stays in the sandbox and decides nothing about leaving it.
    AllowInSandbox,
    /// Allowed by a skill's `allowed-tools` or by a hook: as `AllowInSandbox`, and being no
    /// permission rule it does not outrank a Codex command rule.
    GrantInSandbox,
    Ask {
        reason: String,
    },
    /// The user was asked already and said yes: nothing asks again.
    Approved,
}

/// The rules of each project directory of the session, with what the settings files looked
/// like and whether the project was trusted when they were read. They are read again once a
/// file changes, as Claude Code applies an edit to its settings in the running session.
#[derive(Default)]
struct SessionRules(Mutex<HashMap<PathBuf, CachedRules>>);

struct CachedRules {
    stamp: SettingsStamp,
    project_trusted: bool,
    rules: Arc<PermissionRules>,
}

/// The rules `PermissionRequest` hooks set for the session.
#[derive(Default)]
struct HookSessionRules(Mutex<codex_claude_compat::SessionPermissionRules>);

/// Decisions of the calls in flight, by call id.
#[derive(Default)]
struct CallDecisions(Mutex<HashMap<String, RuleDecision>>);

impl CallDecisions {
    fn of(session: &Session) -> Arc<Self> {
        session
            .services
            .session_extension_data
            .get_or_init::<CallDecisions>(CallDecisions::default)
    }

    fn get(&self, call_id: &str) -> Option<RuleDecision> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(call_id)
            .cloned()
    }
}

/// The calls in flight that take a `PermissionRequest` hook's `updatedInput`, by call id.
#[derive(Default)]
struct PermissionRewrites(Mutex<HashMap<String, PermissionRewrite>>);

struct PermissionRewrite {
    /// The tool's name as hooks are told it. An approval asked on behalf of another tool
    /// (a command a script of code mode runs, say) is not this call's to rewrite.
    hook_tool_name: String,
    /// The input a hook gave, until the dispatch takes it.
    input: Option<serde_json::Value>,
    /// Set once the call was run again with a hook's input: it is rewritten once only, so
    /// that a hook that answers every request with an input cannot run it without end.
    rewritten: bool,
}

impl PermissionRewrites {
    fn of(session: &Session) -> Arc<Self> {
        session
            .services
            .session_extension_data
            .get_or_init::<PermissionRewrites>(PermissionRewrites::default)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, PermissionRewrite>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Keeps a call open to a `PermissionRequest` hook's `updatedInput` until the call is over.
#[must_use]
pub(crate) struct PermissionRewriteGuard {
    session: Arc<Session>,
    call_id: String,
}

impl Drop for PermissionRewriteGuard {
    fn drop(&mut self) {
        PermissionRewrites::of(&self.session)
            .lock()
            .remove(&self.call_id);
    }
}

impl PermissionRewrites {
    fn accept(&self, call_id: &str, hook_tool_name: &str) {
        self.lock().insert(
            call_id.to_string(),
            PermissionRewrite {
                hook_tool_name: hook_tool_name.to_string(),
                input: None,
                rewritten: false,
            },
        );
    }

    fn offer(
        &self,
        call_id: &str,
        hook_tool_name: &str,
        input: serde_json::Value,
    ) -> PermissionRewriteOffer {
        match self.lock().get_mut(call_id) {
            Some(rewrite) if rewrite.hook_tool_name != hook_tool_name => {
                PermissionRewriteOffer::NotApplicable
            }
            Some(rewrite) if rewrite.rewritten => PermissionRewriteOffer::AlreadyRewritten,
            Some(rewrite) => {
                rewrite.input = Some(input);
                PermissionRewriteOffer::Taken
            }
            None => PermissionRewriteOffer::NotApplicable,
        }
    }

    fn take(&self, call_id: &str) -> Option<serde_json::Value> {
        let mut rewrites = self.lock();
        let rewrite = rewrites.get_mut(call_id)?;
        let input = rewrite.input.take()?;
        rewrite.rewritten = true;
        Some(input)
    }
}

/// Says that the call `call_id` of the tool hooks know as `hook_tool_name` takes a
/// `PermissionRequest` hook's `updatedInput`. The guard is held until the call is over.
pub(crate) fn accept_permission_rewrite(
    session: &Arc<Session>,
    call_id: &str,
    hook_tool_name: &str,
) -> PermissionRewriteGuard {
    PermissionRewrites::of(session).accept(call_id, hook_tool_name);
    PermissionRewriteGuard {
        session: Arc::clone(session),
        call_id: call_id.to_string(),
    }
}

/// What became of the `updatedInput` a `PermissionRequest` hook gave beside its `allow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PermissionRewriteOffer {
    /// The call takes it: the run that asked for approval ends, and the call runs again
    /// with the input.
    Taken,
    /// The call already runs with a hook's input: the allow stands for that input.
    AlreadyRewritten,
    /// Nothing can run the call again with another input: the request was not asked for a
    /// tool call that takes one, or for another tool than the hook was told.
    NotApplicable,
}

/// Hands the `updatedInput` of a `PermissionRequest` hook's `allow` to the call `call_id`,
/// for which the hook was told the tool `hook_tool_name`.
pub(crate) fn offer_permission_rewrite(
    session: &Session,
    call_id: &str,
    hook_tool_name: &str,
    input: serde_json::Value,
) -> PermissionRewriteOffer {
    PermissionRewrites::of(session).offer(call_id, hook_tool_name, input)
}

/// The input a `PermissionRequest` hook gave for the call `call_id` while it ran, taken
/// once: the call is to run again with it.
pub(crate) fn take_permission_rewrite(
    session: &Session,
    call_id: &str,
) -> Option<serde_json::Value> {
    PermissionRewrites::of(session).take(call_id)
}

/// Records a `PermissionRequest` hook's `allow` for a call about to run again with the
/// hook's input, as a `PreToolUse` hook's `allow` is recorded: what Codex would ask about
/// in the sandbox runs without asking, and a deny or ask rule the new input meets still
/// decides. A decision of the user's own (a rule of the user's settings file, the user's
/// yes) stays. The guard is held until the call is over.
pub(crate) fn allow_rewritten_call(invocation: &ToolInvocation) -> PermissionGuard {
    let mut guard = PermissionGuard::new(&invocation.session);
    if !matches!(
        CallDecisions::of(&invocation.session).get(&invocation.call_id),
        Some(RuleDecision::Allow | RuleDecision::Approved)
    ) {
        guard.record(&invocation.call_id, RuleDecision::AllowInSandbox);
    }
    guard
}

/// Keeps a call's decision for Codex's runtimes until the call is over.
#[must_use]
pub(crate) struct PermissionGuard {
    session: Arc<Session>,
    call_id: Option<String>,
}

impl PermissionGuard {
    fn new(session: &Arc<Session>) -> Self {
        Self {
            session: Arc::clone(session),
            call_id: None,
        }
    }

    fn record(&mut self, call_id: &str, decision: RuleDecision) {
        CallDecisions::of(&self.session)
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(call_id.to_string(), decision);
        self.call_id = Some(call_id.to_string());
    }
}

impl Drop for PermissionGuard {
    fn drop(&mut self) {
        if let Some(call_id) = self.call_id.take() {
            CallDecisions::of(&self.session)
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&call_id);
        }
    }
}

/// The rules for the session's project directory, as its settings files are now.
fn rules_for(session: &Session, project_dir: &Path, project_trusted: bool) -> Arc<PermissionRules> {
    // Unit tests never read the real home directory's Claude Code settings.
    if cfg!(test) {
        return Arc::new(PermissionRules::default());
    }
    let home = dirs::home_dir();
    let claude_home = codex_claude_compat::user_config_dir();
    // The files `PermissionRules::load` reads.
    let paths = codex_claude_compat::settings_paths(
        claude_home.as_deref(),
        home.as_deref(),
        Some(project_dir),
    );
    let stamp = codex_claude_compat::settings_stamp(&paths);
    let rules = file_rules_for(
        session,
        project_dir,
        project_trusted,
        claude_home,
        home,
        stamp,
    );
    let hook_rules = session
        .services
        .session_extension_data
        .get_or_init::<HookSessionRules>(HookSessionRules::default);
    let hook_rules = hook_rules.0.lock().unwrap_or_else(PoisonError::into_inner);
    if hook_rules.is_empty() {
        rules
    } else {
        Arc::new((*rules).clone().with_session_rules(&hook_rules))
    }
}

/// The rules of the settings files, read again when `stamp` differs from the last reading.
fn file_rules_for(
    session: &Session,
    project_dir: &Path,
    project_trusted: bool,
    claude_home: Option<PathBuf>,
    home: Option<PathBuf>,
    stamp: SettingsStamp,
) -> Arc<PermissionRules> {
    let cache = session
        .services
        .session_extension_data
        .get_or_init::<SessionRules>(SessionRules::default);
    let mut cache = cache.0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(cached) = cache.get(project_dir)
        && cached.stamp == stamp
        && cached.project_trusted == project_trusted
    {
        return Arc::clone(&cached.rules);
    }
    let (rules, errors) =
        PermissionRules::load(claude_home.as_deref(), home.as_deref(), Some(project_dir));
    for (path, err) in errors {
        tracing::warn!(
            "failed to read Claude Code settings \"{}\": {err}",
            path.display()
        );
    }
    let rules = if project_trusted {
        rules
    } else {
        rules.without_project_allow_rules()
    };
    // A deny or ask rule written through a linked directory also meets the paths given by its
    // real location.
    let rules = Arc::new(rules.with_resolved_rule_places(|path| std::fs::canonicalize(path).ok()));
    cache.insert(
        project_dir.to_path_buf(),
        CachedRules {
            stamp,
            project_trusted,
            rules: Arc::clone(&rules),
        },
    );
    rules
}

/// The working directory of the call: its executor's, or the session's when the call has
/// no single executor (an MCP tool).
fn call_directory(invocation: &ToolInvocation) -> (PathUri, Option<String>) {
    match selected_executor(&invocation.environments, &invocation.step_context) {
        Ok(environment) => (
            environment.cwd().clone(),
            Some(environment.selection.environment_id.clone()),
        ),
        Err(_) => (
            PathUri::from_abs_path(&invocation.step_context.turn.config.cwd),
            None,
        ),
    }
}

/// Takes out of the registry every tool a Claude Code deny rule denies as a whole
/// (`WebSearch`, `mcp__<server>`, `mcp__<server>__<tool>`, ...), so that the model is not
/// offered tools it may not call, as Claude Code leaves them out. Tools are matched by the
/// names the rules use: Claude Code's names for the Claude tools, `mcp__<server>__<tool>`
/// for MCP tools. A rule with content (`Bash(rm *)`) takes nothing away.
pub(crate) fn remove_denied_tools(
    session: &Session,
    turn_context: &TurnContext,
    registry: &mut ToolRegistry,
) {
    let rules = rules_for(
        session,
        turn_context.config.cwd.as_path(),
        turn_context.config.active_project.is_trusted(),
    );
    // Which tools the model is offered stays as the context window began with: a rule
    // written since refuses the call (`check_permission`), without changing the tool
    // definitions the provider has cached.
    let rules = super::tool_text::deny_rules_of_window(session, rules);
    remove_tools_denied_by(&rules, registry);
}

/// Takes out of the registry the tools `rules` deny as a whole.
pub(super) fn remove_tools_denied_by(rules: &PermissionRules, registry: &mut ToolRegistry) {
    if rules.is_empty() {
        return;
    }
    let denied = registry
        .entries()
        .filter(|tool| {
            let name = match tool.runtime.mcp_tool_info() {
                Some(info) => McpHandler::hook_tool_name_for(info).name().to_string(),
                None => crate::tools::flat_tool_name(&tool.runtime.tool_name()).into_owned(),
            };
            matches!(
                rules.evaluate(&name, ToolInput::Tool),
                RuleVerdict::Deny { .. }
            )
        })
        .map(|tool| tool.runtime.tool_name())
        .collect::<Vec<_>>();
    for name in denied {
        registry.remove(&name);
    }
}

/// The ripgrep arguments that keep a `Grep` or `Glob` search of `search_dir` (a native
/// path, which `rg` runs in) out of the files Claude Code's `Read` deny rules cover, as
/// Claude Code's own tools add them. Empty when no such rule applies.
pub(crate) fn read_deny_args(invocation: &ToolInvocation, search_dir: &str) -> Vec<String> {
    let rules = rules_for(
        &invocation.session,
        invocation.step_context.turn.config.cwd.as_path(),
        invocation
            .step_context
            .turn
            .config
            .active_project
            .is_trusted(),
    );
    if rules.is_empty() {
        return Vec::new();
    }
    let (cwd_uri, _) = call_directory(invocation);
    let cwd = PathBuf::from(cwd_uri.inferred_native_path_string());
    ripgrep::exclusion_args(&rules.read_deny_globs(Path::new(search_dir), &cwd))
}

/// Checks a Claude tool call against Claude Code's permission rules before the tool runs.
/// A denied call, or one the user declines, is an error with Claude Code's text for the
/// model; otherwise the returned guard carries the decision to Codex's runtimes and must
/// be held until the delegated call has finished.
pub(crate) async fn check_permission(
    invocation: &ToolInvocation,
    tool: &str,
    input: PermissionInput<'_>,
) -> Result<PermissionGuard, FunctionCallError> {
    let mut guard = PermissionGuard::new(&invocation.session);
    // The automatic reviewer looks around with its own read-only tools; the user's rules
    // are about what the agent does, and asking the user for the reviewer would defeat it.
    if crate::guardian::is_basic_session_source(&invocation.step_context.turn.session_source) {
        return Ok(guard);
    }
    let rules = rules_for(
        &invocation.session,
        invocation.step_context.turn.config.cwd.as_path(),
        invocation
            .step_context
            .turn
            .config
            .active_project
            .is_trusted(),
    );
    // The `allowed-tools` of the skills invoked in this turn allow what they name, and those
    // of the skill whose shell command this call runs.
    let mut granted =
        codex_skills_extension::granted_skill_tools(&invocation.step_context.turn.extension_data);
    granted.extend(super::skill_shell::granted_tools(
        &invocation.session,
        &invocation.call_id,
    ));
    // The permission rules alone, without the skills' grants.
    let file_rules = Arc::clone(&rules);
    let rules = if granted.is_empty() {
        rules
    } else {
        Arc::new((*rules).clone().with_granted_allow_rules(&granted))
    };
    if rules.is_empty() {
        return Ok(guard);
    }
    let (cwd_uri, environment_id) = call_directory(invocation);
    let cwd = PathBuf::from(cwd_uri.inferred_native_path_string());
    // Where a command starts: where `Bash`'s `cd` left the session, as `cd <that directory>`
    // in a compound command is dropped against it.
    let command_cwd = selected_executor(&invocation.environments, &invocation.step_context)
        .map(|environment| {
            PathBuf::from(
                super::shell_cwd::working_directory(invocation, environment)
                    .inferred_native_path_string(),
            )
        })
        .unwrap_or_else(|_| cwd.clone());
    let paths = match input {
        PermissionInput::ReadPath(path) | PermissionInput::EditPath(path) => {
            rule_paths(invocation, &cwd_uri, &cwd, path).await
        }
        _ => Vec::new(),
    };
    let tool_input = match input {
        PermissionInput::Tool => ToolInput::Tool,
        PermissionInput::Command(command) => ToolInput::Command {
            command,
            cwd: &command_cwd,
        },
        PermissionInput::ReadPath(_) => ToolInput::Read {
            paths: &paths,
            cwd: &cwd,
        },
        PermissionInput::EditPath(_) => ToolInput::Edit {
            paths: &paths,
            cwd: &cwd,
        },
        PermissionInput::Url(url) => ToolInput::Url(url),
        PermissionInput::Content(content) => ToolInput::Content(content),
    };

    // What a `PreToolUse` hook decided for this call: an ask or the user's yes outranks
    // an allow rule, and the user is not asked twice.
    let hook_decision = CallDecisions::of(&invocation.session).get(&invocation.call_id);
    let arguments = match &invocation.payload {
        ToolPayload::Function { arguments } => Some(arguments.as_str()),
        _ => None,
    };
    match rules.evaluate_with_arguments(tool, tool_input, arguments) {
        RuleVerdict::NoMatch => {}
        RuleVerdict::Deny { message, .. } => return Err(failed(message)),
        RuleVerdict::Allow { .. } => {
            if !matches!(
                hook_decision,
                Some(RuleDecision::Ask { .. } | RuleDecision::Approved)
            ) {
                // Is it the user's own file that allows it, with the project's rules and
                // the skills' grants left out?
                let users_own = matches!(
                    (*rules)
                        .clone()
                        .without_project_allow_rules()
                        .evaluate_with_arguments(tool, tool_input, arguments),
                    RuleVerdict::Allow { .. }
                );
                // Is it a permission rule that allows it, or only a skill's grant?
                let by_rule = granted.is_empty()
                    || matches!(
                        file_rules.evaluate_with_arguments(tool, tool_input, arguments),
                        RuleVerdict::Allow { .. }
                    );
                guard.record(
                    &invocation.call_id,
                    if users_own {
                        RuleDecision::Allow
                    } else if by_rule {
                        RuleDecision::AllowInSandbox
                    } else {
                        RuleDecision::GrantInSandbox
                    },
                );
            }
        }
        RuleVerdict::Ask { .. } if hook_decision == Some(RuleDecision::Approved) => {}
        RuleVerdict::Ask { rule } if rules.deny_instead_of_prompting() && !input.codex_asks() => {
            return Err(failed(format!(
                "Permission to use {tool} has been denied. Claude Code permission rule `{rule}` asks before this call, and permission prompts are disabled."
            )));
        }
        RuleVerdict::Ask { rule } => {
            let reason = format!("Claude Code permission rule `{rule}` asks before this call.");
            if input.codex_asks() {
                guard.record(&invocation.call_id, RuleDecision::Ask { reason });
            } else {
                ask_user(invocation, tool, input, reason, cwd_uri, environment_id).await?;
                // The user said yes: Codex does not ask again for this call.
                guard.record(&invocation.call_id, RuleDecision::Approved);
            }
        }
    }
    Ok(guard)
}

/// The paths a file rule is checked against: `path` as given, each place the symbolic
/// links it is one by one lead to, and where its links lead in the end when that is
/// elsewhere, as Claude Code checks them all (a deny or ask rule for any of them decides,
/// an allow rule has to cover them all). A path that does not exist yet is resolved
/// through its nearest ancestor that does. An executor that cannot read links gives no
/// places in between.
async fn rule_paths(
    invocation: &ToolInvocation,
    cwd_uri: &PathUri,
    cwd: &Path,
    path: &str,
) -> Vec<PathBuf> {
    let mut paths = vec![cwd.join(path)];
    let (Ok(environment), Ok(uri)) = (
        selected_executor(&invocation.environments, &invocation.step_context),
        cwd_uri.join(path),
    ) else {
        return paths;
    };
    let fs = environment.environment().get_filesystem();
    // Read outside the sandbox: only where the links lead is looked at.
    let mut link = uri.clone();
    for _ in 0..MAX_LINK_DEPTH {
        let Ok(target) = fs.read_link(&link, /*sandbox*/ None).await else {
            break;
        };
        let next = link_target(&link.to_path_buf(), &target);
        if paths.contains(&next) {
            break;
        }
        let next_uri = PathUri::from_host_native_path(&next);
        paths.push(next);
        match next_uri {
            Ok(next_uri) => link = next_uri,
            Err(_) => break,
        }
    }
    for ancestor in uri.ancestors() {
        // Resolved outside the sandbox: only where the links lead is looked at.
        let Ok(resolved) = fs.canonicalize(&ancestor, /*sandbox*/ None).await else {
            continue;
        };
        if let Some(resolved) = uri
            .relative_path_from(&ancestor)
            .and_then(|rest| resolved.join(&rest).ok())
        {
            let resolved = resolved.to_path_buf();
            if !paths.contains(&resolved) {
                paths.push(resolved);
            }
        }
        break;
    }
    paths
}

/// Whether the call runs in Full Access (Codex asks nothing, no sandbox anywhere), where
/// what a rule or a hook asks about is still asked instead of refused.
fn full_access(invocation: &ToolInvocation) -> bool {
    let turn = &invocation.step_context.turn;
    GuardianReviewContext::from(&invocation.step_context)
        .environments()
        .has_full_access(
            invocation.step_context.settings.approval_policy(),
            &turn.config.permissions.effective_permission_profile(),
        )
}

/// Asks the user about a call of a tool Codex has no approval step for, with Codex's
/// command approval prompt showing the tool and its input.
async fn ask_user(
    invocation: &ToolInvocation,
    tool: &str,
    input: PermissionInput<'_>,
    reason: String,
    cwd: PathUri,
    environment_id: Option<String>,
) -> Result<(), FunctionCallError> {
    if !full_access(invocation)
        && prompt_is_rejected_by_policy(
            invocation.step_context.settings.approval_policy(),
            /*prompt_is_rule*/ true,
        )
        .is_some()
    {
        return Err(failed(format!(
            "Permission to use {tool} has been denied: a Claude Code permission rule asks \
             before this call, and this session cannot ask."
        )));
    }
    let mut shown = vec![tool.to_string()];
    match input {
        PermissionInput::Tool => {}
        PermissionInput::Command(text)
        | PermissionInput::ReadPath(text)
        | PermissionInput::EditPath(text)
        | PermissionInput::Url(text)
        | PermissionInput::Content(text) => shown.push(text.to_string()),
    }
    let decision = invocation
        .session
        .request_command_approval(
            &invocation.step_context.turn,
            ExecApprovalKind::Command,
            invocation.call_id.to_string(),
            Some(invocation.call_id.as_str()),
            /*approval_id*/ None,
            environment_id,
            shown,
            cwd,
            Some(reason),
            /*network_approval*/ None,
            /*proposed_execpolicy_amendment*/ None,
            /*additional_permissions*/ None,
            Some(vec![
                ReviewDecision::Approved,
                ReviewDecision::denied("rejected by user"),
                ReviewDecision::Abort,
            ]),
            /*command_environment*/ None,
            /*command_approval*/ None,
        )
        .await;
    match decision {
        ReviewDecision::Approved | ReviewDecision::ApprovedForSession => Ok(()),
        _ => Err(failed(REJECT_MESSAGE)),
    }
}

/// Whether a Claude Code allow rule (or the user, for an ask rule) already approved the
/// call `call_id`, so that Codex does not ask about it again.
pub(crate) fn rule_allows(session: &Session, call_id: &str) -> bool {
    matches!(
        CallDecisions::of(session).get(call_id),
        Some(
            RuleDecision::Allow
                | RuleDecision::AllowInSandbox
                | RuleDecision::GrantInSandbox
                | RuleDecision::Approved
        )
    )
}

/// Whether a Claude Code `allow` permission rule covers the call `call_id`. Such a rule
/// outranks the user's own Codex command rules that forbid the command or ask about it
/// (`ExecPolicyManager::for_claude_allowed_command`).
pub(crate) fn allow_rule_covers(session: &Session, call_id: &str) -> bool {
    matches!(
        CallDecisions::of(session).get(call_id),
        Some(RuleDecision::Allow | RuleDecision::AllowInSandbox)
    )
}

/// The Codex tools whose approval Codex's orchestrator decides, where an ask is left to it.
const ORCHESTRATED_TOOLS: &[&str] = &[
    "exec_command",
    "shell",
    "shell_command",
    "local_shell",
    "apply_patch",
    "Bash",
    "Write",
    "Edit",
    "NotebookEdit",
];

/// Takes a `PreToolUse` hook's `allow`, `ask` or `defer` for the call `invocation`, before
/// its tool runs. `defer` records nothing: the call is decided as it would be without the hook. `allow` is kept as an allow rule is. `ask` is kept as an ask rule for a tool whose
/// approval Codex's orchestrator decides; any other tool is asked about here, with Codex's
/// approval prompt, and a no is Claude Code's rejection. The returned guard has to be held
/// until the call is over.
pub(crate) async fn apply_hook_permission(
    invocation: &ToolInvocation,
    permission: codex_hooks::PreToolUsePermission,
) -> Result<PermissionGuard, FunctionCallError> {
    let mut guard = PermissionGuard::new(&invocation.session);
    match permission {
        codex_hooks::PreToolUsePermission::Allow => {
            // A hook's script may lie in the workspace, where a sandboxed command can
            // rewrite it.
            guard.record(&invocation.call_id, RuleDecision::GrantInSandbox);
        }
        codex_hooks::PreToolUsePermission::Defer => {}
        codex_hooks::PreToolUsePermission::Ask { reason } => {
            let reason =
                reason.unwrap_or_else(|| "A PreToolUse hook asks before this call.".to_string());
            let tool = invocation.tool_name.name.as_str();
            if ORCHESTRATED_TOOLS.contains(&tool) && invocation.tool_name.is_default_namespace() {
                guard.record(&invocation.call_id, RuleDecision::Ask { reason });
            } else {
                let shown = invocation.payload.log_payload().into_owned();
                let (cwd_uri, environment_id) = call_directory(invocation);
                let label = crate::tools::flat_tool_name(&invocation.tool_name).into_owned();
                ask_user(
                    invocation,
                    &label,
                    PermissionInput::Content(&shown),
                    reason,
                    cwd_uri,
                    environment_id,
                )
                .await?;
                guard.record(&invocation.call_id, RuleDecision::Approved);
            }
        }
    }
    Ok(guard)
}

/// Applies the permission update entries of a `PermissionRequest` hook's `allow`, as Claude
/// Code applies them: rules for the session are kept for it, rules for a settings file are
/// written into the user's `~/.claude/settings.json` or into the project's
/// `.claude/settings.json` or `.claude/settings.local.json` of `project_dir`. Returns a
/// warning for each entry that was not applied.
pub(crate) fn apply_hook_permission_updates(
    session: &Session,
    project_dir: &Path,
    entries: &[serde_json::Value],
) -> Vec<String> {
    let claude_home = codex_claude_compat::user_config_dir();
    let mut warnings = Vec::new();
    let mut wrote = false;
    for entry in entries {
        let update = match codex_claude_compat::parse_permission_update(entry) {
            Ok(update) => update,
            Err(err) => {
                warnings.push(format!(
                    "A PermissionRequest hook's permission update was not applied: {err}."
                ));
                continue;
            }
        };
        let (change, rules, behavior, destination) = match update {
            codex_claude_compat::PermissionUpdate::Rules {
                change,
                rules,
                behavior,
                destination,
            } => (change, rules, behavior, destination),
            codex_claude_compat::PermissionUpdate::NotApplied { kind } => {
                warnings.push(format!(
                    "A PermissionRequest hook's `{kind}` permission update was not applied: this session has no Claude Code permission modes or added working directories."
                ));
                continue;
            }
        };
        let Some(path) =
            codex_claude_compat::destination_file(destination, claude_home.as_deref(), project_dir)
        else {
            if destination == codex_claude_compat::UpdateDestination::Session {
                session
                    .services
                    .session_extension_data
                    .get_or_init::<HookSessionRules>(HookSessionRules::default)
                    .0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .apply(change, &rules, behavior);
            } else {
                warnings.push(
                    "A PermissionRequest hook's permission update was not applied: the user's Claude Code configuration directory is unknown.".to_string(),
                );
            }
            continue;
        };
        match codex_claude_compat::apply_to_settings_file(&path, change, &rules, behavior) {
            Ok(written) => wrote |= written,
            Err(err) => warnings.push(format!(
                "A PermissionRequest hook's permission update was not written to {}: {err}.",
                path.display()
            )),
        }
    }
    if wrote {
        // Claude Code's own write is no edit for its `ConfigChange` hooks.
        session.note_own_claude_settings_write();
    }
    warnings
}

/// Codex's approval requirement for a call, after the Claude Code rule recorded for it:
/// an allow rule runs without asking what Codex would ask about, and one of the user's own
/// settings file also outside the sandbox where the call asks to leave it (a required rule
/// that wants a person and a forbidden command keep Codex's requirement; the user's own
/// command rules that forbid or ask were already left out for an allow rule, when the
/// requirement was made), an ask rule asks
/// even where Codex would not,
/// in Full Access too. A skill's shell command asks nobody: what would be asked is refused.
pub(crate) fn apply_rule_decision(
    session: &Session,
    call_id: &str,
    approval_policy: AskForApproval,
    full_access: bool,
    sandbox_permissions: SandboxPermissions,
    requirement: ExecApprovalRequirement,
) -> ExecApprovalRequirement {
    let requirement = rule_requirement(
        session,
        call_id,
        approval_policy,
        full_access,
        sandbox_permissions,
        requirement,
    );
    super::skill_shell::without_asking(session, call_id, requirement)
}

fn rule_requirement(
    session: &Session,
    call_id: &str,
    approval_policy: AskForApproval,
    full_access: bool,
    sandbox_permissions: SandboxPermissions,
    requirement: ExecApprovalRequirement,
) -> ExecApprovalRequirement {
    let Some(decision) = CallDecisions::of(session).get(call_id) else {
        return requirement;
    };
    match (decision, requirement) {
        (_, requirement @ ExecApprovalRequirement::Forbidden { .. })
        | (_, requirement @ ExecApprovalRequirement::NeedsHumanApproval { .. }) => requirement,
        (
            RuleDecision::Allow | RuleDecision::Approved,
            ExecApprovalRequirement::NeedsApproval { .. },
        ) => ExecApprovalRequirement::Skip {
            // The user's own rule is the last word on a request to leave the sandbox too.
            bypass_sandbox: sandbox_permissions.requires_escalated_permissions(),
            proposed_execpolicy_amendment: None,
        },
        (
            RuleDecision::AllowInSandbox | RuleDecision::GrantInSandbox,
            ExecApprovalRequirement::NeedsApproval { .. },
        ) if !sandbox_permissions.requires_escalated_permissions() => {
            ExecApprovalRequirement::Skip {
                bypass_sandbox: false,
                proposed_execpolicy_amendment: None,
            }
        }
        (
            RuleDecision::Allow
            | RuleDecision::AllowInSandbox
            | RuleDecision::GrantInSandbox
            | RuleDecision::Approved,
            requirement,
        ) => requirement,
        // Full Access still asks, and asks a person.
        (RuleDecision::Ask { reason }, _) if full_access => {
            ExecApprovalRequirement::NeedsHumanApproval {
                reason: Some(reason),
            }
        }
        (RuleDecision::Ask { reason }, _) => {
            match prompt_is_rejected_by_policy(approval_policy, /*prompt_is_rule*/ true) {
                Some(rejection) => ExecApprovalRequirement::Forbidden {
                    reason: format!("{reason} {rejection}"),
                },
                // The rule is the user's, and so is the answer: the automatic reviewer is
                // not asked in the user's place.
                None => ExecApprovalRequirement::NeedsHumanApproval {
                    reason: Some(reason),
                },
            }
        }
    }
}

#[cfg(test)]
#[path = "permissions_rewrite_tests.rs"]
mod rewrite_tests;
