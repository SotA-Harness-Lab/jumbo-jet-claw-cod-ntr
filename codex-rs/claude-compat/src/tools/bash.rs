// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `Bash` tool: description, parameters and result text.

use serde_json::Value;

use super::AGENT;
use super::BASH;
use super::EDIT;
use super::GLOB;
use super::GREP;
use super::READ;
use super::TODO_WRITE;
use super::WRITE;
use super::input::Input;

/// Timeout of a command that does not give one, in milliseconds (Claude Code's default).
pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;
/// Longest timeout a command may ask for, in milliseconds (Claude Code's default).
pub const MAX_TIMEOUT_MS: u64 = 600_000;

pub const COMMAND_PARAM_DESCRIPTION: &str = "The command to execute";

/// A `Bash` call's input.
#[derive(Debug, Clone, PartialEq)]
pub struct BashInput {
    pub command: String,
    /// Milliseconds.
    pub timeout: Option<f64>,
    pub description: Option<String>,
    pub run_in_background: Option<bool>,
    pub dangerously_disable_sandbox: Option<bool>,
    /// Whether the command runs in a terminal that takes input while it runs.
    pub interactive: Option<bool>,
    /// The leading words of the command that the model proposes as a rule: later commands
    /// that start with them need no approval.
    pub prefix_rule: Option<Vec<String>>,
    /// Access the command asks for beyond the sandbox's while it stays sandboxed, as the
    /// model wrote it (`network`, `file_system`); the exec runtime reads and checks it.
    pub additional_permissions: Option<Value>,
}

impl BashInput {
    /// Reads the model's arguments: numbers and booleans may come as strings (`"60000"`,
    /// `"true"`), and `command_description` stands for `description`; `Err` is Claude
    /// Code's input validation message.
    pub fn parse(mut arguments: Value) -> Result<Self, String> {
        // The two parameters that are not scalars are read here; `Input` reads the rest.
        let mut structured_issues = Vec::new();
        let prefix_rule = take_parameter(&mut arguments, "prefix_rule").and_then(|value| {
            let words = value.as_array().and_then(|words| {
                words
                    .iter()
                    .map(|word| word.as_str().map(str::to_string))
                    .collect::<Option<Vec<String>>>()
            });
            if words.is_none() {
                structured_issues.push(
                    "The parameter `prefix_rule` type is expected as `array` of `string`"
                        .to_string(),
                );
            }
            words
        });
        let additional_permissions = take_parameter(&mut arguments, "additional_permissions")
            .and_then(|value| {
                if value.is_object() {
                    Some(value)
                } else {
                    structured_issues.push(
                        "The parameter `additional_permissions` type is expected as `object`"
                            .to_string(),
                    );
                    None
                }
            });
        let mut input =
            Input::ignoring_unknown(BASH, arguments, &[("command_description", "description")]);
        let command = input.required_string("command");
        let timeout = input.number("timeout");
        let description = input.string("description");
        let run_in_background = input.boolean("run_in_background");
        let dangerously_disable_sandbox = input.boolean("dangerouslyDisableSandbox");
        let interactive = input.boolean("interactive");
        match (input.finish(), structured_issues.is_empty()) {
            (Ok(()), true) => {}
            (Ok(()), false) => {
                let plural = if structured_issues.len() > 1 {
                    "issues"
                } else {
                    "issue"
                };
                return Err(format!(
                    "InputValidationError: {BASH} failed due to the following {plural}:\n{}",
                    structured_issues.join("\n")
                ));
            }
            // `Input` has written the heading; the other issues follow its own.
            (Err(message), _) => {
                return Err(std::iter::once(message)
                    .chain(structured_issues)
                    .collect::<Vec<_>>()
                    .join("\n"));
            }
        }
        Ok(Self {
            command,
            timeout,
            description,
            run_in_background,
            dangerously_disable_sandbox,
            interactive,
            prefix_rule,
            additional_permissions,
        })
    }
}

/// Takes the parameter `name` out of a tool's `arguments`; `None` when it is absent or
/// `null`.
fn take_parameter(arguments: &mut Value, name: &str) -> Option<Value> {
    arguments
        .as_object_mut()
        .and_then(|object| object.remove(name))
        .filter(|value| !value.is_null())
}

pub const DESCRIPTION_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/bash/description_param_description.md");

pub const RUN_IN_BACKGROUND_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/bash/run_in_background_param_description.md");

pub const DISABLE_SANDBOX_PARAM_DESCRIPTION: &str =
    "Set this to true to dangerously override sandbox mode and run commands without sandboxing.";

/// Description of `interactive`, offered where a command can be started in a terminal and
/// `write_stdin` can type into it.
pub const INTERACTIVE_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/bash/interactive_param_description.md");

/// Description of `prefix_rule`, after `exec_command`'s.
pub const PREFIX_RULE_PARAM_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/tools/bash/prefix_rule_param_description.md");

/// Description of `additional_permissions`, offered where a command may ask for access
/// beyond the sandbox's without leaving it.
pub const ADDITIONAL_PERMISSIONS_PARAM_DESCRIPTION: &str = codex_prompt_texts::text!(
    "claude-compat/tools/bash/additional_permissions_param_description.md"
);

/// The refusal of a call that asks for a terminal in a session that has none to give.
pub const INTERACTIVE_UNAVAILABLE_MESSAGE: &str =
    codex_prompt_texts::text!("claude-compat/tools/bash/interactive_unavailable_message.md");

/// The refusal of a call that asks both to leave the sandbox and for access inside it.
pub const SANDBOX_REQUESTS_CONFLICT_MESSAGE: &str =
    codex_prompt_texts::text!("claude-compat/tools/bash/sandbox_requests_conflict_message.md");

/// What `write_stdin` answers when it is given text for a command that was not started in
/// a terminal. `interactive` says whether `Bash` offers the parameter that starts one.
pub fn stdin_closed_message(interactive: bool) -> String {
    let mut text =
        codex_prompt_texts::text!("claude-compat/tools/bash/stdin_closed_message.md").to_string();
    if interactive {
        text.push_str(&format!(
            codex_prompt_texts::text!("claude-compat/tools/bash/stdin_closed_interactive_hint.md"),
            BASH = BASH
        ));
    }
    text
}

/// Description of the `timeout` parameter.
pub fn timeout_param_description() -> String {
    BashLimits::default().timeout_param_description()
}

/// The timeout a call runs with: Claude Code takes a missing or zero timeout as the default
/// and caps it at the maximum.
pub fn timeout_ms(requested: Option<f64>) -> u64 {
    BashLimits::default().timeout_ms(requested)
}

/// The limits of `Bash` that Claude Code's environment can move: `BASH_DEFAULT_TIMEOUT_MS`,
/// `BASH_MAX_TIMEOUT_MS` (never below the default) and `BASH_MAX_OUTPUT_LENGTH` (at most
/// 150,000 characters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BashLimits {
    pub default_timeout_ms: u64,
    pub max_timeout_ms: u64,
    /// The most characters of output; `None` when the variable is not set.
    pub max_output_length: Option<usize>,
}

impl Default for BashLimits {
    fn default() -> Self {
        Self {
            default_timeout_ms: DEFAULT_TIMEOUT_MS,
            max_timeout_ms: MAX_TIMEOUT_MS,
            max_output_length: None,
        }
    }
}

/// What the description says about Git, from Claude Code's settings: whether it has the
/// sections on commits and pull requests (`includeGitInstructions`,
/// `CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS`) and the attribution they end with
/// (`attribution.commit` and `attribution.pr`). Claude Code's default attribution names
/// Claude Code and its model, which would be untrue here, so only what the settings write
/// is used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitInstructions {
    pub omitted: bool,
    pub commit_attribution: String,
    pub pr_attribution: String,
}

impl GitInstructions {
    /// The instructions `settings` (Claude Code's settings files, later ones winning) and
    /// `env` give.
    pub fn from_settings(
        settings: &[&serde_json::Value],
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        let last = |read: &dyn Fn(&serde_json::Value) -> Option<String>| {
            settings.iter().rev().find_map(|settings| read(settings))
        };
        let attribution = |key: &'static str| {
            last(&|settings| match settings.get("attribution")? {
                // `"attribution": false` takes both away (newer versions, 2.1.281).
                serde_json::Value::Bool(false) => Some(String::new()),
                attribution => attribution
                    .get(key)
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string),
            })
            .unwrap_or_default()
        };
        let disabled = env("CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS");
        let omitted = if crate::memory_instructions::env_is_truthy(disabled.as_deref()) {
            true
        } else if crate::memory_instructions::env_defined_falsy(disabled.as_deref()) {
            false
        } else {
            last(&|settings| {
                settings
                    .get("includeGitInstructions")
                    .and_then(serde_json::Value::as_bool)
                    .map(|include| include.to_string())
            })
            .is_some_and(|include| include == "false")
        };
        Self {
            omitted,
            commit_attribution: attribution("commit"),
            pr_attribution: attribution("pr"),
        }
    }
}

/// The most `BASH_MAX_OUTPUT_LENGTH` can raise the output to.
pub const MAX_OUTPUT_LENGTH_UPPER_LIMIT: usize = 150_000;

impl BashLimits {
    /// The limits as Claude Code reads them; `env` looks up a variable.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Self {
        let positive = |name: &str| {
            env(name)
                .and_then(|value| env_integer(&value))
                .filter(|value| *value > 0)
        };
        let default_timeout_ms = positive("BASH_DEFAULT_TIMEOUT_MS").unwrap_or(DEFAULT_TIMEOUT_MS);
        let max_timeout_ms = positive("BASH_MAX_TIMEOUT_MS")
            .unwrap_or(MAX_TIMEOUT_MS)
            .max(default_timeout_ms);
        let max_output_length = positive("BASH_MAX_OUTPUT_LENGTH")
            .map(|length| (length as usize).min(MAX_OUTPUT_LENGTH_UPPER_LIMIT));
        Self {
            default_timeout_ms,
            max_timeout_ms,
            max_output_length,
        }
    }

    pub fn timeout_param_description(&self) -> String {
        format!(
            "Optional timeout in milliseconds (max {})",
            self.max_timeout_ms
        )
    }

    pub fn timeout_ms(&self, requested: Option<f64>) -> u64 {
        match requested {
            Some(timeout) if timeout.is_finite() && timeout >= 1.0 => {
                (timeout as u64).min(self.max_timeout_ms)
            }
            _ => self.default_timeout_ms,
        }
    }

    /// The time limit of a background command that gives none, or of a command moved to
    /// the background at its timeout (counted from the move): Claude Code's default for
    /// `attendance`, replaced by a larger `BASH_DEFAULT_TIMEOUT_MS`. `None`: no limit.
    pub fn background_default_limit_ms(&self, attendance: Attendance) -> Option<u64> {
        let builtin = match attendance {
            Attendance::Attended => return None,
            Attendance::Unattended => BACKGROUND_DEFAULT_LIMIT_MS,
            Attendance::UnattendedTextPrompt => BACKGROUND_TEXT_PROMPT_DEFAULT_LIMIT_MS,
        };
        Some(builtin.max(self.default_timeout_ms))
    }

    /// The longest time limit a background command may ask for: two hours, or the
    /// effective ceiling of the timeouts (`max_timeout_ms`) when that is longer.
    pub fn background_max_limit_ms(&self, attendance: Attendance) -> Option<u64> {
        (attendance != Attendance::Attended)
            .then(|| BACKGROUND_MAX_LIMIT_MS.max(self.max_timeout_ms))
    }

    /// The time limit of a command started with `run_in_background` (or `interactive`):
    /// the `timeout` it gives, capped at the maximum, or the default. In an attended session
    /// none, and `timeout` has no effect.
    pub fn background_limit_ms(
        &self,
        attendance: Attendance,
        requested: Option<f64>,
    ) -> Option<u64> {
        let default = self.background_default_limit_ms(attendance)?;
        let max = self.background_max_limit_ms(attendance)?;
        Some(match requested {
            Some(timeout) if timeout.is_finite() && timeout >= 1.0 => (timeout as u64).min(max),
            _ => default,
        })
    }
}

/// Time limit of a background command in an unattended session, in milliseconds, when the
/// command gives none (Claude Code's default).
pub const BACKGROUND_DEFAULT_LIMIT_MS: u64 = 30 * 60 * 1000;
/// The same in a run whose prompt is passed as text (`claude -p "<PROMPT>"`, `jjcn exec`).
pub const BACKGROUND_TEXT_PROMPT_DEFAULT_LIMIT_MS: u64 = 10 * 60 * 1000;
/// Longest time limit a background command may ask for, unless the timeouts' ceiling is
/// longer.
pub const BACKGROUND_MAX_LIMIT_MS: u64 = 2 * 60 * 60 * 1000;

/// Whether a person works in the session, which decides whether background commands have a
/// time limit. Claude Code's terminal, desktop app and editor extensions are attended; a
/// run with `-p`, an Agent SDK application, a CI job or a cloud session is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attendance {
    Attended,
    Unattended,
    /// Unattended, with the prompt passed as text (`claude -p "<PROMPT>"`): shorter defaults.
    UnattendedTextPrompt,
}

static PROCESS_ATTENDANCE: std::sync::OnceLock<Attendance> = std::sync::OnceLock::new();

/// Settles the attendance of every session this process runs, whatever their source says:
/// `jjcn app-server` sets it from `--attended`. The first call wins.
pub fn set_process_attendance(attendance: Attendance) {
    let _ = PROCESS_ATTENDANCE.set(attendance);
}

/// The attendance [`set_process_attendance`] settled, if any.
pub fn process_attendance() -> Option<Attendance> {
    PROCESS_ATTENDANCE.get().copied()
}

/// What the model is told when a background command is stopped at its time limit;
/// `description` is the call's `description`, or the command where it gave none.
pub fn background_time_limit_notice(description: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/bash/background_time_limit_notice.md"),
        description = description
    )
}

/// `message`, the result of a command left running in the background, with `note` on a line
/// of its own after the result's first part, before the output so far, which stays last.
pub fn with_note_before_output(message: &str, note: &str) -> String {
    match message.split_once(OUTPUT_SO_FAR_HEADING) {
        Some((head, output)) => format!("{head}\n{note}{OUTPUT_SO_FAR_HEADING}{output}"),
        None => format!("{message}\n{note}"),
    }
}

/// The line before the output a command left running in the background has written so far.
const OUTPUT_SO_FAR_HEADING: &str = "\nOutput so far:\n";

/// The note on the result of a command left running in the background, in a session where
/// it is stopped after `limit_ms`.
pub fn background_time_limit_note(limit_ms: u64) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/bash/background_time_limit_note.md"),
        limit = format_duration(limit_ms)
    )
}

/// A numeric environment variable as newer versions of Claude Code read it: a whole number,
/// with `k` after it for thousands (`64k` is 64,000). `None` for anything else, such as a
/// number with another unit (`60s`), which then leaves the variable's default.
pub fn env_integer(text: &str) -> Option<u64> {
    let text = text.trim();
    let text = text.strip_prefix('+').unwrap_or(text);
    let (digits, scale) = match text.strip_suffix(['k', 'K']) {
        Some(digits) => (digits, 1000),
        None => (text, 1),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()?.checked_mul(scale)
}

/// `parseInt` of JavaScript: the leading digits of `text`, after spaces and a sign.
pub fn leading_integer(text: &str) -> Option<u64> {
    let text = text.trim_start();
    let text = text.strip_prefix('+').unwrap_or(text);
    let digits = text
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>();
    digits.parse().ok()
}

/// Which ways of leaving a command running the description tells the model about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackgroundRuns {
    /// `run_in_background`.
    pub offered: bool,
    /// `interactive`: a command in a terminal, typed into with `write_stdin`. Only with
    /// `offered`.
    pub interactive: bool,
}

/// [`description_with`] for a turn that offers the runs of `runs`: the instruction on
/// `interactive` follows the one on `run_in_background`.
pub fn description_for(
    available: &[&str],
    runs: BackgroundRuns,
    limits: &BashLimits,
    git: &GitInstructions,
) -> String {
    let text = description_with(available, runs.offered, limits, git);
    if !(runs.offered && runs.interactive) {
        return text;
    }
    let background = format!(
        " - {}\n",
        codex_prompt_texts::text!("claude-compat/tools/bash/description/you_can_use_the_run.md")
    );
    let interactive = format!(
        " - {}\n",
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/you_can_use_the_interactive.md"
        )
    );
    text.replacen(&background, &format!("{background}{interactive}"), 1)
}

/// The tool description, after Claude Code's. `available` lists the Claude Code tools the
/// model is offered, so that the description only points to tools that exist;
/// `background` says whether `run_in_background` is offered.
///
/// Where Codex differs from Claude Code the text says what Codex does: the sandbox is
/// Codex's, and a background command is read with `write_stdin`. The commit and pull request instructions carry no attribution
/// lines, as with Claude Code's `attribution` setting left empty.
pub fn description(available: &[&str], background: bool) -> String {
    description_with(
        available,
        background,
        &BashLimits::default(),
        &GitInstructions::default(),
    )
}

/// [`description`] with the timeouts of `limits` and the Git instructions of `git`.
pub fn description_with(
    available: &[&str],
    background: bool,
    limits: &BashLimits,
    git: &GitInstructions,
) -> String {
    let has = |tool: &str| available.contains(&tool);
    let mut preferences = Vec::new();
    if has(GLOB) {
        preferences.push(format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/file_search_use_glob_not.md"
            ),
            GLOB = GLOB
        ));
    }
    if has(GREP) {
        preferences.push(format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/content_search_use_grep_not.md"
            ),
            GREP = GREP
        ));
    }
    if has(READ) {
        preferences.push(format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/read_files_use_read_not.md"
            ),
            READ = READ
        ));
    }
    if has(EDIT) {
        preferences.push(format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/edit_files_use_edit_not.md"
            ),
            EDIT = EDIT
        ));
    }
    if has(WRITE) {
        preferences.push(format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/write_files_use_write_not.md"
            ),
            WRITE = WRITE
        ));
    }
    preferences.push(
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/communication_output_text_directly_not.md"
        )
        .to_string(),
    );
    let avoid = if has(GLOB) && has(GREP) {
        codex_prompt_texts::text!("claude-compat/tools/bash/description/find_grep_cat_head_tail.md")
    } else {
        codex_prompt_texts::text!("claude-compat/tools/bash/description/cat_head_tail_sed_awk.md")
    };

    let mut text = String::new();
    text.push_str(codex_prompt_texts::text!(
        "claude-compat/tools/bash/description/executes_a_given_bash_command.md"
    ));
    text.push_str(codex_prompt_texts::text!(
        "claude-compat/tools/bash/description/the_working_directory_carries_over.md"
    ));
    text.push_str(&format!(
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/important_avoid_using_this_tool.md"
        ),
        avoid = avoid
    ));
    for preference in &preferences {
        text.push_str(&format!(" - {preference}\n"));
    }
    text.push_str(&format!(
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/while_the_bash_tool_can.md"
        ),
        BASH = BASH
    ));
    text.push_str("# Instructions\n");
    let mut instructions = vec![
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/if_your_command_will_create.md"
        )
        .to_string(),
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/always_quote_file_paths_that.md"
        )
        .to_string(),
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/try_to_maintain_your_current.md"
        )
        .to_string(),
        format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/you_may_specify_an_optional.md"
            ),
            limits.max_timeout_ms / 60_000,
            limits.default_timeout_ms / 60_000,
            MAX_TIMEOUT_MS = limits.max_timeout_ms,
            DEFAULT_TIMEOUT_MS = limits.default_timeout_ms
        ),
    ];
    if background {
        instructions.push(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/you_can_use_the_run.md"
            )
            .to_string(),
        );
    }
    for instruction in instructions {
        text.push_str(&format!(" - {instruction}\n"));
    }
    text.push_str(codex_prompt_texts::text!(
        "claude-compat/tools/bash/description/when_issuing_multiple_commands.md"
    ));
    for item in [
        format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/if_the_commands_are_independent.md"
            ),
            BASH = BASH
        ),
        format!(
            codex_prompt_texts::text!(
                "claude-compat/tools/bash/description/if_the_commands_depend_on.md"
            ),
            BASH = BASH
        ),
        codex_prompt_texts::text!("claude-compat/tools/bash/description/use_only_when_you_need.md")
            .to_string(),
        codex_prompt_texts::text!("claude-compat/tools/bash/description/do_not_use_newlines_to.md")
            .to_string(),
    ] {
        text.push_str(&format!("   - {item}\n"));
    }
    text.push_str(" - For git commands:\n");
    for item in [
        codex_prompt_texts::text!("claude-compat/tools/bash/description/prefer_to_create_a_new.md"),
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/before_running_destructive_operations_e.md"
        ),
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/never_skip_hooks_no_verify.md"
        ),
    ] {
        text.push_str(&format!("   - {item}\n"));
    }
    text.push_str(codex_prompt_texts::text!(
        "claude-compat/tools/bash/description/avoid_unnecessary_sleep_commands.md"
    ));
    let mut sleep_items = vec![codex_prompt_texts::text!(
        "claude-compat/tools/bash/description/do_not_sleep_between_commands.md"
    )];
    if background {
        sleep_items.push(codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/for_long_running_commands_use.md"
        ));
    }
    sleep_items.extend([
        codex_prompt_texts::text!(
            "claude-compat/tools/bash/description/do_not_retry_failing_commands.md"
        ),
        codex_prompt_texts::text!("claude-compat/tools/bash/description/if_you_must_sleep_keep.md"),
    ]);
    for item in sleep_items {
        text.push_str(&format!("   - {item}\n"));
    }
    text.push_str(codex_prompt_texts::text!(
        "claude-compat/tools/bash/description/command_sandbox_by_default_your.md"
    ));
    if !git.omitted {
        text.push('\n');
        text.push_str(&commit_and_pr_instructions(
            has(TODO_WRITE),
            has(AGENT),
            git,
        ));
    }
    text
}

fn commit_and_pr_instructions(todo_write: bool, agent: bool, git: &GitInstructions) -> String {
    let commit_attribution = &git.commit_attribution;
    let create_commit = if commit_attribution.is_empty() {
        "Create the commit with a message.".to_string()
    } else {
        format!("Create the commit with a message ending with:\n   {commit_attribution}")
    };
    let commit_example_end = if commit_attribution.is_empty() {
        String::new()
    } else {
        format!("\n\n   {commit_attribution}")
    };
    let pr_example_end = if git.pr_attribution.is_empty() {
        String::new()
    } else {
        format!("\n\n{}", git.pr_attribution)
    };
    let forbidden_tools = match (todo_write, agent) {
        (true, true) => Some(format!("the {TODO_WRITE} or {AGENT} tools")),
        (true, false) => Some(format!("the {TODO_WRITE} tool")),
        (false, true) => Some(format!("the {AGENT} tool")),
        (false, false) => None,
    };
    let never_use = forbidden_tools
        .as_ref()
        .map(|tools| format!("- NEVER use {tools}\n"))
        .unwrap_or_default();
    let do_not_use = forbidden_tools
        .as_ref()
        .map(|tools| format!("- DO NOT use {tools}\n"))
        .unwrap_or_default();
    format!(
        codex_prompt_texts::text!("claude-compat/tools/bash/commit_and_pr_instructions.md"),
        BASH = BASH,
        create_commit = create_commit,
        commit_example_end = commit_example_end,
        pr_example_end = pr_example_end,
        never_use = never_use,
        do_not_use = do_not_use
    )
}

/// What a finished command produced, as Codex's shell tool reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRun<'a> {
    /// The command, whose last program decides which exit codes are failures.
    pub command: &'a str,
    /// Output of the command, stdout and stderr together, as Codex truncated it.
    pub output: &'a str,
    /// Exit code; `None` when the command did not exit by itself.
    pub exit_code: Option<i32>,
    /// Whether the command was stopped at its timeout.
    pub timed_out: bool,
    /// The timeout the command ran with.
    pub timeout_ms: u64,
}

/// The text the model receives, and whether Claude Code reports it as an error: a command
/// that exits with a non-zero code is one (`Exit code N` and the output), as is one stopped
/// at its timeout.
pub fn format_result(run: &CommandRun<'_>) -> (String, bool) {
    let output = strip_empty_lines(run.output);
    if run.timed_out {
        let mut text = format!(
            "Command timed out after {}",
            format_duration(run.timeout_ms)
        );
        if !output.is_empty() {
            text.push('\n');
            text.push_str(&output);
        }
        return (text, true);
    }
    match run.exit_code {
        Some(code) if exit_code_is_failure(run.command, code) => {
            let mut text = format!("Exit code {code}");
            if !output.is_empty() {
                text.push('\n');
                text.push_str(&output);
            }
            (text, true)
        }
        _ if output.is_empty() => (format!("({BASH} completed with no output)"), false),
        _ => (output, false),
    }
}

/// Whether `code` is a failure of `command`, as Claude Code reads it: any code but 0, except
/// 1 when the command's last program is `grep`, `rg`, `find`, `diff`, `test` or `[`, for
/// which it is a result (no match, a partial search, a difference, a false condition). A
/// command with `&&` is read the plain way, since its last program may never have run.
pub fn exit_code_is_failure(command: &str, code: i32) -> bool {
    if code == 0 {
        return false;
    }
    let Some(last) = last_program(command) else {
        return true;
    };
    !(code == 1
        && matches!(
            last.as_str(),
            "grep" | "rg" | "find" | "diff" | "test" | "["
        ))
}

/// The first word of the last command of `command`, split at `|`, `;`, `&` and line breaks
/// outside quotes; `None` when the command has `&&`.
fn last_program(command: &str) -> Option<String> {
    let mut segments = vec![String::new()];
    let mut quote = None;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some('"'), '\\') => {
                segments.last_mut()?.push(c);
                if let Some(next) = chars.next() {
                    segments.last_mut()?.push(next);
                }
                continue;
            }
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '\\') => {
                chars.next();
                continue;
            }
            (None, '&') if chars.peek() == Some(&'&') => return None,
            (None, '|' | ';' | '&' | '\n') => {
                segments.push(String::new());
                continue;
            }
            _ => {}
        }
        segments.last_mut()?.push(c);
    }
    segments
        .iter()
        .rev()
        .find(|segment| !segment.trim().is_empty())
        .and_then(|segment| segment.split_whitespace().next())
        .map(str::to_string)
}

/// The result of a command started with `run_in_background`.
pub fn background_message(id: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/bash/background_message.md"),
        id = id
    )
}

/// The result of a command started with `run_in_background` or `interactive` that is still
/// running, with what it wrote while the call watched it.
pub fn background_message_with_output(id: &str, output: &str) -> String {
    let output = strip_empty_lines(output);
    let mut text = background_message(id);
    if !output.is_empty() {
        text.push_str(OUTPUT_SO_FAR_HEADING);
        text.push_str(&output);
    }
    text
}

/// The result of a command that ran into its timeout and was left running in the background,
/// with the output it had written until then.
pub fn moved_to_background_message(id: &str, timeout_ms: u64, output: &str) -> String {
    let output = strip_empty_lines(output);
    let mut text = format!(
        codex_prompt_texts::text!("claude-compat/tools/bash/moved_to_background_message.md"),
        format_duration(timeout_ms),
        id = id
    );
    if output.is_empty() {
        text.push_str(" It has written no output so far.");
    } else {
        text.push_str(OUTPUT_SO_FAR_HEADING);
        text.push_str(&output);
    }
    text
}

/// Whether a command may be left in the background at its timeout. Not `sleep`: waiting is
/// all it does, so there is nothing to go on with while it runs.
pub fn backgrounds_on_timeout(command: &str) -> bool {
    command.split_whitespace().next() != Some("sleep")
}

/// Whether `command` changes its directory (`cd`, `pushd`, `popd`, `chdir`), which does not
/// carry over when it runs in the background.
pub fn changes_directory(command: &str) -> bool {
    command
        .split(|c: char| c.is_whitespace() || ";&|(){}`".contains(c))
        .any(|word| matches!(word, "cd" | "pushd" | "popd" | "chdir"))
}

/// Claude Code's note after the result of a background command that changes its directory:
/// the next command still starts in `cwd`.
pub fn background_cwd_note(cwd: &str) -> String {
    format!(
        codex_prompt_texts::text!("claude-compat/tools/bash/background_cwd_note.md"),
        cwd = cwd
    )
}

/// Lines added after a command, in the shell that runs it, to carry its working directory
/// over to the next one: after a command that succeeded, its physical working directory
/// (`pwd -P`, as Claude Code records it) is written to `file`. The command's exit status
/// stays the call's.
pub fn cwd_trailer(file: &str) -> String {
    format!(
        "\n__ccn_status=$?\nif [ \"$__ccn_status\" -eq 0 ]; then pwd -P >| {} 2>/dev/null; fi\nexit \"$__ccn_status\"",
        shell_quote(file)
    )
}

/// `text` as one single-quoted word of a POSIX shell.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Put before a command run by zsh: `EQUALS` off, so that a word starting with `=`
/// (`[ a == b ]`, `echo ====`) is not expanded to the path of a command and does not stop
/// the command with `= not found`, as in Claude Code. On the same line as the command, so
/// that the line numbers of its errors stay the same.
pub const ZSH_PRELUDE: &str = "setopt NO_EQUALS; ";

/// The working directory recorded by [`cwd_trailer`]: the file's text without its line end.
pub fn recorded_cwd(contents: &str) -> Option<&str> {
    let cwd = contents.trim_end_matches(['\n', '\r']);
    (!cwd.is_empty()).then_some(cwd)
}

/// What Claude Code adds to a command's result when the command left the project: the next
/// command starts in the project again.
pub fn shell_reset_message(project_dir: &str) -> String {
    format!("Shell cwd was reset to {project_dir}")
}

/// Drops the blank lines before the first and after the last line with text, and the
/// trailing whitespace, as Claude Code does with a command's output.
pub fn strip_empty_lines(output: &str) -> String {
    let lines: Vec<&str> = output.split('\n').collect();
    let Some(start) = lines.iter().position(|line| !line.trim().is_empty()) else {
        return String::new();
    };
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .unwrap_or(start);
    lines[start..=end].join("\n").trim_end().to_string()
}

/// Claude Code's short rendering of a duration (`2m 0s`, `30s`).
pub fn format_duration(ms: u64) -> String {
    let seconds = ms / 1000;
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m {}s", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
#[path = "bash_tests.rs"]
mod tests;
