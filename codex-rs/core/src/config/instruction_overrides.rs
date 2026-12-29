// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The user's own text for sections of a model's instructions: `$CODEX_HOME/prompt-sections/`
//! holds a file `<section id>.md` for each. They are read with the configuration, so a session
//! has those of its start, and a resumed one keeps the instructions it was recorded with.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use codex_prompts::InstructionOverrides;
use codex_prompts::render_model_instructions;
use codex_protocol::models::BaseInstructionsProvenance;
use codex_protocol::openai_models::ModelInfo;

use super::Config;

/// The directory's name in `$CODEX_HOME`.
pub const PROMPT_SECTIONS_DIR: &str = "prompt-sections";

impl Config {
    /// The instructions of `model_info`, with the user's text for sections of them. The
    /// instructions the user gave whole, which the model then carries, are left as they are.
    pub fn model_instructions(&self, model_info: &ModelInfo) -> String {
        let instructions = render_model_instructions(model_info);
        if self.base_instructions.is_some()
            && !matches!(
                self.base_instructions_provenance,
                Some(BaseInstructionsProvenance::Model { .. })
            )
        {
            return instructions;
        }
        self.instruction_overrides.apply(&instructions)
    }
}

/// Reads the directory. A missing one means no overrides; a file that cannot be read is
/// reported and leaves its section as the model has it.
pub(super) fn load(codex_home: &Path, warnings: &mut Vec<String>) -> InstructionOverrides {
    let dir = codex_home.join(PROMPT_SECTIONS_DIR);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return InstructionOverrides::default();
        }
        Err(err) => {
            warnings.push(format!("Ignoring \"{}\": {err}", dir.display()));
            return InstructionOverrides::default();
        }
    };
    let mut texts = BTreeMap::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none_or(|extension| extension != "md") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                texts.insert(id.to_string(), text);
            }
            Err(err) => warnings.push(format!("Ignoring \"{}\": {err}", path.display())),
        }
    }
    InstructionOverrides::new(texts)
}

#[cfg(test)]
#[path = "instruction_overrides_tests.rs"]
mod tests;
