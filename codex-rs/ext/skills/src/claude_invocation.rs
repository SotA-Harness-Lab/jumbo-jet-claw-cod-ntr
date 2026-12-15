// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's expansion of an explicitly invoked skill.
//!
//! A skill invoked as `/<name> <arguments>` (the first text input starts that way) is given to
//! the model as Claude Code gives it: without frontmatter, headed `Base directory for this
//! skill: <dir>`, with `$ARGUMENTS`, `$ARGUMENTS[N]`, `$N`, named arguments,
//! `${CLAUDE_SKILL_DIR}` and `${CLAUDE_SESSION_ID}` replaced. A skill mentioned as `$<name>`
//! keeps its text, apart from `${CLAUDE_SKILL_DIR}` and `${CLAUDE_SESSION_ID}`. Either way a
//! plugin's skill or command gets `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}` and
//! `${user_config.KEY}` filled in. A skill invoked as `/<name>` also runs its shell commands
//! ([`invoked_with_slash`]). Nothing is changed when `CCN_CLAUDE_COMPAT=0`.

use std::path::Path;

use codex_claude_compat::SkillExecutionVariables;
use codex_protocol::user_input::UserInput;

/// Expands `contents`, the `SKILL.md` of the skill `name` at `skill_md_path` on the host,
/// for the turn whose input is `user_input`. `session_id` is the thread's id.
pub(crate) fn expand_explicit_skill(
    contents: String,
    name: &str,
    skill_md_path: &str,
    session_id: &str,
    user_input: &[UserInput],
    variables: &SkillExecutionVariables,
) -> String {
    if !codex_claude_compat::enabled() {
        return contents;
    }
    let skill_dir = Path::new(skill_md_path)
        .parent()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    let arguments = user_input.iter().find_map(|input| match input {
        UserInput::Text { text, .. } => codex_claude_compat::slash_invocation_arguments(text, name),
        _ => None,
    });
    let expanded = match arguments {
        Some(arguments) => {
            codex_claude_compat::render_invoked_skill(&contents, &skill_dir, session_id, arguments)
        }
        None => codex_claude_compat::substitute_skill_variables(&contents, &skill_dir, session_id),
    };
    // A plugin's skill or command may refer to the plugin's install path, data directory and
    // options, filled in after the arguments as in Claude Code.
    codex_claude_compat::substitute_in_plugin_content(
        variables.substitute(expanded),
        Path::new(skill_md_path),
    )
}

/// Whether the skill `name` is invoked as `/<name> <arguments>` in `user_input`, which runs
/// its shell commands and applies its `model` and `effort`, as in Claude Code.
pub(crate) fn invoked_with_slash(name: &str, user_input: &[UserInput]) -> bool {
    codex_claude_compat::enabled()
        && user_input.iter().any(|input| match input {
            UserInput::Text { text, .. } => {
                codex_claude_compat::slash_invocation_arguments(text, name).is_some()
            }
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn text(text: &str) -> UserInput {
        UserInput::Text {
            text: text.to_string(),
            text_elements: Vec::new(),
        }
    }

    #[test]
    fn slash_invocation_renders_like_claude_code() {
        if !codex_claude_compat::enabled() {
            return;
        }
        let expanded = expand_explicit_skill(
            "---\nname: demo\n---\nReview $ARGUMENTS in ${CLAUDE_SESSION_ID} at ${CLAUDE_PROJECT_DIR} with ${CLAUDE_EFFORT}.\n".to_string(),
            "demo",
            "/skills/demo/SKILL.md",
            "thread-1",
            &[text("/demo src/lib.rs")],
            &SkillExecutionVariables {
                project_dir: Some("/work/project".to_string()),
                effort: Some("high".to_string()),
            },
        );
        assert_eq!(
            expanded,
            "Base directory for this skill: /skills/demo\n\nReview src/lib.rs in thread-1 at /work/project with high.\n"
        );
    }

    #[test]
    fn plugin_skill_gets_the_plugin_root() {
        if !codex_claude_compat::enabled() {
            return;
        }
        let tmp = tempfile::TempDir::new().expect("temp dir");
        let root = tmp.path().join("demo");
        std::fs::create_dir_all(root.join(".claude-plugin")).expect("create");
        std::fs::write(
            root.join(".claude-plugin/plugin.json"),
            r#"{"name": "demo"}"#,
        )
        .expect("write");
        let skill_md = root.join("skills/review/SKILL.md");
        let expanded = expand_explicit_skill(
            "---\nname: review\n---\nRun ${CLAUDE_PLUGIN_ROOT}/bin/check $ARGUMENTS.\n".to_string(),
            "demo:review",
            &skill_md.to_string_lossy(),
            "thread-1",
            &[text("/demo:review src")],
            &SkillExecutionVariables::default(),
        );
        assert_eq!(
            expanded,
            format!(
                "Base directory for this skill: {}\n\nRun {}/bin/check src.\n",
                root.join("skills/review").display(),
                root.display()
            )
        );
    }

    #[test]
    fn only_a_slash_invocation_runs_the_skill() {
        if !codex_claude_compat::enabled() {
            return;
        }
        assert!(invoked_with_slash("demo", &[text("/demo src")]));
        assert!(!invoked_with_slash("demo", &[text("use $demo here")]));
        assert!(!invoked_with_slash("demo", &[text("/demonstrate")]));
    }

    #[test]
    fn mention_keeps_the_text_but_replaces_skill_variables() {
        if !codex_claude_compat::enabled() {
            return;
        }
        let contents = "---\nname: demo\n---\nRun ${CLAUDE_SKILL_DIR}/x.sh on $ARGUMENTS.\n";
        assert_eq!(
            expand_explicit_skill(
                contents.to_string(),
                "demo",
                "/skills/demo/SKILL.md",
                "thread-1",
                &[text("use $demo here")],
                &SkillExecutionVariables::default(),
            ),
            "---\nname: demo\n---\nRun /skills/demo/x.sh on $ARGUMENTS.\n"
        );
    }
}
