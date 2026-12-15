// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's permission update entries, which a `PermissionRequest` hook's `allow`
//! carries as `updatedPermissions`: permission rules added to, put in place of or taken
//! from the rules of a settings file or of the session, as Claude Code applies them.
//!
//! This is the one place where a settings file is written: an entry whose destination is a
//! file changes that file's `permissions`, keeping the rest of it as it was.

use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Map;
use serde_json::Value;

use crate::PermissionDecision;
use crate::permissions::parse_rule;
use crate::settings::read_settings;

/// Where an entry's change goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateDestination {
    /// The running session only.
    Session,
    /// The project's `.claude/settings.local.json`.
    LocalSettings,
    /// The project's `.claude/settings.json`.
    ProjectSettings,
    /// The user's `~/.claude/settings.json`.
    UserSettings,
}

/// What an entry does to the rules of one decision at its destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleChange {
    /// `addRules`: adds the rules not there yet.
    Add,
    /// `replaceRules`: the rules become exactly these.
    Replace,
    /// `removeRules`: takes these rules out.
    Remove,
}

/// One permission update entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PermissionUpdate {
    Rules {
        change: RuleChange,
        /// The rules as a settings file holds them (`Bash(npm test)`).
        rules: Vec<String>,
        behavior: PermissionDecision,
        destination: UpdateDestination,
    },
    /// `setMode`, `addDirectories` or `removeDirectories` (`kind`), which have nothing to
    /// change here: there are no Claude Code permission modes and no added working
    /// directories.
    NotApplied { kind: String },
}

/// Reads one entry of `updatedPermissions`.
pub fn parse_permission_update(entry: &Value) -> Result<PermissionUpdate, String> {
    let kind = entry
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| "a permission update without a type".to_string())?;
    let change = match kind {
        "addRules" => RuleChange::Add,
        "replaceRules" => RuleChange::Replace,
        "removeRules" => RuleChange::Remove,
        "setMode" | "addDirectories" | "removeDirectories" => {
            return Ok(PermissionUpdate::NotApplied {
                kind: kind.to_string(),
            });
        }
        other => return Err(format!("unknown permission update type `{other}`")),
    };
    let destination = match entry.get("destination").and_then(Value::as_str) {
        Some("session") => UpdateDestination::Session,
        Some("localSettings") => UpdateDestination::LocalSettings,
        Some("projectSettings") => UpdateDestination::ProjectSettings,
        Some("userSettings") => UpdateDestination::UserSettings,
        Some(other) => return Err(format!("unknown permission update destination `{other}`")),
        None => {
            return Err(format!(
                "a `{kind}` permission update without a destination"
            ));
        }
    };
    let behavior = match entry.get("behavior").and_then(Value::as_str) {
        Some("allow") => PermissionDecision::Allow,
        Some("ask") => PermissionDecision::Ask,
        Some("deny") => PermissionDecision::Deny,
        _ => {
            return Err(format!(
                "a `{kind}` permission update without a behavior of allow, ask or deny"
            ));
        }
    };
    let rules = entry
        .get("rules")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("a `{kind}` permission update without a list of rules"))?
        .iter()
        .map(|rule| {
            let tool = rule
                .get("toolName")
                .and_then(Value::as_str)
                .filter(|tool| !tool.is_empty())
                .ok_or_else(|| {
                    format!("a rule of a `{kind}` permission update without a toolName")
                })?;
            Ok(rule_text(
                tool,
                rule.get("ruleContent").and_then(Value::as_str),
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(PermissionUpdate::Rules {
        change,
        rules,
        behavior,
        destination,
    })
}

/// A rule as Claude Code writes it into a settings file: the tool, and its content in
/// parentheses with `\`, `(` and `)` escaped.
pub fn rule_text(tool: &str, content: Option<&str>) -> String {
    match content.filter(|content| !content.is_empty()) {
        None => tool.to_string(),
        Some(content) => format!(
            "{tool}({})",
            content
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)")
        ),
    }
}

/// `text` as rules are compared: read and written again, so that `Bash(*)` and `Bash` are
/// one rule, as in Claude Code.
fn normalized(text: &str) -> String {
    let (tool, content) = parse_rule(text);
    rule_text(&tool, content.as_deref())
}

/// Applies `change` with `rules` to the rules of one decision. `true` when they changed.
pub fn apply_rule_change(list: &mut Vec<String>, change: RuleChange, rules: &[String]) -> bool {
    match change {
        RuleChange::Add => {
            let mut present = list
                .iter()
                .map(|rule| normalized(rule))
                .collect::<HashSet<_>>();
            let before = list.len();
            for rule in rules {
                if present.insert(normalized(rule)) {
                    list.push(rule.clone());
                }
            }
            list.len() != before
        }
        RuleChange::Replace => {
            if list.as_slice() == rules {
                false
            } else {
                *list = rules.to_vec();
                true
            }
        }
        RuleChange::Remove => {
            let removed = rules
                .iter()
                .map(|rule| normalized(rule))
                .collect::<HashSet<_>>();
            let before = list.len();
            list.retain(|rule| !removed.contains(&normalized(rule)));
            list.len() != before
        }
    }
}

/// The settings file of `destination`: the user's in `claude_home` (`~/.claude`), the
/// project's in `project_dir`. `None` for the session, and for the user's file when there is
/// no `claude_home`.
pub fn destination_file(
    destination: UpdateDestination,
    claude_home: Option<&Path>,
    project_dir: &Path,
) -> Option<PathBuf> {
    match destination {
        UpdateDestination::Session => None,
        UpdateDestination::UserSettings => claude_home.map(|dir| dir.join("settings.json")),
        UpdateDestination::ProjectSettings => {
            Some(project_dir.join(crate::CLAUDE_DIR).join("settings.json"))
        }
        UpdateDestination::LocalSettings => Some(
            project_dir
                .join(crate::CLAUDE_DIR)
                .join("settings.local.json"),
        ),
    }
}

/// Applies `change` with `rules` to the `permissions.<behavior>` list of the settings file at
/// `path`, which is created, with its directory, when it is not there. A file that does not
/// hold a JSON object, or whose list is not a list of strings, is left as it is and is an
/// error. `Ok(true)` when the file was written.
pub fn apply_to_settings_file(
    path: &Path,
    change: RuleChange,
    rules: &[String],
    behavior: PermissionDecision,
) -> io::Result<bool> {
    let invalid = |message: String| io::Error::new(io::ErrorKind::InvalidData, message);
    let mut settings = read_settings(path)?.unwrap_or_else(|| Value::Object(Map::new()));
    let Some(object) = settings.as_object_mut() else {
        return Err(invalid("the file does not hold a JSON object".to_string()));
    };
    let permissions = object
        .entry("permissions")
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(permissions) = permissions.as_object_mut() else {
        return Err(invalid("`permissions` is not an object".to_string()));
    };
    let key = behavior_key(behavior);
    let mut list = match permissions.get(key) {
        None => Vec::new(),
        Some(Value::Array(entries)) => entries
            .iter()
            .map(|entry| entry.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                invalid(format!(
                    "`permissions.{key}` holds an entry that is not a string"
                ))
            })?,
        Some(_) => return Err(invalid(format!("`permissions.{key}` is not a list"))),
    };
    if !apply_rule_change(&mut list, change, rules) {
        return Ok(false);
    }
    permissions.insert(
        key.to_string(),
        Value::Array(list.into_iter().map(Value::String).collect()),
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut text = serde_json::to_string_pretty(&settings).map_err(io::Error::other)?;
    text.push('\n');
    // Written in place, so that a settings file that is a link stays one.
    std::fs::write(path, text)?;
    Ok(true)
}

/// The key of a decision's list in a settings file's `permissions`.
fn behavior_key(behavior: PermissionDecision) -> &'static str {
    match behavior {
        PermissionDecision::Allow => "allow",
        PermissionDecision::Ask => "ask",
        PermissionDecision::Deny => "deny",
    }
}

/// The rules hooks set for the session (`destination: "session"`), which no file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionPermissionRules {
    pub allow: Vec<String>,
    pub ask: Vec<String>,
    pub deny: Vec<String>,
}

impl SessionPermissionRules {
    /// Applies `change` with `rules` to the rules of `behavior`. `true` when they changed.
    pub fn apply(
        &mut self,
        change: RuleChange,
        rules: &[String],
        behavior: PermissionDecision,
    ) -> bool {
        let list = match behavior {
            PermissionDecision::Allow => &mut self.allow,
            PermissionDecision::Ask => &mut self.ask,
            PermissionDecision::Deny => &mut self.deny,
        };
        apply_rule_change(list, change, rules)
    }

    pub fn is_empty(&self) -> bool {
        self.allow.is_empty() && self.ask.is_empty() && self.deny.is_empty()
    }
}

#[cfg(test)]
#[path = "permission_updates_tests.rs"]
mod tests;
