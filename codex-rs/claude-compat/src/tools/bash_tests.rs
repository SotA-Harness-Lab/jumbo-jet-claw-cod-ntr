// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::Attendance;
use super::BackgroundRuns;
use super::BashInput;
use super::BashLimits;
use super::CommandRun;
use super::DEFAULT_TIMEOUT_MS;
use super::GitInstructions;
use super::MAX_TIMEOUT_MS;
use super::background_cwd_note;
use super::background_message;
use super::background_message_with_output;
use super::background_time_limit_note;
use super::background_time_limit_notice;
use super::backgrounds_on_timeout;
use super::changes_directory;
use super::cwd_trailer;
use super::description;
use super::description_for;
use super::description_with;
use super::format_result;
use super::moved_to_background_message;
use super::recorded_cwd;
use super::shell_reset_message;
use super::stdin_closed_message;
use super::strip_empty_lines;
use super::timeout_ms;
use super::with_note_before_output;

fn run(output: &str, exit_code: Option<i32>) -> CommandRun<'_> {
    CommandRun {
        command: "ls",
        output,
        exit_code,
        timed_out: false,
        timeout_ms: DEFAULT_TIMEOUT_MS,
    }
}

#[test]
fn timeouts_default_and_are_capped() {
    assert_eq!(timeout_ms(None), DEFAULT_TIMEOUT_MS);
    assert_eq!(timeout_ms(Some(0.0)), DEFAULT_TIMEOUT_MS);
    assert_eq!(timeout_ms(Some(f64::NAN)), DEFAULT_TIMEOUT_MS);
    assert_eq!(timeout_ms(Some(5_000.0)), 5_000);
    assert_eq!(timeout_ms(Some(10_000_000.0)), MAX_TIMEOUT_MS);
}

#[test]
fn successful_output_is_trimmed() {
    assert_eq!(
        format_result(&run("\n  \nhello\nworld  \n\n", Some(0))),
        ("hello\nworld".to_string(), false)
    );
    assert_eq!(
        format_result(&run("", Some(0))),
        ("(Bash completed with no output)".to_string(), false)
    );
}

#[test]
fn a_non_zero_exit_is_an_error_with_its_code_first() {
    assert_eq!(
        format_result(&run("no such file\n", Some(2))),
        ("Exit code 2\nno such file".to_string(), true)
    );
    assert_eq!(
        format_result(&run("", Some(1))),
        ("Exit code 1".to_string(), true)
    );
}

#[test]
fn a_timeout_is_an_error() {
    let run = CommandRun {
        command: "sleep 200",
        output: "partial",
        exit_code: None,
        timed_out: true,
        timeout_ms: 120_000,
    };
    assert_eq!(
        format_result(&run),
        ("Command timed out after 2m 0s\npartial".to_string(), true)
    );
}

#[test]
fn blank_lines_inside_the_output_stay() {
    assert_eq!(strip_empty_lines("a\n\nb\n"), "a\n\nb");
    assert_eq!(strip_empty_lines(" \n \n"), "");
}

#[test]
fn background_result_names_the_session() {
    assert!(background_message("7").starts_with("Command running in background with ID: 7."));
}

#[test]
fn a_background_cd_is_said_not_to_carry_over() {
    assert!(changes_directory("cd crates/foo && cargo watch"));
    assert!(changes_directory("(pushd /tmp; make)"));
    assert!(changes_directory("make;popd"));
    assert!(!changes_directory("cargo run --bin cdk"));
    assert!(!changes_directory("echo abcd"));
    assert_eq!(
        background_cwd_note("/w"),
        "Session cwd remains /w; directory changes made by the backgrounded command do not apply to subsequent commands."
    );
}

#[test]
fn description_says_when_the_directory_carries_over() {
    let text = description(&["Bash"], /*background*/ true);
    assert!(!text.contains("The working directory persists between commands"));
    assert!(text.contains(
        "The working directory carries over to the next command while it stays inside the project directory"
    ));
    assert!(text.contains("does not carry over"));
}

#[test]
fn description_points_only_to_offered_tools_and_has_no_attribution() {
    let text = description(&["Bash", "Read", "Edit", "Write"], true);
    assert!(text.contains("Read files: Use Read (NOT cat/head/tail)"));
    assert!(!text.contains("Use Glob"));
    assert!(!text.contains("TodoWrite"));
    assert!(text.contains("run_in_background"));
    assert!(!text.contains("Co-Authored-By"));
    assert!(!text.contains("Claude Code"));

    let without_background = description(&["Bash"], false);
    assert!(!without_background.contains("run_in_background"));
    assert!(!without_background.contains("Read files"));
}

#[test]
fn a_command_moved_to_the_background_reports_its_id_and_what_it_wrote() {
    assert_eq!(
        moved_to_background_message("1000", 120_000, "\nbuilding\n\n"),
        "Command did not complete within its 2m 0s timeout and was moved to the background with ID: 1000. It is still running. Read its further output with write_stdin, passing session_id 1000 and empty chars.\nOutput so far:\nbuilding"
    );
    assert!(
        moved_to_background_message("7", 5_000, "").ends_with("It has written no output so far.")
    );
}

#[test]
fn sleep_is_not_left_in_the_background() {
    assert!(backgrounds_on_timeout("cargo build --release"));
    assert!(backgrounds_on_timeout("FOO=1 sleep 5"));
    assert!(!backgrounds_on_timeout("sleep 600"));
    assert!(!backgrounds_on_timeout("  sleep 1 && echo done"));
}

#[test]
fn cwd_trailer_records_the_directory_after_success_only() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("it's cwd");
    let file = file.to_str().expect("utf-8 path");
    let run = |command: &str| {
        let _ = std::fs::remove_file(file);
        let status = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("{command}{}", cwd_trailer(file)))
            .current_dir(dir.path())
            .stdin(std::process::Stdio::null())
            .status()
            .expect("run sh");
        (status.code(), std::fs::read_to_string(file).ok())
    };

    let (code, recorded) = run("cd /");
    assert_eq!(code, Some(0));
    assert_eq!(recorded.as_deref().and_then(recorded_cwd), Some("/"));

    let (code, recorded) = run("cd / && false");
    assert_eq!(code, Some(1));
    assert_eq!(recorded, None);

    let (code, recorded) = run("cat <<'EOF'\nhi\nEOF");
    assert_eq!(code, Some(0));
    assert!(recorded.is_some());
}

#[test]
fn shell_reset_message_names_the_project() {
    assert_eq!(shell_reset_message("/work"), "Shell cwd was reset to /work");
}

#[test]
fn bash_limits_follow_claude_code_s_environment() {
    use super::BashLimits;
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        }
    };
    assert_eq!(BashLimits::from_env(&env(&[])), BashLimits::default());
    let limits = BashLimits::from_env(&env(&[
        ("BASH_DEFAULT_TIMEOUT_MS", "900000"),
        ("BASH_MAX_TIMEOUT_MS", "300000"),
        ("BASH_MAX_OUTPUT_LENGTH", "999999"),
    ]));
    // The maximum is never below the default, and the output is capped.
    assert_eq!(limits.default_timeout_ms, 900_000);
    assert_eq!(limits.max_timeout_ms, 900_000);
    assert_eq!(limits.max_output_length, Some(150_000));
    assert_eq!(limits.timeout_ms(None), 900_000);
    let invalid = BashLimits::from_env(&env(&[
        ("BASH_DEFAULT_TIMEOUT_MS", "x"),
        ("BASH_MAX_OUTPUT_LENGTH", "0"),
    ]));
    assert_eq!(invalid, BashLimits::default());
    // `k` is thousands; a value with another unit leaves the default.
    let units = BashLimits::from_env(&env(&[
        ("BASH_DEFAULT_TIMEOUT_MS", "60s"),
        ("BASH_MAX_TIMEOUT_MS", "900k"),
        ("BASH_MAX_OUTPUT_LENGTH", "64k"),
    ]));
    assert_eq!(units.default_timeout_ms, DEFAULT_TIMEOUT_MS);
    assert_eq!(units.max_timeout_ms, 900_000);
    assert_eq!(units.max_output_length, Some(64_000));
}

#[test]
fn numeric_environment_variables_take_k_and_no_other_unit() {
    use super::env_integer;
    assert_eq!(env_integer("64000"), Some(64_000));
    assert_eq!(env_integer(" +64k\n"), Some(64_000));
    assert_eq!(env_integer("2K"), Some(2_000));
    for ignored in [
        "", "k", "60s", "5000ms", "1.5k", "64 k", "64kb", "-5", "0x10", "1e3",
    ] {
        assert_eq!(env_integer(ignored), None, "{ignored}");
    }
    assert_eq!(env_integer("18446744073709551615k"), None);
}

#[test]
fn git_instructions_follow_claude_code_s_settings() {
    use super::GitInstructions;
    use serde_json::json;
    let user = json!({"attribution": {"commit": "Signed-off-by: A <a@example.com>"}});
    let project = json!({"includeGitInstructions": false});
    let none = |_: &str| None;
    let git = GitInstructions::from_settings(&[&user], &none);
    assert_eq!(
        git,
        GitInstructions {
            omitted: false,
            commit_attribution: "Signed-off-by: A <a@example.com>".to_string(),
            pr_attribution: String::new(),
        }
    );
    let text = super::description_with(&[], false, &super::BashLimits::default(), &git);
    assert!(text.contains(
        "Create the commit with a message ending with:\n   Signed-off-by: A <a@example.com>"
    ));
    let omitted = GitInstructions::from_settings(&[&user, &project], &none);
    assert!(omitted.omitted);
    assert!(
        !super::description_with(&[], false, &super::BashLimits::default(), &omitted)
            .contains("# Committing changes with git")
    );
    let forced = GitInstructions::from_settings(&[&project], &|_| Some("0".to_string()));
    assert!(!forced.omitted);
    let off = GitInstructions::from_settings(&[&user, &json!({"attribution": false})], &none);
    assert_eq!(off.commit_attribution, "");
}

#[test]
fn some_programs_exit_with_1_as_a_result() {
    use super::exit_code_is_failure;
    assert!(!exit_code_is_failure("grep -r needle src", 1));
    assert!(!exit_code_is_failure("cat a | rg needle", 1));
    assert!(!exit_code_is_failure("[ -f x ]", 1));
    assert!(!exit_code_is_failure("echo 'a && b'; diff a b", 1));
    assert!(exit_code_is_failure("grep needle src", 2));
    assert!(exit_code_is_failure("cd /missing && rg needle .", 1));
    assert!(exit_code_is_failure("ls missing", 1));
    assert!(exit_code_is_failure("grep x f | wc -l", 1));
}

#[test]
fn a_background_start_shows_what_the_command_wrote_so_far() {
    assert_eq!(
        background_message_with_output("7", "\n"),
        background_message("7")
    );
    assert_eq!(
        background_message_with_output("7", "\nREADY\nlistening on 8080\n\n"),
        format!(
            "{}\nOutput so far:\nREADY\nlistening on 8080",
            background_message("7")
        )
    );
}

#[test]
fn the_structured_parameters_are_read_and_checked() {
    let input = BashInput::parse(serde_json::json!({
        "command": "python3",
        "interactive": "true",
        "prefix_rule": ["git", "pull"],
        "additional_permissions": { "network": { "enabled": true } },
    }))
    .expect("valid input");
    assert_eq!(input.interactive, Some(true));
    assert_eq!(
        input.prefix_rule,
        Some(vec!["git".to_string(), "pull".to_string()])
    );
    assert_eq!(
        input.additional_permissions,
        Some(serde_json::json!({ "network": { "enabled": true } }))
    );

    let plain = BashInput::parse(serde_json::json!({
        "command": "ls",
        "prefix_rule": null,
        "additional_permissions": null,
    }))
    .expect("valid input");
    assert_eq!(plain.interactive, None);
    assert_eq!(plain.prefix_rule, None);
    assert_eq!(plain.additional_permissions, None);

    assert_eq!(
        BashInput::parse(serde_json::json!({
            "command": "ls",
            "prefix_rule": "git pull",
            "additional_permissions": true,
        })),
        Err(
            "InputValidationError: Bash failed due to the following issues:\n\
             The parameter `prefix_rule` type is expected as `array` of `string`\n\
             The parameter `additional_permissions` type is expected as `object`"
                .to_string()
        )
    );
    let Err(message) = BashInput::parse(serde_json::json!({ "prefix_rule": ["git", 1] })) else {
        panic!("a missing command and a rule that is not words are refused");
    };
    assert!(
        message.contains("The required parameter `command` is missing"),
        "{message}"
    );
    assert!(
        message.ends_with("The parameter `prefix_rule` type is expected as `array` of `string`"),
        "{message}"
    );
}

#[test]
fn the_description_tells_of_a_terminal_only_where_one_is_offered() {
    let limits = BashLimits::default();
    let git = GitInstructions::default();
    let background = description_with(&[], true, &limits, &git);
    let runs = |offered, interactive| {
        description_for(
            &[],
            BackgroundRuns {
                offered,
                interactive,
            },
            &limits,
            &git,
        )
    };
    assert_eq!(runs(true, false), background);
    assert_eq!(
        runs(false, true),
        description_with(&[], false, &limits, &git)
    );
    let interactive = runs(true, true);
    assert!(interactive.len() > background.len());
    let instruction = interactive
        .find(" - You can use the `interactive` parameter")
        .expect("the instruction on `interactive`");
    assert!(
        interactive
            .find(" - You can use the `run_in_background` parameter")
            .is_some_and(|background| background < instruction)
    );
}

#[test]
fn the_refusal_of_input_names_what_the_model_has() {
    let plain = stdin_closed_message(false);
    assert!(!plain.contains("exec_command"), "{plain}");
    assert!(!plain.contains("interactive"), "{plain}");
    let offered = stdin_closed_message(true);
    assert!(offered.starts_with(&plain), "{offered}");
    assert!(
        offered.ends_with("start it again with Bash and `interactive: true`."),
        "{offered}"
    );
}

fn limits_from(vars: &[(&str, &str)]) -> BashLimits {
    let vars = vars
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect::<std::collections::HashMap<_, _>>();
    BashLimits::from_env(&|name| vars.get(name).cloned())
}

#[test]
fn background_commands_of_an_attended_session_have_no_limit() {
    let limits = BashLimits::default();
    assert_eq!(
        limits.background_default_limit_ms(Attendance::Attended),
        None
    );
    assert_eq!(limits.background_max_limit_ms(Attendance::Attended), None);
    // A `timeout` passed with `run_in_background` has no effect.
    assert_eq!(
        limits.background_limit_ms(Attendance::Attended, Some(60_000.0)),
        None
    );
    assert_eq!(
        limits_from(&[("BASH_DEFAULT_TIMEOUT_MS", "9000000")])
            .background_limit_ms(Attendance::Attended, None),
        None
    );
}

#[test]
fn unattended_background_commands_get_thirty_minutes_or_their_timeout_up_to_two_hours() {
    let limits = BashLimits::default();
    let unattended = Attendance::Unattended;
    assert_eq!(
        limits.background_default_limit_ms(unattended),
        Some(1_800_000)
    );
    assert_eq!(limits.background_max_limit_ms(unattended), Some(7_200_000));
    assert_eq!(
        limits.background_limit_ms(unattended, None),
        Some(1_800_000)
    );
    assert_eq!(
        limits.background_limit_ms(unattended, Some(60_000.0)),
        Some(60_000)
    );
    // Longer than the foreground cap of ten minutes is fine in the background.
    assert_eq!(
        limits.background_limit_ms(unattended, Some(3_600_000.0)),
        Some(3_600_000)
    );
    assert_eq!(
        limits.background_limit_ms(unattended, Some(10_000_000.0)),
        Some(7_200_000)
    );
    for not_a_limit in [0.0, -5.0, 0.5, f64::NAN, f64::INFINITY] {
        assert_eq!(
            limits.background_limit_ms(unattended, Some(not_a_limit)),
            Some(1_800_000),
            "{not_a_limit}"
        );
    }
}

#[test]
fn a_text_prompt_run_defaults_to_ten_minutes() {
    let limits = BashLimits::default();
    let text_prompt = Attendance::UnattendedTextPrompt;
    assert_eq!(
        limits.background_default_limit_ms(text_prompt),
        Some(600_000)
    );
    assert_eq!(limits.background_limit_ms(text_prompt, None), Some(600_000));
    assert_eq!(limits.background_max_limit_ms(text_prompt), Some(7_200_000));
    assert_eq!(
        limits.background_limit_ms(text_prompt, Some(5_400_000.0)),
        Some(5_400_000)
    );
}

#[test]
fn the_environment_only_raises_the_background_limits() {
    // A default timeout above the background default replaces it; one below changes nothing.
    for (value, unattended, text_prompt) in [
        ("300000", 1_800_000, 600_000),
        ("900000", 1_800_000, 900_000),
        ("2400000", 2_400_000, 2_400_000),
    ] {
        let limits = limits_from(&[("BASH_DEFAULT_TIMEOUT_MS", value)]);
        assert_eq!(
            limits.background_default_limit_ms(Attendance::Unattended),
            Some(unattended),
            "{value}"
        );
        assert_eq!(
            limits.background_default_limit_ms(Attendance::UnattendedTextPrompt),
            Some(text_prompt),
            "{value}"
        );
    }
    // An effective ceiling over two hours becomes the background maximum: the larger of
    // the two variables.
    let limits = limits_from(&[("BASH_MAX_TIMEOUT_MS", "10000000")]);
    assert_eq!(
        limits.background_max_limit_ms(Attendance::Unattended),
        Some(10_000_000)
    );
    assert_eq!(
        limits.background_limit_ms(Attendance::Unattended, Some(20_000_000.0)),
        Some(10_000_000)
    );
    let limits = limits_from(&[("BASH_DEFAULT_TIMEOUT_MS", "9000000")]);
    assert_eq!(
        limits.background_max_limit_ms(Attendance::Unattended),
        Some(9_000_000)
    );
    assert_eq!(
        limits.background_default_limit_ms(Attendance::UnattendedTextPrompt),
        Some(9_000_000)
    );
    let limits = limits_from(&[("BASH_MAX_TIMEOUT_MS", "3600000")]);
    assert_eq!(
        limits.background_max_limit_ms(Attendance::Unattended),
        Some(7_200_000)
    );
    // Values Claude Code does not read leave the defaults.
    for invalid in ["", "0", "-5", "abc"] {
        let limits = limits_from(&[
            ("BASH_DEFAULT_TIMEOUT_MS", invalid),
            ("BASH_MAX_TIMEOUT_MS", invalid),
        ]);
        assert_eq!(
            limits.background_default_limit_ms(Attendance::Unattended),
            Some(1_800_000),
            "{invalid:?}"
        );
        assert_eq!(
            limits.background_max_limit_ms(Attendance::Unattended),
            Some(7_200_000),
            "{invalid:?}"
        );
    }
}

#[test]
fn the_stop_notice_names_the_command_as_claude_code_does() {
    assert_eq!(
        background_time_limit_notice("Run the test suite"),
        "Background command \"Run the test suite\" was stopped after reaching its background \
         time limit."
    );
    assert_eq!(
        background_time_limit_note(600_000),
        "In this session a background command is stopped if it is still running 10m 0s after \
         it went to the background (its background time limit)."
    );
}

#[test]
fn the_time_limit_note_goes_before_the_output_so_far() {
    let note = background_time_limit_note(600_000);
    assert_eq!(
        with_note_before_output(&background_message_with_output("7", "READY\n"), &note),
        format!("{}\n{note}\nOutput so far:\nREADY", background_message("7"))
    );
    assert_eq!(
        with_note_before_output(&background_message("7"), &note),
        format!("{}\n{note}", background_message("7"))
    );
}
