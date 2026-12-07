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

pub const DESCRIPTION_PARAM_DESCRIPTION: &str = r#"Clear, concise description of what this command does in active voice. Never use words like "complex" or "risk" in the description - just describe what it does.

For simple commands (git, npm, standard CLI tools), keep it brief (5-10 words):
- ls → "List files in current directory"
- git status → "Show working tree status"
- npm install → "Install package dependencies"

For commands that are harder to parse at a glance (piped commands, obscure flags, etc.), add enough context to clarify what it does:
- find . -name "*.tmp" -exec rm {} \; → "Find and delete all .tmp files recursively"
- git reset --hard origin/main → "Discard all local changes and match remote main"
- curl -s url | jq '.data[]' → "Fetch JSON from URL and extract data array elements""#;

pub const RUN_IN_BACKGROUND_PARAM_DESCRIPTION: &str = "Set to true to run this command in the background. Use write_stdin with the returned ID to read the output later.";

pub const DISABLE_SANDBOX_PARAM_DESCRIPTION: &str =
    "Set this to true to dangerously override sandbox mode and run commands without sandboxing.";

/// Description of `interactive`, offered where a command can be started in a terminal and
/// `write_stdin` can type into it.
pub const INTERACTIVE_PARAM_DESCRIPTION: &str = "Set to true to run this command in a terminal that stays open for input, for a program that reads input while it runs (a REPL, a debugger, a command that asks a question). The call returns after about a second with the output so far and the command's ID; type into the program with write_stdin, passing that ID as session_id and your input as chars.";

/// Description of `prefix_rule`, after `exec_command`'s.
pub const PREFIX_RULE_PARAM_DESCRIPTION: &str = "Reusable approval prefix for `command`, only with `dangerouslyDisableSandbox: true`: the leading words of the command, proposed as a rule so that later commands starting with them need no approval; for example [\"git\", \"pull\"].";

/// Description of `additional_permissions`, offered where a command may ask for access
/// beyond the sandbox's without leaving it.
pub const ADDITIONAL_PERMISSIONS_PARAM_DESCRIPTION: &str = "Filesystem or network access this command needs beyond the sandbox's, while it stays sandboxed: a narrower request than `dangerouslyDisableSandbox`, which it cannot be combined with.";

/// The refusal of a call that asks for a terminal in a session that has none to give.
pub const INTERACTIVE_UNAVAILABLE_MESSAGE: &str = "`interactive` is not available in this session: commands cannot be started in a terminal here. Run the command without it.";

/// The refusal of a call that asks both to leave the sandbox and for access inside it.
pub const SANDBOX_REQUESTS_CONFLICT_MESSAGE: &str = "`dangerouslyDisableSandbox` and `additional_permissions` cannot be combined: ask for additional permissions to stay in the sandbox with wider access, or disable the sandbox, not both.";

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
                .and_then(|value| leading_integer(&value))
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

/// Which ways of leaving a command running the description tells the model about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackgroundRuns {
    /// `run_in_background`.
    pub offered: bool,
    /// `interactive`: a command in a terminal, typed into with `write_stdin`. Only with
    /// `offered`.
    pub interactive: bool,
}

/// The instruction on `run_in_background` in the description.
const RUN_IN_BACKGROUND_INSTRUCTION: &str = "You can use the `run_in_background` parameter to run the command in the background. Only use this if you don't need the result immediately. The result gives the command's ID: read its output later with write_stdin, passing that ID as session_id and empty chars. You do not need to use '&' at the end of the command when using this parameter.";

/// The instruction on `interactive` in the description, after the one on `run_in_background`.
const INTERACTIVE_INSTRUCTION: &str = "You can use the `interactive` parameter to run a program that reads input while it runs (a REPL, a debugger, a command that asks a question). It runs in a terminal and keeps running after the call returns: the result gives its ID and the output so far. Type into it with write_stdin, passing that ID as session_id and your input as chars (end a line with \\n). A command started without `interactive` cannot be given input.";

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
    let background = format!(" - {RUN_IN_BACKGROUND_INSTRUCTION}\n");
    let interactive = format!(" - {INTERACTIVE_INSTRUCTION}\n");
    text.replacen(&background, &format!("{background}{interactive}"), 1)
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
        preferences.push(format!("File search: Use {GLOB} (NOT find or ls)"));
    }
    if has(GREP) {
        preferences.push(format!("Content search: Use {GREP} (NOT grep or rg)"));
    }
    if has(READ) {
        preferences.push(format!("Read files: Use {READ} (NOT cat/head/tail)"));
    }
    if has(EDIT) {
        preferences.push(format!("Edit files: Use {EDIT} (NOT sed/awk)"));
    }
    if has(WRITE) {
        preferences.push(format!("Write files: Use {WRITE} (NOT echo >/cat <<EOF)"));
    }
    preferences.push("Communication: Output text directly (NOT echo/printf)".to_string());
    let avoid = if has(GLOB) && has(GREP) {
        "`find`, `grep`, `cat`, `head`, `tail`, `sed`, `awk`, or `echo`"
    } else {
        "`cat`, `head`, `tail`, `sed`, `awk`, or `echo`"
    };

    let mut text = String::new();
    text.push_str("Executes a given bash command and returns its output.\n\n");
    text.push_str(
        "The working directory carries over to the next command while it stays inside the project directory; a `cd` that leaves the project puts the next command back there, and a `cd` in a command that fails or runs in the background does not carry over. Commands of subagents always start in the project directory. Shell state does not persist. The shell environment is initialized from the user's profile (bash or zsh).\n\n",
    );
    text.push_str(&format!(
        "IMPORTANT: Avoid using this tool to run {avoid} commands, unless explicitly instructed or after you have verified that a dedicated tool cannot accomplish your task. Instead, use the appropriate dedicated tool as this will provide a much better experience for the user:\n\n"
    ));
    for preference in &preferences {
        text.push_str(&format!(" - {preference}\n"));
    }
    text.push_str(&format!(
        "While the {BASH} tool can do similar things, it’s better to use the built-in tools as they provide a better user experience and make it easier to review tool calls and give permission.\n\n"
    ));
    text.push_str("# Instructions\n");
    let mut instructions = vec![
        "If your command will create new directories or files, first use this tool to run `ls` to verify the parent directory exists and is the correct location.".to_string(),
        "Always quote file paths that contain spaces with double quotes in your command (e.g., cd \"path with spaces/file.txt\")".to_string(),
        "Try to maintain your current working directory throughout the session by using absolute paths and avoiding usage of `cd`. You may use `cd` if the User explicitly requests it.".to_string(),
        format!(
            "You may specify an optional timeout in milliseconds (up to {}ms / {} minutes). By default, your command will timeout after {}ms ({} minutes).",
            limits.max_timeout_ms,
            limits.max_timeout_ms / 60_000,
            limits.default_timeout_ms,
            limits.default_timeout_ms / 60_000
        ),
    ];
    if background {
        instructions.push(RUN_IN_BACKGROUND_INSTRUCTION.to_string());
    }
    for instruction in instructions {
        text.push_str(&format!(" - {instruction}\n"));
    }
    text.push_str(" - When issuing multiple commands:\n");
    for item in [
        format!(
            "If the commands are independent and can run in parallel, make multiple {BASH} tool calls in a single message. Example: if you need to run \"git status\" and \"git diff\", send a single message with two {BASH} tool calls in parallel."
        ),
        format!(
            "If the commands depend on each other and must run sequentially, use a single {BASH} call with '&&' to chain them together."
        ),
        "Use ';' only when you need to run commands sequentially but don't care if earlier commands fail.".to_string(),
        "DO NOT use newlines to separate commands (newlines are ok in quoted strings).".to_string(),
    ] {
        text.push_str(&format!("   - {item}\n"));
    }
    text.push_str(" - For git commands:\n");
    for item in [
        "Prefer to create a new commit rather than amending an existing commit.",
        "Before running destructive operations (e.g., git reset --hard, git push --force, git checkout --), consider whether there is a safer alternative that achieves the same goal. Only use destructive operations when they are truly the best approach.",
        "Never skip hooks (--no-verify) or bypass signing (--no-gpg-sign, -c commit.gpgsign=false) unless the user has explicitly asked for it. If a hook fails, investigate and fix the underlying issue.",
    ] {
        text.push_str(&format!("   - {item}\n"));
    }
    text.push_str(" - Avoid unnecessary `sleep` commands:\n");
    let mut sleep_items =
        vec!["Do not sleep between commands that can run immediately — just run them."];
    if background {
        sleep_items.push("For long-running commands, use `run_in_background`.");
    }
    sleep_items.extend([
        "Do not retry failing commands in a sleep loop — diagnose the root cause.",
        "If you must sleep, keep the duration short (1-5 seconds) to avoid blocking the user.",
    ]);
    for item in sleep_items {
        text.push_str(&format!("   - {item}\n"));
    }
    text.push_str(
        "\n## Command sandbox\nBy default, your command runs in Codex's sandbox. If a command fails and you see evidence of sandbox restrictions (\"Operation not permitted\", access denied to paths outside the writable directories, network failures), retry it with `dangerouslyDisableSandbox: true`; the user is asked to approve it. Treat each such command individually.\n",
    );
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
        r#"# Committing changes with git

Only create commits when requested by the user. If unclear, ask first. When the user asks you to create a new git commit, follow these steps carefully:

You can call multiple tools in a single response. When multiple independent pieces of information are requested and all commands are likely to succeed, run multiple tool calls in parallel for optimal performance. The numbered steps below indicate which commands should be batched in parallel.

Git Safety Protocol:
- NEVER update the git config
- NEVER run destructive git commands (push --force, reset --hard, checkout ., restore ., clean -f, branch -D) unless the user explicitly requests these actions. Taking unauthorized destructive actions is unhelpful and can result in lost work, so it's best to ONLY run these commands when given direct instructions
- NEVER skip hooks (--no-verify, --no-gpg-sign, etc) unless the user explicitly requests it
- NEVER run force push to main/master, warn the user if they request it
- CRITICAL: Always create NEW commits rather than amending, unless the user explicitly requests a git amend. When a pre-commit hook fails, the commit did NOT happen — so --amend would modify the PREVIOUS commit, which may result in destroying work or losing previous changes. Instead, after hook failure, fix the issue, re-stage, and create a NEW commit
- When staging files, prefer adding specific files by name rather than using "git add -A" or "git add .", which can accidentally include sensitive files (.env, credentials) or large binaries
- NEVER commit changes unless the user explicitly asks you to. It is VERY IMPORTANT to only commit when explicitly asked, otherwise the user will feel that you are being too proactive

1. Run the following bash commands in parallel, each using the {BASH} tool:
  - Run a git status command to see all untracked files. IMPORTANT: Never use the -uall flag as it can cause memory issues on large repos.
  - Run a git diff command to see both staged and unstaged changes that will be committed.
  - Run a git log command to see recent commit messages, so that you can follow this repository's commit message style.
2. Analyze all staged changes (both previously staged and newly added) and draft a commit message:
  - Summarize the nature of the changes (eg. new feature, enhancement to an existing feature, bug fix, refactoring, test, docs, etc.). Ensure the message accurately reflects the changes and their purpose (i.e. "add" means a wholly new feature, "update" means an enhancement to an existing feature, "fix" means a bug fix, etc.).
  - Do not commit files that likely contain secrets (.env, credentials.json, etc). Warn the user if they specifically request to commit those files
  - Draft a concise (1-2 sentences) commit message that focuses on the "why" rather than the "what"
  - Ensure it accurately reflects the changes and their purpose
3. Run the following commands in parallel:
   - Add relevant untracked files to the staging area.
   - {create_commit}
   - Run git status after the commit completes to verify success.
   Note: git status depends on the commit completing, so run it sequentially after the commit.
4. If the commit fails due to pre-commit hook: fix the issue and create a NEW commit

Important notes:
- NEVER run additional commands to read or explore code, besides git bash commands
{never_use}- DO NOT push to the remote repository unless the user explicitly asks you to do so
- IMPORTANT: Never use git commands with the -i flag (like git rebase -i or git add -i) since they require interactive input which is not supported.
- IMPORTANT: Do not use --no-edit with git rebase commands, as the --no-edit flag is not a valid option for git rebase.
- If there are no changes to commit (i.e., no untracked files and no modifications), do not create an empty commit
- In order to ensure good formatting, ALWAYS pass the commit message via a HEREDOC, a la this example:
<example>
git commit -m "$(cat <<'EOF'
   Commit message here.{commit_example_end}
   EOF
   )"
</example>

# Creating pull requests
Use the gh command via the Bash tool for ALL GitHub-related tasks including working with issues, pull requests, checks, and releases. If given a Github URL use the gh command to get the information needed.

IMPORTANT: When the user asks you to create a pull request, follow these steps carefully:

1. Run the following bash commands in parallel using the {BASH} tool, in order to understand the current state of the branch since it diverged from the main branch:
   - Run a git status command to see all untracked files (never use -uall flag)
   - Run a git diff command to see both staged and unstaged changes that will be committed
   - Check if the current branch tracks a remote branch and is up to date with the remote, so you know if you need to push to the remote
   - Run a git log command and `git diff [base-branch]...HEAD` to understand the full commit history for the current branch (from the time it diverged from the base branch)
2. Analyze all changes that will be included in the pull request, making sure to look at all relevant commits (NOT just the latest commit, but ALL commits that will be included in the pull request!!!), and draft a pull request title and summary:
   - Keep the PR title short (under 70 characters)
   - Use the description/body for details, not the title
3. Run the following commands in parallel:
   - Create new branch if needed
   - Push to remote with -u flag if needed
   - Create PR using gh pr create with the format below. Use a HEREDOC to pass the body to ensure correct formatting.
<example>
gh pr create --title "the pr title" --body "$(cat <<'EOF'
## Summary
<1-3 bullet points>

## Test plan
[Bulleted markdown checklist of TODOs for testing the pull request...]{pr_example_end}
EOF
)"
</example>

Important:
{do_not_use}- Return the PR URL when you're done, so the user can see it

# Other common operations
- View comments on a Github PR: gh api repos/foo/bar/pulls/123/comments"#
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
        "Command running in background with ID: {id}. Read its output with write_stdin, passing session_id {id} and empty chars."
    )
}

/// The result of a command started with `run_in_background` or `interactive` that is still
/// running, with what it wrote while the call watched it.
pub fn background_message_with_output(id: &str, output: &str) -> String {
    let output = strip_empty_lines(output);
    let mut text = background_message(id);
    if !output.is_empty() {
        text.push_str("\nOutput so far:\n");
        text.push_str(&output);
    }
    text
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
        "Session cwd remains {cwd}; directory changes made by the backgrounded command do not apply to subsequent commands."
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
