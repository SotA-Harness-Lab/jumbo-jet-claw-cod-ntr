// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's subagents given on the command line (`--agents`), and a session that runs
//! as one subagent (`--agent`, else the `agent` setting): the session takes the subagent's
//! prompt, model, tools and memory, as Claude Code's main thread does.

use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

use codex_claude_compat::Subagent;
use serde_json::Map;
use serde_json::Value;

use crate::config::Config;
use crate::session::turn_context::TurnContext;

/// The subagent a whole session runs as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaudeSessionAgent {
    /// The subagent's name, which is also its agent role's.
    pub name: String,
    /// The developer instructions the session had before the subagent's took their place,
    /// which an agent it starts, other than a fork, is given instead.
    pub(crate) instructions_before: Option<String>,
    /// The subagent's `initialPrompt`: what a new session submits as its first turn, before
    /// any prompt the user gave.
    pub(crate) initial_prompt: Option<String>,
}

impl Config {
    /// The first prompt of a new session started with `prompt`: the `initialPrompt` of the
    /// subagent the session runs as, then `prompt`, as Claude Code joins them; `prompt` itself
    /// without such a subagent.
    pub fn claude_first_prompt(&self, prompt: Option<String>) -> Option<String> {
        let Some(initial) = self
            .claude_session_agent
            .as_ref()
            .and_then(|agent| agent.initial_prompt.as_deref())
        else {
            return prompt;
        };
        Some(match prompt.filter(|prompt| !prompt.is_empty()) {
            Some(prompt) => format!("{initial}\n\n{prompt}"),
            None => initial.to_string(),
        })
    }

    /// Whether the subagent the session runs as has an `initialPrompt`.
    pub fn has_claude_initial_prompt(&self) -> bool {
        self.claude_session_agent
            .as_ref()
            .is_some_and(|agent| agent.initial_prompt.is_some())
    }
}

/// `--agent` and `--agents` of this process.
#[derive(Debug, Default)]
struct CliAgents {
    agent: Option<String>,
    dir: Option<PathBuf>,
}

static CLI_AGENTS: OnceLock<CliAgents> = OnceLock::new();

/// The most problems an invalid `--agents` value lists.
const MAX_PROBLEMS: usize = 20;

/// Holds the subagents `--agents` gave while the session runs: they are kept as subagent
/// files in a temporary directory, which goes when this is dropped.
#[derive(Debug)]
pub struct ClaudeCliAgents {
    _dir: Option<tempfile::TempDir>,
}

/// Takes `--agent` and `--agents` for every session this process starts. `agents` is a
/// JSON object of names to definitions, or, where `allow_file` (a run nobody attends, as
/// `claude -p`), the path of a file holding one. An invalid value is refused with Claude
/// Code's message, before any session starts.
pub fn start_claude_cli_agents(
    agent: Option<String>,
    agents: Option<&str>,
    allow_file: bool,
) -> Result<ClaudeCliAgents, String> {
    let dir = match agents {
        Some(value) => Some(write_agent_files(&read_agents(value, allow_file)?)?),
        None => None,
    };
    let _ = CLI_AGENTS.set(CliAgents {
        agent: agent
            .map(|agent| agent.trim().to_string())
            .filter(|agent| !agent.is_empty()),
        dir: dir.as_ref().map(|dir| dir.path().to_path_buf()),
    });
    Ok(ClaudeCliAgents { _dir: dir })
}

/// The agent `--agent` names.
pub(crate) fn cli_agent() -> Option<&'static str> {
    CLI_AGENTS.get()?.agent.as_deref()
}

/// The directory holding the subagents of `--agents`.
pub(crate) fn cli_agents_dir() -> Option<&'static Path> {
    CLI_AGENTS.get()?.dir.as_deref()
}

/// Whether `path` is the file of a subagent `--agents` gave, which the user wrote as much as
/// their own `~/.claude/agents`.
pub(crate) fn is_cli_agent_file(path: &Path) -> bool {
    cli_agents_dir().is_some_and(|dir| path.starts_with(dir))
}

/// The definitions of an `--agents` value, checked as Claude Code checks them.
fn read_agents(value: &str, allow_file: bool) -> Result<Map<String, Value>, String> {
    let trimmed = value.trim();
    let invalid_json = |err: serde_json::Error| invalid(vec![format!("invalid JSON: {err}")]);
    let parsed = if trimmed.starts_with('{') {
        serde_json::from_str::<Value>(trimmed).map_err(invalid_json)?
    } else if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
        parsed
    } else {
        // What is neither an object nor JSON is the path of a file.
        if !allow_file {
            return Err(
                "`--agents` takes a JSON object, or a file path only with `jjcn exec`".to_string(),
            );
        }
        let contents = std::fs::read_to_string(trimmed).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                format!("`--agents` file not found: {trimmed}")
            } else {
                format!("cannot read the `--agents` file \"{trimmed}\": {err}")
            }
        })?;
        serde_json::from_str::<Value>(&contents).map_err(invalid_json)?
    };
    let Value::Object(definitions) = parsed else {
        return Err(invalid(vec![
            "expected an object of agent names to definitions".to_string(),
        ]));
    };
    let mut problems = definitions
        .iter()
        .flat_map(|(name, definition)| definition_problems(name, definition))
        .collect::<Vec<_>>();
    if problems.is_empty() {
        problems = definitions
            .keys()
            .filter(|name| name.starts_with('-'))
            .map(|name| format!("{name}: agent names must not start with '-'"))
            .collect();
    }
    if problems.is_empty() {
        Ok(definitions)
    } else {
        Err(invalid(problems))
    }
}

/// Claude Code's message for an invalid `--agents` value, its first problems listed.
fn invalid(mut problems: Vec<String>) -> String {
    let more = problems.len().saturating_sub(MAX_PROBLEMS);
    problems.truncate(MAX_PROBLEMS);
    if more > 0 {
        problems.push(format!("…and {more} more"));
    }
    format!("Invalid --agents configuration:\n{}", problems.join("\n"))
}

/// What does not match Claude Code's schema for a subagent given on the command line.
fn definition_problems(name: &str, definition: &Value) -> Vec<String> {
    let Value::Object(fields) = definition else {
        return vec![format!("{name}: expected an object")];
    };
    let mut problems = Vec::new();
    let mut problem =
        |field: &str, message: &str| problems.push(format!("{name}.{field}: {message}"));
    let is_string = |value: &Value| value.is_string();
    let is_strings = |value: &Value| {
        value
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string))
    };
    match fields.get("description") {
        None => problem("description", "Required"),
        Some(Value::String(text)) if text.is_empty() => {
            problem("description", "Description cannot be empty");
        }
        Some(Value::String(_)) => {}
        Some(_) => problem("description", "Expected string"),
    }
    match fields.get("prompt") {
        None => problem("prompt", "Required"),
        Some(value) if !is_string(value) => problem("prompt", "Expected string"),
        Some(_) => {}
    }
    for field in ["tools", "disallowedTools", "skills"] {
        if fields.get(field).is_some_and(|value| !is_strings(value)) {
            problem(field, "Expected array of strings");
        }
    }
    match fields.get("model") {
        Some(Value::String(model)) if model.trim().is_empty() => {
            problem("model", "Model cannot be empty");
        }
        Some(value) if !is_string(value) => problem("model", "Expected string"),
        _ => {}
    }
    if fields
        .get("effort")
        .is_some_and(|value| !value.is_string() && !value.is_i64() && !value.is_u64())
    {
        problem("effort", "Expected string or integer");
    }
    for field in ["permissionMode", "initialPrompt"] {
        if fields.get(field).is_some_and(|value| !is_string(value)) {
            problem(field, "Expected string");
        }
    }
    if fields
        .get("maxTurns")
        .is_some_and(|value| value.as_u64().is_none_or(|turns| turns == 0))
    {
        problem("maxTurns", "Expected positive integer");
    }
    if fields.get("memory").is_some_and(|value| {
        value
            .as_str()
            .and_then(codex_claude_compat::AgentMemoryScope::parse)
            .is_none()
    }) {
        problem("memory", "Expected 'user' | 'project' | 'local'");
    }
    for field in ["background", "omitClaudeMd"] {
        if fields.get(field).is_some_and(|value| !value.is_boolean()) {
            problem(field, "Expected boolean");
        }
    }
    if fields
        .get("isolation")
        .is_some_and(|value| value.as_str() != Some("worktree"))
    {
        problem("isolation", "Expected 'worktree'");
    }
    if fields
        .get("mcpServers")
        .is_some_and(|value| !value.is_array())
    {
        problem("mcpServers", "Expected array");
    }
    if fields.get("hooks").is_some_and(|value| !value.is_object()) {
        problem("hooks", "Expected object");
    }
    problems
}

/// Writes each definition as the subagent file it amounts to, in a new temporary
/// directory: its fields as the frontmatter (JSON being YAML too) and its prompt as the body.
fn write_agent_files(definitions: &Map<String, Value>) -> Result<tempfile::TempDir, String> {
    let dir = tempfile::Builder::new()
        .prefix("jjcn-agents-")
        .tempdir()
        .map_err(|err| format!("cannot keep the subagents of `--agents`: {err}"))?;
    for (index, (name, definition)) in definitions.iter().enumerate() {
        std::fs::write(
            dir.path().join(format!("{index:04}.md")),
            agent_file(name, definition),
        )
        .map_err(|err| format!("cannot keep the subagent \"{name}\" of `--agents`: {err}"))?;
    }
    Ok(dir)
}

/// The subagent file of a definition of `--agents`.
fn agent_file(name: &str, definition: &Value) -> String {
    let mut file = format!("---\nname: {}\n", Value::String(name.to_string()));
    let mut prompt = "";
    if let Value::Object(fields) = definition {
        for (field, value) in fields {
            if field == "prompt" {
                prompt = value.as_str().unwrap_or_default();
                continue;
            }
            if field == "name" {
                continue;
            }
            file.push_str(&format!("{field}: {value}\n"));
        }
    }
    file.push_str("---\n\n");
    file.push_str(prompt);
    file.push('\n');
    file
}

/// Runs the session `config` belongs to as the subagent `name`, as Claude Code runs its
/// main thread: the subagent's prompt (unless empty) takes the place of the developer
/// instructions, with its memory after it; its model is used unless the command line named
/// one (`model_given`); its effort and compaction window apply as for any agent it would
/// start; its tools are applied each turn. An agent that is not found is reported in the log
/// and the session runs as it would without one.
pub(crate) async fn apply_session_agent(config: &mut Config, name: &str, model_given: bool) {
    let Some(role) = config.agent_roles.get(name).cloned() else {
        tracing::warn!(
            "agent {name:?} not found; available agents: {}; using default behavior",
            config
                .agent_roles
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
        return;
    };
    let Some(subagent) = crate::tools::claude::role_subagent(&role) else {
        tracing::warn!("agent {name:?} is not a Claude Code subagent; using default behavior");
        return;
    };
    let before = config.developer_instructions.clone();
    if let Err(err) = crate::agent::role::apply_role_to_config(config, Some(name)).await {
        tracing::warn!("cannot run the session as agent {name:?}: {err}");
        return;
    }
    let memory = crate::tools::claude::subagent_memory(config, name, &subagent).await;
    let mut instructions = subagent.prompt.clone();
    if let Some(memory) = &memory {
        crate::tools::claude::make_memory_writable(config, &memory.dir);
        if instructions.is_empty() {
            instructions = before.clone().unwrap_or_default();
        }
        instructions = join_instructions(&instructions, &memory.instructions);
    }
    // A client that loaded the configuration itself sends the agent's instructions back.
    let sent_back = before
        .as_deref()
        .filter(|_| !instructions.is_empty())
        .and_then(|before| before.strip_prefix(instructions.as_str()))
        .map(|rest| rest.trim_start().to_string());
    let instructions_before = match sent_back {
        Some(rest) => {
            config.developer_instructions.clone_from(&before);
            Some(rest).filter(|rest| !rest.is_empty())
        }
        None => {
            if !instructions.is_empty() {
                config.developer_instructions = Some(instructions);
            }
            before
        }
    };
    if !model_given
        && let Some(model) =
            session_agent_model(&config.mod_config.hooks, subagent.model.as_deref())
    {
        config.model = Some(model);
    }
    config.claude_session_agent = Some(ClaudeSessionAgent {
        name: name.to_string(),
        instructions_before,
        initial_prompt: subagent.initial_prompt.clone(),
    });
}

/// `first` followed by `second`, as Claude Code joins a prompt and the memory after it.
fn join_instructions(first: &str, second: &str) -> String {
    if first.is_empty() {
        second.to_string()
    } else {
        format!("{first}\n\n{second}")
    }
}

/// The Codex model for a subagent's `model`, mapped by `[hooks.models]` of `ccn-config.toml`;
/// `None` for `inherit` or a model the table does not map.
fn session_agent_model(
    hooks: &codex_claude_compat::HooksModConfig,
    model: Option<&str>,
) -> Option<String> {
    let model = model.map(str::trim).filter(|model| !model.is_empty())?;
    if model.eq_ignore_ascii_case("inherit") {
        return None;
    }
    hooks.model_for(Some(model)).map(str::to_string)
}

/// The subagent definition of the agent the session runs as.
pub(crate) fn session_subagent(config: &Config) -> Option<Subagent> {
    let agent = config.claude_session_agent.as_ref()?;
    let role = crate::agent::role::resolve_role_config(config, &agent.name)?;
    crate::tools::claude::role_subagent(role)
}

/// The agent types a turn of the session's own agent may start (`Agent(<type>, ...)` in its
/// `tools`); `None` when it may start any, and in any agent the session starts, where
/// Claude Code ignores the list.
pub(crate) fn turn_allowed_agent_types(turn: &TurnContext) -> Option<Vec<String>> {
    if turn.session_source.is_non_root_agent() {
        return None;
    }
    session_subagent(&turn.config)?.allowed_agent_types
}

#[cfg(test)]
#[path = "claude_session_agent_tests.rs"]
mod tests;
