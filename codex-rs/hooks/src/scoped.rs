// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Hooks registered for a scope, beside those of the settings files and plugins: the hooks of
//! a skill's frontmatter, registered when the skill is invoked and kept for the rest of the
//! session, and those of a subagent's frontmatter, registered for the session the subagent
//! runs in, which ends with it, or for the whole session when the session runs as that
//! subagent (`--agent`). They run as the settings files' hooks do, after them, and survive a
//! reread of the settings files.
//!
//! As in Claude Code, a skill's handler with `once: true` is taken away after its first
//! successful run (one that exits 0 without an error), a subagent's `Stop` hooks run as
//! `SubagentStop`, the event a subagent's session has in its place, its `SubagentStart` hooks
//! do not run for its own start, which comes before they are registered, and the skills of one
//! source (the project's, the user's, one plugin's) register at most [`MAX_SOURCE_HOOKS`]
//! hooks whose matchers total at most [`MAX_SOURCE_MATCHER_CHARS`] characters: a skill that
//! would go past either registers none of its hooks.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_protocol::protocol::HookSource;
use codex_utils_absolute_path::AbsolutePathBuf;
use serde_json::Value;

use crate::engine::ConfiguredHandler;
use crate::engine::HandlerRunResult;
use crate::events::claude_only::ClaudeOnlyHandler;

/// The display order the first handler a skill registers gets; the settings files' and
/// plugins' handlers stay below it, so that every handler's run id stays its own.
pub(crate) const SKILL_DISPLAY_ORDER_BASE: i64 = 1_000_000_000;

/// The display order the first handler a subagent registers gets, above every skill's.
pub(crate) const SUBAGENT_DISPLAY_ORDER_BASE: i64 = 2_000_000_000;

/// The most hooks the skills of one source register in a session (Claude Code 2.1.304).
pub const MAX_SOURCE_HOOKS: usize = 1_024;

/// The most characters the matchers of the hooks the skills of one source register may
/// total, a matcher counting once for each hook under it (Claude Code 2.1.304).
pub const MAX_SOURCE_MATCHER_CHARS: usize = 16_384;

/// Whose frontmatter declares the hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrontmatterHookOwner {
    /// A skill or a command. Its hooks see `dir`, the skill's directory, as
    /// `CLAUDE_PLUGIN_ROOT`; `once` takes a handler away after its first successful run; and
    /// the hooks count against the limit of `limit_source` (the skills of the project, of
    /// the user, of one plugin).
    Skill {
        dir: AbsolutePathBuf,
        limit_source: String,
    },
    /// A subagent, whose hooks run in the session it runs in: `Stop` hooks run as
    /// `SubagentStop`, and `once` is ignored.
    Subagent,
    /// The subagent a whole session runs as (`--agent`, the `agent` setting), whose hooks run
    /// beside the settings files' for the session, under the events they name, `Stop`
    /// included; `once` is ignored.
    SessionAgent,
}

/// The hooks one skill's or subagent's frontmatter declares, to be registered.
#[derive(Debug, Clone, PartialEq)]
pub struct FrontmatterHooks {
    /// The skill's or the subagent's name, for warnings.
    pub name: String,
    /// The file that declares them; registering hooks of the same file again replaces those
    /// it registered before.
    pub path: AbsolutePathBuf,
    /// The frontmatter's `hooks`, a map of events in the shape of a settings file's `hooks`.
    pub hooks: Value,
    pub owner: FrontmatterHookOwner,
    /// Where the hooks are reported to come from: the user's, a project's, a plugin's.
    pub source: HookSource,
}

/// The hooks registered for scopes in one session, shared by every copy of its hooks.
#[derive(Debug, Default)]
pub(crate) struct ScopedHooks {
    state: Mutex<ScopedState>,
}

#[derive(Debug, Default)]
struct ScopedState {
    scopes: Vec<Scope>,
    /// The display order of the next handler a skill registers, from
    /// [`SKILL_DISPLAY_ORDER_BASE`].
    next_skill_display_order: i64,
    /// The display order of the next handler a subagent registers, from
    /// [`SUBAGENT_DISPLAY_ORDER_BASE`].
    next_subagent_display_order: i64,
}

/// The handlers one file registered.
#[derive(Debug)]
struct Scope {
    path: AbsolutePathBuf,
    /// The source of skills whose limit the hooks count against; `None` for a subagent's.
    limit_source: Option<String>,
    hook_count: usize,
    matcher_chars: usize,
    handlers: Vec<ConfiguredHandler>,
    claude_only: Vec<ClaudeOnlyHandler>,
    /// The run ids of the handlers that go after their first successful run.
    once: HashSet<String>,
}

/// What [`ScopedHooks::register`] reads the hooks with.
pub(crate) struct RegistrationContext<'a> {
    /// What the hooks of Claude Code's settings files see besides their own variables.
    pub(crate) env: HashMap<String, String>,
    /// What the settings files allow `http` hooks to do.
    pub(crate) http_policy: &'a crate::engine::http_runner::HttpHookPolicy,
}

impl ScopedHooks {
    fn lock(&self) -> std::sync::MutexGuard<'_, ScopedState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The handlers registered so far, Codex's events' and the Claude-only events'; `None`
    /// when there are none.
    pub(crate) fn snapshot(&self) -> Option<(Vec<ConfiguredHandler>, Vec<ClaudeOnlyHandler>)> {
        let state = self.lock();
        if state
            .scopes
            .iter()
            .all(|scope| scope.handlers.is_empty() && scope.claude_only.is_empty())
        {
            return None;
        }
        let handlers = state
            .scopes
            .iter()
            .flat_map(|scope| scope.handlers.iter().cloned())
            .collect();
        let claude_only = state
            .scopes
            .iter()
            .flat_map(|scope| scope.claude_only.iter().cloned())
            .collect();
        Some((handlers, claude_only))
    }

    /// Registers the hooks `declaration` declares, in place of those its file registered
    /// before. Returns what was left out, as warnings.
    pub(crate) fn register(
        &self,
        declaration: FrontmatterHooks,
        context: RegistrationContext<'_>,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        let FrontmatterHooks {
            name,
            path,
            hooks,
            owner,
            source,
        } = declaration;
        let mut env = context.env;
        let (hooks, limit_source) = match owner {
            FrontmatterHookOwner::Skill { dir, limit_source } => {
                env.insert(
                    "CLAUDE_PLUGIN_ROOT".to_string(),
                    dir.as_path().display().to_string(),
                );
                (hooks, Some(limit_source))
            }
            FrontmatterHookOwner::Subagent => (for_subagent_session(hooks), None),
            FrontmatterHookOwner::SessionAgent => (hooks, None),
        };
        let (hook_count, matcher_chars) = hook_totals(&hooks);
        let (lasting, once) = match limit_source {
            Some(_) => split_once(hooks),
            None => (hooks, Value::Null),
        };

        let mut state = self.lock();
        state.scopes.retain(|scope| scope.path != path);
        if let Some(limit_source) = &limit_source {
            let (used_hooks, used_chars) = state
                .scopes
                .iter()
                .filter(|scope| scope.limit_source.as_ref() == Some(limit_source))
                .fold((0, 0), |(hooks, chars), scope| {
                    (hooks + scope.hook_count, chars + scope.matcher_chars)
                });
            if used_hooks + hook_count > MAX_SOURCE_HOOKS
                || used_chars + matcher_chars > MAX_SOURCE_MATCHER_CHARS
            {
                warnings.push(format!(
                    "skill {name} registers none of its hooks: the skills of its source may \
                     register at most {MAX_SOURCE_HOOKS} hooks whose matchers total at most \
                     {MAX_SOURCE_MATCHER_CHARS} characters in a session"
                ));
                return warnings;
            }
        }
        let is_skill = limit_source.is_some();
        let mut display_order = if is_skill {
            state.next_skill_display_order.max(SKILL_DISPLAY_ORDER_BASE)
        } else {
            state
                .next_subagent_display_order
                .max(SUBAGENT_DISPLAY_ORDER_BASE)
        };
        let mut handlers = Vec::new();
        let mut claude_only = Vec::new();
        let mut once_ids = HashSet::new();
        for (part, is_once) in [(lasting, false), (once, true)] {
            if part.is_null() {
                continue;
            }
            let Some(parsed) = crate::engine::claude_settings::frontmatter_hooks(
                part,
                &path,
                context.http_policy,
                &mut warnings,
            ) else {
                continue;
            };
            let (part_handlers, part_claude_only) =
                crate::engine::discovery::discover_frontmatter_handlers(
                    parsed,
                    source,
                    env.clone(),
                    &mut display_order,
                    &mut warnings,
                );
            if is_once {
                once_ids.extend(part_handlers.iter().map(ConfiguredHandler::run_id));
                once_ids.extend(
                    part_claude_only
                        .iter()
                        .map(|handler| handler.handler.run_id()),
                );
            }
            handlers.extend(part_handlers);
            claude_only.extend(part_claude_only);
        }
        if is_skill {
            state.next_skill_display_order = display_order;
        } else {
            state.next_subagent_display_order = display_order;
        }
        if handlers.is_empty() && claude_only.is_empty() {
            return warnings;
        }
        state.scopes.push(Scope {
            path,
            limit_source,
            hook_count,
            matcher_chars,
            handlers,
            claude_only,
            once: once_ids,
        });
        warnings
    }

    /// Takes a `once` handler away after a successful run: one that ended without an error
    /// and with exit code 0. A run that failed, blocked with exit code 2 or timed out leaves
    /// it, as in Claude Code.
    pub(crate) fn after_run(&self, handler: &ConfiguredHandler, result: &HandlerRunResult) {
        if !handler.is_scoped() || result.error.is_some() || result.exit_code != Some(0) {
            return;
        }
        let run_id = handler.run_id();
        let mut state = self.lock();
        for scope in &mut state.scopes {
            if scope.once.remove(&run_id) {
                scope.handlers.retain(|handler| handler.run_id() != run_id);
                scope
                    .claude_only
                    .retain(|handler| handler.handler.run_id() != run_id);
            }
        }
    }
}

/// A subagent's hooks as its session runs them: `Stop` under `SubagentStop`, which a
/// subagent's session runs when it finishes where a top-level session runs `Stop`, and
/// without `SubagentStart`, whose only run in that session, at its start, comes first.
fn for_subagent_session(mut hooks: Value) -> Value {
    let Some(events) = hooks.as_object_mut() else {
        return hooks;
    };
    events.remove("SubagentStart");
    let Some(Value::Array(stop)) = events.remove("Stop") else {
        return hooks;
    };
    match events.get_mut("SubagentStop") {
        Some(Value::Array(subagent_stop)) => subagent_stop.extend(stop),
        _ => {
            events.insert("SubagentStop".to_string(), Value::Array(stop));
        }
    }
    hooks
}

/// How many handlers the hooks declare, and the characters of their matchers, a matcher
/// counting once for each handler under it.
fn hook_totals(hooks: &Value) -> (usize, usize) {
    let groups = hooks
        .as_object()
        .into_iter()
        .flat_map(|events| events.values())
        .filter_map(Value::as_array)
        .flatten();
    groups.fold((0, 0), |(count, chars), group| {
        let handlers = group
            .get("hooks")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let matcher = group
            .get("matcher")
            .and_then(Value::as_str)
            .map_or(0, |matcher| matcher.chars().count());
        (count + handlers, chars + handlers * matcher)
    })
}

/// The hooks split into those without `once: true` and those with it, each part keeping the
/// events and the matcher groups its handlers stand in; `Value::Null` for a part with no
/// handler.
fn split_once(hooks: Value) -> (Value, Value) {
    let Value::Object(events) = hooks else {
        return (hooks, Value::Null);
    };
    let mut lasting = serde_json::Map::new();
    let mut once = serde_json::Map::new();
    for (event, groups) in events {
        let Value::Array(groups) = groups else {
            lasting.insert(event, groups);
            continue;
        };
        let mut lasting_groups = Vec::new();
        let mut once_groups = Vec::new();
        for group in groups {
            let Some(handlers) = group.get("hooks").and_then(Value::as_array) else {
                lasting_groups.push(group);
                continue;
            };
            let (once_handlers, lasting_handlers): (Vec<Value>, Vec<Value>) = handlers
                .iter()
                .cloned()
                .partition(|handler| handler.get("once").and_then(Value::as_bool) == Some(true));
            if !once_handlers.is_empty() {
                let mut once_group = group.clone();
                once_group["hooks"] = Value::Array(once_handlers);
                once_groups.push(once_group);
            }
            if !lasting_handlers.is_empty() {
                let mut lasting_group = group;
                lasting_group["hooks"] = Value::Array(lasting_handlers);
                lasting_groups.push(lasting_group);
            }
        }
        if !lasting_groups.is_empty() {
            lasting.insert(event.clone(), Value::Array(lasting_groups));
        }
        if !once_groups.is_empty() {
            once.insert(event, Value::Array(once_groups));
        }
    }
    let part = |events: serde_json::Map<String, Value>| {
        if events.is_empty() {
            Value::Null
        } else {
            Value::Object(events)
        }
    };
    (part(lasting), part(once))
}

#[cfg(test)]
#[path = "scoped_tests.rs"]
mod tests;
