// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The text of the tool definitions, kept as it was for one context window.
//!
//! A model provider caches a request by its prefix, and the tool definitions come before
//! the conversation in it: a definition that changes costs the whole conversation once.
//! Several of the Claude tools take text from files and settings that can change while a
//! session runs (the agent types and models `Agent` lists, the limits and Git instructions
//! of `Bash`, the deny rules that take whole tools away). What the model is shown of them
//! is therefore read once for a context window, when its first request is built, and kept
//! until the conversation is compacted or the session ends; the next window reads it again.
//!
//! Only what the model is shown is kept. What a call may do follows the files as they are:
//! each tool reads its limits and the permission rules when it is called.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_claude_compat::PermissionRules;
use codex_tools::ToolName;
use codex_tools::ToolSpec;

use crate::session::session::Session;
use crate::tools::registry::ToolRegistry;

/// What the session's current context window shows the model of its tools.
#[derive(Default)]
struct WindowToolText(Mutex<Kept>);

#[derive(Default)]
struct Kept {
    /// The definitions of the Claude tools, by name, as the window first showed them.
    specs: HashMap<&'static str, KeptSpec>,
    /// The permission rules that took whole tools away when the window began.
    deny_rules: Option<Arc<PermissionRules>>,
}

struct KeptSpec {
    /// The parameters the definition had: a tool that gains or loses one (an
    /// `environment_id` once the turn has several environments) is shown anew, since the
    /// model must be able to send what the tool now takes.
    parameters: Vec<String>,
    spec: Arc<ToolSpec>,
}

fn window(session: &Session) -> Arc<WindowToolText> {
    session
        .services
        .session_extension_data
        .get_or_init::<WindowToolText>(WindowToolText::default)
}

/// Shows the model each Claude tool in `registry` as the context window first showed it,
/// and remembers those shown for the first time. The runtimes are left as they are.
pub(crate) fn keep_tool_text(session: &Session, registry: &mut ToolRegistry) {
    let window = window(session);
    let mut kept = window.0.lock().unwrap_or_else(PoisonError::into_inner);
    for name in super::OFFERED_TOOLS.iter().copied() {
        let tool_name = ToolName::plain(name);
        let Some(runtime) = registry.tool(&tool_name) else {
            continue;
        };
        let spec = kept_or_current(&mut kept, name, runtime.spec());
        registry.keep_spec(&tool_name, spec);
    }
}

/// The definition of the tool `name` the window shows: the one it showed before, or
/// `current` when it showed none or the tool's parameters are no longer the same.
fn kept_or_current(kept: &mut Kept, name: &'static str, current: ToolSpec) -> Arc<ToolSpec> {
    let parameters = parameter_names(&current);
    if let Some(earlier) = kept.specs.get(name)
        && earlier.parameters == parameters
    {
        return Arc::clone(&earlier.spec);
    }
    let spec = Arc::new(current);
    kept.specs.insert(
        name,
        KeptSpec {
            parameters,
            spec: Arc::clone(&spec),
        },
    );
    spec
}

/// The rules that decide which tools the model is not offered at all: those in force when
/// the context window began, `now` being the rules as the settings files are. A rule added
/// since still refuses the call when the tool is used.
pub(super) fn deny_rules_of_window(
    session: &Session,
    now: Arc<PermissionRules>,
) -> Arc<PermissionRules> {
    let window = window(session);
    let mut kept = window.0.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(kept.deny_rules.get_or_insert(now))
}

/// Forgets what the window showed, once the conversation was compacted: the next request
/// starts a window, and reads the files and settings as they are then.
pub(crate) fn forget_tool_text(session: &Session) {
    if let Some(window) = session
        .services
        .session_extension_data
        .get::<WindowToolText>()
    {
        *window.0.lock().unwrap_or_else(PoisonError::into_inner) = Kept::default();
    }
}

/// The names of a function tool's parameters, in the order its schema keeps them.
fn parameter_names(spec: &ToolSpec) -> Vec<String> {
    match spec {
        ToolSpec::Function(tool) => tool
            .parameters
            .properties
            .as_ref()
            .map(|properties| properties.keys().cloned().collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "tool_text_tests.rs"]
mod tests;
