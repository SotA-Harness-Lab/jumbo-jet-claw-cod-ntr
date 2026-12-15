// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Mutex;

use futures::FutureExt;
use futures::future::BoxFuture;
use pretty_assertions::assert_eq;

use super::SHELL_EXECUTION_DISABLED;
use super::ShellCommandMatch;
use super::ShellOutcome;
use super::SkillShellRunner;
use super::expand_shell_commands;
use super::shell_command_matches;
use super::shell_execution_disabled;

/// Answers each command with `answer`, keeping the commands it was given.
struct Runner {
    answer: fn(&str) -> ShellOutcome,
    ran: Mutex<Vec<String>>,
}

impl Runner {
    fn new(answer: fn(&str) -> ShellOutcome) -> Self {
        Self {
            answer,
            ran: Mutex::new(Vec::new()),
        }
    }

    fn ran(&self) -> Vec<String> {
        self.ran.lock().expect("lock").clone()
    }
}

impl SkillShellRunner for Runner {
    fn run<'a>(&'a self, command: &'a str) -> BoxFuture<'a, ShellOutcome> {
        self.ran.lock().expect("lock").push(command.to_string());
        let outcome = (self.answer)(command);
        async move { outcome }.boxed()
    }
}

fn echo(command: &str) -> ShellOutcome {
    ShellOutcome::Output(format!("<{command}>"))
}

fn commands(text: &str) -> Vec<String> {
    shell_command_matches(text)
        .into_iter()
        .map(|found| found.command)
        .collect()
}

#[test]
fn inline_commands_count_at_the_start_or_after_whitespace() {
    assert_eq!(
        commands("!`date`\nStatus: !`git status` and\t!`ls`"),
        vec!["date", "git status", "ls"]
    );
    // Not after a word, a backtick or `$`; not empty.
    assert_eq!(
        commands("x!`no` `a`!`no` $!`no` !`` !``x`"),
        Vec::<String>::new()
    );
}

#[test]
fn blocks_are_found_and_inline_commands_inside_them_are_not() {
    let text = "Before\n```!\ngit log -1\n!`not inline`\n```\nAfter !`pwd`\n";
    assert_eq!(
        shell_command_matches(text),
        vec![
            ShellCommandMatch {
                start: 7,
                end: 40,
                command: "git log -1\n!`not inline`".to_string(),
            },
            ShellCommandMatch {
                start: 47,
                end: 53,
                command: "pwd".to_string(),
            },
        ]
    );
}

#[tokio::test]
async fn outputs_take_the_place_of_the_commands_once() {
    let runner = Runner::new(|command| {
        // An output that looks like a command is not run in turn.
        ShellOutcome::Output(format!("{command} said !`rm -rf x`"))
    });

    let expanded = expand_shell_commands("A !`one` B\n```!\ntwo\n```\nC", &runner, false).await;

    assert_eq!(
        expanded,
        Ok("A one said !`rm -rf x` B\ntwo said !`rm -rf x`\nC".to_string())
    );
    assert_eq!(runner.ran(), vec!["one", "two"]);
}

#[tokio::test]
async fn a_failed_or_refused_command_stops_the_invocation() {
    let failed = Runner::new(|_| ShellOutcome::Failed("Exit code 1\nno such file".to_string()));
    assert_eq!(
        expand_shell_commands("!`cat x` !`date`", &failed, false).await,
        Err("Shell command failed for pattern \"!`cat x`\": Exit code 1\nno such file".to_string())
    );
    assert_eq!(failed.ran(), vec!["cat x"]);

    let denied = Runner::new(|_| ShellOutcome::NotPermitted {
        message: None,
        deferrable: false,
    });
    assert_eq!(
        expand_shell_commands("```!\nrm -rf /\n```", &denied, false).await,
        Err(
            "Shell command permission check failed for pattern \"```!\nrm -rf /\n```\": \
             Permission denied"
                .to_string()
        )
    );

    let interrupted = Runner::new(|_| ShellOutcome::Interrupted);
    assert_eq!(
        expand_shell_commands("!`sleep 9`", &interrupted, false).await,
        Err(
            "Shell command interrupted for pattern \"!`sleep 9`\": [Command interrupted]"
                .to_string()
        )
    );
}

#[tokio::test]
async fn a_command_left_to_the_model_is_described_in_its_place() {
    let deferred = Runner::new(|_| ShellOutcome::NotPermitted {
        message: Some("needs approval".to_string()),
        deferrable: true,
    });

    let expanded = expand_shell_commands("Run !`make` now", &deferred, false)
        .await
        .expect("expanded");

    assert!(expanded.starts_with("Run ["), "{expanded}");
    assert!(expanded.contains("`make`"), "{expanded}");
    assert!(expanded.ends_with("] now"), "{expanded}");
}

#[tokio::test]
async fn disabled_execution_replaces_each_command_without_running_it() {
    let runner = Runner::new(echo);

    let expanded = expand_shell_commands("!`date` and !`` and\n```!\nls\n```", &runner, true).await;

    assert_eq!(
        expanded,
        Ok(format!(
            "{SHELL_EXECUTION_DISABLED} and !`` and\n{SHELL_EXECUTION_DISABLED}"
        ))
    );
    assert_eq!(runner.ran(), Vec::<String>::new());
}

#[test]
fn the_last_settings_file_that_sets_it_disables_execution() {
    let user = serde_json::json!({"disableSkillShellExecution": true});
    let project = serde_json::json!({"disableSkillShellExecution": false});
    let other = serde_json::json!({"model": "x"});

    assert!(shell_execution_disabled([&user, &other]));
    assert!(!shell_execution_disabled([&user, &project]));
    assert!(!shell_execution_disabled([&other]));
}
