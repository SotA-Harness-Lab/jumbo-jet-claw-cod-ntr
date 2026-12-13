// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;

const INSTRUCTIONS: &str = "You are an agent.\n\n# Personality\n\nBe kind.\n\n## Writing style\n\nShort.\n\n```sh\n# not a heading\n```\n\n# Working with the user\n\nListen.\n\n## Writing style\n\nPlain.\n";

fn overrides(texts: &[(&str, &str)]) -> InstructionOverrides {
    InstructionOverrides::new(
        texts
            .iter()
            .map(|(id, text)| (id.to_string(), text.to_string()))
            .collect(),
    )
}

#[test]
fn sections_have_ids_and_hold_the_sections_below_them() {
    let sections = instruction_sections(INSTRUCTIONS)
        .into_iter()
        .map(|section| {
            let text = INSTRUCTIONS[section.range].trim_end();
            let last = text.lines().last().unwrap_or_default().to_string();
            (section.id, section.heading, section.level, last)
        })
        .collect::<Vec<_>>();
    let expected = [
        ("intro", "", 0, "You are an agent."),
        ("personality", "# Personality", 1, "```"),
        ("writing-style", "## Writing style", 2, "```"),
        (
            "working-with-the-user",
            "# Working with the user",
            1,
            "Plain.",
        ),
        ("writing-style-2", "## Writing style", 2, "Plain."),
    ]
    .map(|(id, heading, level, last)| {
        (id.to_string(), heading.to_string(), level, last.to_string())
    });
    assert_eq!(sections, expected);
    assert_eq!(instruction_sections(""), Vec::new());
}

#[test]
fn a_section_is_replaced_in_place() {
    assert_eq!(
        overrides(&[("writing-style", "## Style\n\nLong.\n\n\n")]).apply(INSTRUCTIONS),
        INSTRUCTIONS.replace(
            "## Writing style\n\nShort.\n\n```sh\n# not a heading\n```\n",
            "## Style\n\nLong.\n"
        )
    );
    assert_eq!(
        overrides(&[("writing-style-2", "Last.")]).apply(INSTRUCTIONS),
        INSTRUCTIONS.replace("## Writing style\n\nPlain.\n", "Last.\n")
    );
}

#[test]
fn an_empty_text_removes_the_section_and_an_outer_one_wins() {
    assert_eq!(
        overrides(&[("personality", " \n"), ("writing-style", "ignored")]).apply(INSTRUCTIONS),
        "You are an agent.\n\n# Working with the user\n\nListen.\n\n## Writing style\n\nPlain.\n"
    );
}

#[test]
fn nothing_changes_without_a_matching_section() {
    assert_eq!(
        overrides(&[("no-such-section", "text")]).apply(INSTRUCTIONS),
        INSTRUCTIONS
    );
    assert_eq!(
        InstructionOverrides::default().apply(INSTRUCTIONS),
        INSTRUCTIONS
    );
}
