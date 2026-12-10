// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The forms in which the harness names a text it took out of the context: `SKILL "<name>"`
//! for the text of a skill, `FOLD "<id>"` for the stretch of the history a fold replaced.
//! Each says what the text is and, by its kind, which tool gives it back (`Skill`,
//! `read_history`); the base instructions teach the model both
//! (`prompts/core/session/tool_names_note.md`). Every text the harness writes takes them
//! from here, so that a form is spelled in one place.

/// How a skill is named where its text is not shown: `SKILL "<name>"`.
pub(crate) fn skill(name: &str) -> String {
    format!(
        codex_prompt_texts::text!("core/references/skill.md"),
        name = name
    )
}

/// The names of `skills` in that form, joined for a sentence.
pub(crate) fn skills(names: &[String]) -> String {
    names
        .iter()
        .map(|name| skill(name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A fold's id: `<namespace>/F<number>`, which the history tools take.
pub(crate) fn fold_id(namespace: &str, number: u64) -> String {
    format!("{namespace}/F{number}")
}

/// How a fold is named: `FOLD "<namespace>/F<number>"`.
pub(crate) fn fold(namespace: &str, number: u64) -> String {
    format!(
        codex_prompt_texts::text!("core/references/fold.md"),
        id = fold_id(namespace, number)
    )
}

/// The id inside `text` when the model gave a tool the whole form, `FOLD "<id>"`, where the
/// tool takes the id; any other text as it is.
pub(crate) fn fold_id_in(text: &str) -> &str {
    fn unquoted(rest: &str) -> &str {
        rest.trim().trim_matches(['"', '\'', '`']).trim()
    }
    let trimmed = text.trim();
    match trimmed.get(..4) {
        Some(kind)
            if kind.eq_ignore_ascii_case("FOLD")
                && trimmed[4..].starts_with([' ', '"'])
                && !unquoted(&trimmed[4..]).is_empty() =>
        {
            unquoted(&trimmed[4..])
        }
        _ => trimmed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn a_skill_and_a_fold_are_named_in_their_forms() {
        assert_eq!(skill("release"), r#"SKILL "release""#);
        assert_eq!(
            skills(&["release".to_string(), "docs:lint".to_string()]),
            r#"SKILL "release", SKILL "docs:lint""#
        );
        assert_eq!(fold_id("0193ab7c", 3), "0193ab7c/F3");
        assert_eq!(fold("0193ab7c", 3), r#"FOLD "0193ab7c/F3""#);
    }

    #[test]
    fn a_tool_given_the_whole_form_reads_the_id_in_it() {
        assert_eq!(fold_id_in(r#"FOLD "0193ab7c/F3""#), "0193ab7c/F3");
        assert_eq!(fold_id_in(r#" fold "F3" "#), "F3");
        assert_eq!(fold_id_in("FOLD 0193ab7c/F3"), "0193ab7c/F3");
        assert_eq!(fold_id_in("0193ab7c/F3"), "0193ab7c/F3");
        assert_eq!(fold_id_in("0193ab7c/120-158"), "0193ab7c/120-158");
        assert_eq!(fold_id_in("FOLD"), "FOLD");
        assert_eq!(fold_id_in("folder/12"), "folder/12");
    }
}
