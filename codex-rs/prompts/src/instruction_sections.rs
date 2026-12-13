// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The sections of a model's instructions, and the user's own text for some of them.
//!
//! A section is a Markdown heading and what follows it up to the next heading of its level or
//! a higher one, so it holds the sections below it. Its id is the heading in lower case with
//! `-` between the words (`## Final answer` is `final-answer`), with `-2`, `-3` added where a
//! heading comes again. What stands before the first heading is the section `intro`.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ops::Range;

/// The id of the text before the first heading.
const INTRO_ID: &str = "intro";

/// A section of a model's instructions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstructionSection {
    pub id: String,
    /// The heading as written, `#` included; empty for the text before the first one.
    pub heading: String,
    /// 1 to 6 as in Markdown; 0 for the text before the first heading.
    pub level: usize,
    /// Where the section is in the instructions, in bytes.
    pub range: Range<usize>,
}

/// The sections of `instructions` in order, each before those it holds.
pub fn instruction_sections(instructions: &str) -> Vec<InstructionSection> {
    let mut sections: Vec<InstructionSection> = Vec::new();
    let mut ids = BTreeSet::new();
    let mut fence: Option<&str> = None;
    let mut offset = 0;
    for line in instructions.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let text = line.trim_end();
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|marker| text.trim_start().starts_with(marker));
        match (fence, marker) {
            (None, Some(marker)) => fence = Some(marker),
            (Some(open), Some(marker)) if open == marker => fence = None,
            _ => {}
        }
        let level = match fence {
            None => heading_level(text),
            Some(_) => None,
        };
        if let Some(level) = level {
            let id = unique_id(&slug(text), &mut ids);
            sections.push(InstructionSection {
                id,
                heading: text.to_string(),
                level,
                range: start..instructions.len(),
            });
        } else if start == 0 {
            sections.push(InstructionSection {
                id: unique_id(INTRO_ID, &mut ids),
                heading: String::new(),
                level: 0,
                range: 0..instructions.len(),
            });
        }
    }
    for index in 0..sections.len() {
        let level = sections[index].level;
        let end = sections[index + 1..]
            .iter()
            .find(|next| level == 0 || next.level <= level)
            .map(|next| next.range.start);
        if let Some(end) = end {
            sections[index].range.end = end;
        }
    }
    sections
}

fn heading_level(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with([' ', '\t'])).then_some(level)
}

fn slug(heading: &str) -> String {
    let words = heading
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    if words.is_empty() {
        "section".to_string()
    } else {
        words.join("-")
    }
}

fn unique_id(base: &str, ids: &mut BTreeSet<String>) -> String {
    let mut id = base.to_string();
    let mut number = 1;
    while !ids.insert(id.clone()) {
        number += 1;
        id = format!("{base}-{number}");
    }
    id
}

/// The user's text for sections of a model's instructions, by section id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstructionOverrides(BTreeMap<String, String>);

impl InstructionOverrides {
    pub fn new(texts: BTreeMap<String, String>) -> Self {
        Self(texts)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// `instructions` with the user's text in place of each section it names, the heading and
    /// the sections below included. An empty text takes the section out. A text for a section
    /// inside one that is replaced, and one for an id these instructions do not have, change
    /// nothing.
    pub fn apply(&self, instructions: &str) -> String {
        if self.is_empty() {
            return instructions.to_string();
        }
        let mut applied = String::with_capacity(instructions.len());
        let mut copied = 0;
        for section in instruction_sections(instructions) {
            let Some(text) = self.0.get(&section.id) else {
                continue;
            };
            if section.range.start < copied {
                continue;
            }
            applied.push_str(&instructions[copied..section.range.start]);
            let original = &instructions[section.range.clone()];
            let text = text.trim();
            if !text.is_empty() {
                applied.push_str(text);
                // The blank lines that set the section off from the next one stay.
                applied.push_str(&original[original.trim_end().len()..]);
            }
            copied = section.range.end;
        }
        applied.push_str(&instructions[copied..]);
        applied
    }
}

#[cfg(test)]
#[path = "instruction_sections_tests.rs"]
mod tests;
