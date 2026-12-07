// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: prompts live in prompts/

//! Select the standalone search instructions for the current step's model.

// Keep examples and usage hints for these models, including provider-qualified IDs.
const STANDARD_PROMPT_MODELS: &[&str] = &[
    "gpt-5.6-luna",
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-6-astra",
    "gpt-6-luna",
    "gpt-6-sol",
    "gpt-6.1-sol",
    "gpt-6.1-terra",
];

pub(crate) fn web_run_description(
    model_slug: Option<&str>,
    supports_literature_search: bool,
) -> &'static str {
    let slug = model_slug.unwrap_or_default();
    if STANDARD_PROMPT_MODELS
        .iter()
        .any(|&name| slug.contains(name))
    {
        return codex_prompt_texts::text!("ext/web-search/web_run_description.md");
    }
    if supports_literature_search {
        concat!(
            codex_prompt_texts::text!("ext/web-search/web_run_compact_description.md"),
            "\n## Literature search guidance\n",
            codex_prompt_texts::text!("ext/web-search/literature_search_guidance.md"),
        )
    } else {
        codex_prompt_texts::text!("ext/web-search/web_run_compact_description.md")
    }
}

#[cfg(test)]
#[path = "description_tests.rs"]
mod tests;
