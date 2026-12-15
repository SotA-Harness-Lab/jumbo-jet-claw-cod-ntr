// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's shell injection in a skill: each ```` ```! ```` block and each inline
//! ``!`command` `` of the expanded text is run when the skill is invoked, and its output takes
//! its place before the model sees the text.
//!
//! An inline command counts only at the start of the text or after whitespace. The commands
//! are found once, in the text as expanded, and the outputs are not searched again. A command
//! that is not permitted or that fails stops the whole invocation with Claude Code's message;
//! with `disableSkillShellExecution` each command is replaced by a notice instead of being run.
//! How a command runs is the [`SkillShellRunner`]'s: Codex runs it as a call of the `Bash`
//! tool, through its permission check and sandbox.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::Value;

/// What replaces each command of a skill when `disableSkillShellExecution` is set.
pub const SHELL_EXECUTION_DISABLED: &str =
    codex_prompt_texts::text!("claude-compat/skill_shell/disabled.md");

/// The reason given when a command is not permitted and nothing says why.
const PERMISSION_DENIED: &str =
    codex_prompt_texts::text!("claude-compat/skill_shell/permission_denied.md");

/// One command of a skill's text, at `start..end` of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellCommandMatch {
    /// Where the block or inline command starts in the text.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// The command, trimmed.
    pub command: String,
}

/// How one command ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellOutcome {
    /// It ran and succeeded; the text that takes its place.
    Output(String),
    /// A rule denied it, or it needed an approval that is not asked for while a skill is
    /// expanded. `deferrable` when the model may be told to run it itself instead (auto mode).
    NotPermitted {
        message: Option<String>,
        deferrable: bool,
    },
    /// It failed; its output.
    Failed(String),
    /// It was interrupted.
    Interrupted,
    /// It could not be run; why.
    Error(String),
}

/// Runs a skill's commands.
pub trait SkillShellRunner: Send + Sync {
    /// Runs `command`, as the `Bash` tool would, without asking anyone.
    fn run<'a>(&'a self, command: &'a str) -> BoxFuture<'a, ShellOutcome>;
}

/// Runs the commands of the skills a step expands, for code that cannot run tools itself.
pub trait SkillShellHost: Send + Sync {
    /// `text` with its commands' output in their place, run with `grants` (the permission
    /// rules of the skill's `allowed-tools`) allowed, or the message that stops the
    /// invocation.
    fn expand<'a>(
        &'a self,
        text: &'a str,
        grants: Vec<String>,
    ) -> BoxFuture<'a, Result<String, String>>;
}

/// The [`SkillShellHost`] of a step, kept in the step's extension data.
#[derive(Clone)]
pub struct StepSkillShell(pub Arc<dyn SkillShellHost>);

/// The message that stopped a skill invoked as `/<name>`, kept in the turn's extension data:
/// the turn ends there, without a request to the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillInvocationAborted(pub String);

/// The commands of `text`: each ```` ```! ```` block, then each inline ``!`command` `` that
/// lies outside the blocks, in the order they appear.
pub fn shell_command_matches(text: &str) -> Vec<ShellCommandMatch> {
    let mut matches = block_matches(text);
    if text.contains("!`") {
        let inline = inline_matches(text)
            .into_iter()
            .filter(|inline| {
                !matches
                    .iter()
                    .any(|block| inline.start < block.end && block.start < inline.end)
            })
            .collect::<Vec<_>>();
        matches.extend(inline);
    }
    matches.sort_by_key(|found| found.start);
    matches
}

/// ```` ```!<whitespace><command><newline?>``` ````, as Claude Code's pattern
/// ```` /```!\s*\n?([\s\S]*?)\n?```/g ```` finds them.
fn block_matches(text: &str) -> Vec<ShellCommandMatch> {
    const OPEN: &str = "```!";
    const CLOSE: &str = "```";
    let mut matches = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..].find(OPEN) {
        let start = from + offset;
        let body_start = start + OPEN.len();
        let Some(close) = text[body_start..].find(CLOSE) else {
            break;
        };
        let body_end = body_start + close;
        let end = body_end + CLOSE.len();
        matches.push(ShellCommandMatch {
            start,
            end,
            command: text[body_start..body_end].trim().to_string(),
        });
        from = end;
    }
    matches
}

/// ``!`<command>` `` at the start of the text or after whitespace, as Claude Code's pattern
/// ``/(?<=^|\s)!`([^`]+)`/gm`` finds them.
fn inline_matches(text: &str) -> Vec<ShellCommandMatch> {
    let mut matches = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..].find("!`") {
        let start = from + offset;
        let after_whitespace = text[..start]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let body_start = start + 2;
        let close = text[body_start..].find('`');
        match close {
            Some(close) if after_whitespace && close > 0 => {
                let body_end = body_start + close;
                matches.push(ShellCommandMatch {
                    start,
                    end: body_end + 1,
                    command: text[body_start..body_end].trim().to_string(),
                });
                from = body_end + 1;
            }
            _ => from = start + 1,
        }
    }
    matches
}

/// `text` with each command's output in its place, or the message that stops the invocation.
/// With `disabled` (`disableSkillShellExecution`) nothing is run and each command becomes
/// [`SHELL_EXECUTION_DISABLED`]. A command left empty is left as written.
pub async fn expand_shell_commands(
    text: &str,
    runner: &dyn SkillShellRunner,
    disabled: bool,
) -> Result<String, String> {
    let matches = shell_command_matches(text);
    if matches.is_empty() {
        return Ok(text.to_string());
    }
    let mut expanded = String::with_capacity(text.len());
    let mut copied = 0;
    for found in matches {
        if found.command.is_empty() {
            continue;
        }
        let pattern = &text[found.start..found.end];
        let replacement = if disabled {
            SHELL_EXECUTION_DISABLED.to_string()
        } else {
            match runner.run(&found.command).await {
                ShellOutcome::Output(output) => output,
                ShellOutcome::NotPermitted {
                    deferrable: true, ..
                } => run_first_text(&found.command),
                ShellOutcome::NotPermitted { message, .. } => {
                    return Err(permission_failed_text(
                        pattern,
                        message.as_deref().unwrap_or(PERMISSION_DENIED),
                    ));
                }
                ShellOutcome::Failed(output) => return Err(failed_text(pattern, &output)),
                ShellOutcome::Interrupted => return Err(interrupted_text(pattern)),
                ShellOutcome::Error(message) => return Err(error_text(&message)),
            }
        };
        expanded.push_str(&text[copied..found.start]);
        expanded.push_str(&replacement);
        copied = found.end;
    }
    expanded.push_str(&text[copied..]);
    Ok(expanded)
}

/// `disableSkillShellExecution` of Claude Code's settings files, lowest precedence first: the
/// value of the last file that sets it.
pub fn shell_execution_disabled<'a>(settings: impl IntoIterator<Item = &'a Value>) -> bool {
    settings
        .into_iter()
        .filter_map(|file| file.get("disableSkillShellExecution")?.as_bool())
        .last()
        .unwrap_or(false)
}

/// Claude Code's message when a rule denies a command or it needs an approval.
pub fn permission_failed_text(pattern: &str, message: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/skill_shell/permission_failed.md"),
        pattern = pattern,
        message = message
    )
}

/// Claude Code's message when a command fails.
pub fn failed_text(pattern: &str, output: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/skill_shell/failed.md"),
        pattern = pattern,
        output = output
    )
}

/// Claude Code's message when a command is interrupted.
pub fn interrupted_text(pattern: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/skill_shell/interrupted.md"),
        pattern = pattern
    )
}

/// Claude Code's message when a command cannot be run.
pub fn error_text(message: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/skill_shell/error.md"),
        message = message
    )
}

/// What takes the place of a command that needs an approval in auto mode: the model is told
/// to run it first.
pub fn run_first_text(command: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/skill_shell/run_first.md"),
        command = command
    )
}

#[cfg(test)]
#[path = "skill_shell_tests.rs"]
mod tests;
