// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's built-in subagents `Explore` and `Plan`, as subagent files: written where
//! Codex reads its own copy of them, they go through the same loading as the user's, below
//! every other agent of the same name. Their prompts, descriptions and tool lists are Claude
//! Code's; `Explore` runs on the model `opus` stands for (Claude Code's documentation, for a
//! Claude subscription), `Plan` on the parent's.

const EXPLORE_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/builtin_agents/explore_description.md");

const EXPLORE_PROMPT: &str =
    codex_prompt_texts::text!("claude-compat/builtin_agents/explore_prompt.md");

const PLAN_DESCRIPTION: &str =
    codex_prompt_texts::text!("claude-compat/builtin_agents/plan_description.md");

const PLAN_PROMPT: &str = codex_prompt_texts::text!("claude-compat/builtin_agents/plan_prompt.md");

/// The tools neither agent may use.
const DISALLOWED_TOOLS: &str = "Agent, ExitPlanMode, Edit, Write, NotebookEdit";

/// The built-in agents as subagent files: each file's name and its contents.
pub fn builtin_agent_files() -> Vec<(&'static str, String)> {
    vec![
        (
            "Explore.md",
            agent_file("Explore", EXPLORE_DESCRIPTION, Some("opus"), EXPLORE_PROMPT),
        ),
        (
            "Plan.md",
            agent_file("Plan", PLAN_DESCRIPTION, /*model*/ None, PLAN_PROMPT),
        ),
    ]
}

fn agent_file(name: &str, description: &str, model: Option<&str>, prompt: &str) -> String {
    let quoted = |text: &str| serde_json::Value::String(text.to_string()).to_string();
    let mut file = format!(
        "---\nname: {name}\ndescription: {}\ndisallowedTools: {DISALLOWED_TOOLS}\n",
        quoted(description)
    );
    if let Some(model) = model {
        file.push_str(&format!("model: {model}\n"));
    }
    file.push_str("omitClaudeMd: true\n---\n\n");
    file.push_str(prompt);
    file.push('\n');
    file
}

#[cfg(test)]
#[path = "builtin_agents_tests.rs"]
mod tests;
