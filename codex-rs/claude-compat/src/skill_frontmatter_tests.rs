// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::SkillFrontmatter;
use super::skill_frontmatter;

fn user_invocable(frontmatter: &str) -> bool {
    skill_frontmatter(&format!("---\n{frontmatter}\n---\nBody\n")).user_invocable
}

#[test]
fn a_true_value_keeps_a_skill_user_invocable() {
    assert_eq!(user_invocable("name: demo"), true);
    assert_eq!(user_invocable("user-invocable: true"), true);
    assert_eq!(user_invocable("user-invocable: \"true\""), true);
    assert_eq!(user_invocable("user-invocable: false"), false);
    assert_eq!(user_invocable("user-invocable: yes"), true);
    assert_eq!(user_invocable("user-invocable: maybe"), false);
    assert_eq!(user_invocable("user-invocable:"), false);
    assert_eq!(
        skill_frontmatter("No frontmatter\n"),
        SkillFrontmatter::default()
    );
}

#[test]
fn the_argument_hint_is_read_as_text() {
    let hint = |frontmatter: &str| {
        skill_frontmatter(&format!("---\n{frontmatter}\n---\nBody\n")).argument_hint
    };
    assert_eq!(hint("name: demo"), None);
    assert_eq!(hint("argument-hint: <file>"), Some("<file>".to_string()));
    assert_eq!(hint("argument-hint: 42"), Some("42".to_string()));
    assert_eq!(
        hint("argument-hint: [filename] [format]"),
        Some("[filename] [format]".to_string())
    );
    // YAML reads this as a list holding a map; it is shown as written.
    assert_eq!(
        hint("argument-hint: [topic: foo | bar]"),
        Some("[topic: foo | bar]".to_string())
    );
    assert_eq!(hint("argument-hint:"), None);
}

#[test]
fn the_argument_names_are_read_in_order() {
    let names = |frontmatter: &str| {
        skill_frontmatter(&format!("---\n{frontmatter}\n---\nBody\n")).argument_names
    };
    assert_eq!(names("name: demo"), Vec::<String>::new());
    assert_eq!(names("arguments: file mode"), vec!["file", "mode"]);
    assert_eq!(names("arguments: [file, mode]"), vec!["file", "mode"]);
}

#[test]
fn paths_are_read_as_a_rule_reads_them() {
    let paths =
        |frontmatter: &str| skill_frontmatter(&format!("---\n{frontmatter}\n---\nBody\n")).paths;
    assert_eq!(paths("name: demo"), None);
    assert_eq!(
        paths("paths: src/**/*.rs, docs/*.md"),
        Some(vec!["src/**/*.rs".to_string(), "docs/*.md".to_string()])
    );
    assert_eq!(
        paths("paths:\n  - \"apps/web/**\""),
        Some(vec!["apps/web".to_string()])
    );
    // A skill for every file is offered from the start.
    assert_eq!(paths("paths: \"**\""), None);
}

#[test]
fn a_forked_skill_names_its_agent_model_and_effort() {
    let read = |frontmatter: &str| skill_frontmatter(&format!("---\n{frontmatter}\n---\nBody\n"));
    let forked = read("context: fork\nagent: Explore\nmodel: sonnet\neffort: high");
    assert_eq!(
        (
            forked.context_fork,
            forked.agent,
            forked.model,
            forked.effort
        ),
        (
            true,
            Some("Explore".to_string()),
            Some("sonnet".to_string()),
            Some("high".to_string())
        )
    );
    let inline = read("context: inline\nmodel: inherit\neffort: extreme");
    assert_eq!(
        (
            inline.context_fork,
            inline.agent,
            inline.model,
            inline.effort
        ),
        (false, None, None, None)
    );
}

#[test]
fn allowed_tools_are_split_as_claude_code_splits_them() {
    let allowed = |frontmatter: &str| {
        skill_frontmatter(&format!("---\n{frontmatter}\n---\nBody\n")).allowed_tools
    };
    assert_eq!(allowed("name: demo"), Vec::<String>::new());
    assert_eq!(
        allowed("allowed-tools: Read, Grep Bash(git add *)"),
        vec![
            "Read".to_string(),
            "Grep".to_string(),
            "Bash(git add *)".to_string()
        ]
    );
    assert_eq!(
        allowed("allowed-tools:\n  - Read\n  - Bash(npm run test, npm run lint)"),
        vec![
            "Read".to_string(),
            "Bash(npm run test, npm run lint)".to_string()
        ]
    );
}

#[test]
fn booleans_take_claude_code_s_spellings() {
    for (value, invocable) in [
        ("yes", true),
        ("No", false),
        ("ON", true),
        ("0", false),
        ("1", true),
    ] {
        let frontmatter = super::skill_frontmatter(&format!(
            "---\nname: s\nuser-invocable: {value}\n---\nDo.\n"
        ));
        assert_eq!(frontmatter.user_invocable, invocable, "{value}");
    }
}

#[test]
fn shell_and_background_are_read() {
    let read = |frontmatter: &str| {
        let read = skill_frontmatter(&format!("---\n{frontmatter}\n---\nBody\n"));
        (read.shell, read.background)
    };
    assert_eq!(read("name: demo"), (None, None));
    assert_eq!(
        read("shell: PowerShell\nbackground: false"),
        (Some("powershell".to_string()), Some(false))
    );
    assert_eq!(
        read("shell: bash\nbackground: yes"),
        (Some("bash".to_string()), Some(true))
    );
    // An unknown shell is Bash's; a background that is no boolean is the default.
    assert_eq!(read("shell: fish\nbackground: later"), (None, None));
}
