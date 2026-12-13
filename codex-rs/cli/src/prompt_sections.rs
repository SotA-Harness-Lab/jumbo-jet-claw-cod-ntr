// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `jjcn debug prompt-sections [<ID>]`: the sections of a model's instructions, by the ids the
//! files in `$CODEX_HOME/prompt-sections/` are named after, or the text of one of them as the
//! model has it, to start such a file from.

use std::fmt::Write as _;

use codex_prompts::InstructionOverrides;
use codex_prompts::instruction_sections;

/// A table of the sections, tab-separated: the id, what became of the section, its heading.
/// After it, a line for each file that names no section of these instructions.
pub(crate) fn list(instructions: &str, overrides: &InstructionOverrides) -> String {
    let sections = instruction_sections(instructions);
    let mut out = String::from("id\tstate\theading\n");
    let mut replaced_until = 0;
    for section in &sections {
        let inside_replaced = section.range.start < replaced_until;
        let state = if inside_replaced {
            "in a replaced section"
        } else if overrides.contains(&section.id) {
            replaced_until = section.range.end;
            "replaced"
        } else {
            "-"
        };
        let _ = writeln!(out, "{}\t{state}\t{}", section.id, section.heading);
    }
    for id in overrides.ids() {
        if !sections.iter().any(|section| section.id == id) {
            let _ = writeln!(out, "{id}\tnot in this model's instructions\t");
        }
    }
    out
}

/// The text of the section `id`.
pub(crate) fn text<'a>(instructions: &'a str, id: &str) -> Option<&'a str> {
    instruction_sections(instructions)
        .into_iter()
        .find(|section| section.id == id)
        .map(|section| instructions[section.range].trim_end())
}

#[cfg(test)]
#[path = "prompt_sections_tests.rs"]
mod tests;
