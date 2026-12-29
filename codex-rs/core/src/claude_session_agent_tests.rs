// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::agent_file;
use super::apply_session_agent;
use super::read_agents;
use crate::config::AgentRoleConfig;
use crate::config::Config;

#[test]
fn agents_given_as_json_are_checked_as_claude_code_checks_them() {
    let agents = read_agents(
        r#"{"reviewer": {"description": "Reviews code", "prompt": "Review.", "tools": ["Read"]}}"#,
        /*allow_file*/ false,
    )
    .expect("valid");
    assert_eq!(agents.keys().collect::<Vec<_>>(), vec!["reviewer"]);
    // An empty prompt is accepted.
    assert!(read_agents(r#"{"bare": {"description": "d", "prompt": ""}}"#, false).is_ok());

    let err = read_agents(r#"{"x": {"prompt": "p", "maxTurns": 0}}"#, false).unwrap_err();
    assert_eq!(
        err,
        "Invalid --agents configuration:\nx.description: Required\nx.maxTurns: Expected positive integer"
    );
    let err = read_agents("{not json", false).unwrap_err();
    assert!(
        err.starts_with("Invalid --agents configuration:\ninvalid JSON: "),
        "{err}"
    );
    let err = read_agents(r#"{"-x": {"description": "d", "prompt": "p"}}"#, false).unwrap_err();
    assert_eq!(
        err,
        "Invalid --agents configuration:\n-x: agent names must not start with '-'"
    );
    let many = (0..25)
        .map(|index| format!(r#""a{index}": {{"prompt": "p"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let err = read_agents(&format!("{{{many}}}"), false).unwrap_err();
    assert!(err.ends_with("\n…and 5 more"), "{err}");
}

#[test]
fn a_file_of_agents_is_read_only_where_allowed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("agents.json");
    std::fs::write(&path, r#"{"w": {"description": "d", "prompt": "p"}}"#).expect("write");
    let path = path.to_string_lossy().into_owned();
    assert_eq!(
        read_agents(&path, /*allow_file*/ false).unwrap_err(),
        "`--agents` takes a JSON object, or a file path only with `jjcn exec`"
    );
    assert!(read_agents(&path, /*allow_file*/ true).is_ok());
    let missing = dir
        .path()
        .join("missing.json")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        read_agents(&missing, true).unwrap_err(),
        format!("`--agents` file not found: {missing}")
    );
}

#[test]
fn an_agent_of_the_command_line_becomes_a_subagent_file() {
    let file = agent_file(
        "reviewer",
        &json!({
            "description": "Reviews: code \"carefully\"",
            "prompt": "Review the diff.\nBe brief.",
            "tools": ["Read", "Agent(worker)"],
            "model": "sonnet",
            "memory": "project",
            "maxTurns": 5,
        }),
    );
    let subagent = codex_claude_compat::parse_subagent(&file).expect("a subagent");
    assert_eq!(subagent.name, "reviewer");
    assert_eq!(subagent.description, "Reviews: code \"carefully\"");
    assert_eq!(subagent.prompt, "Review the diff.\nBe brief.");
    assert_eq!(subagent.model.as_deref(), Some("sonnet"));
    assert_eq!(subagent.max_turns, Some(5));
    assert_eq!(
        subagent.memory,
        Some(codex_claude_compat::AgentMemoryScope::Project)
    );
    assert_eq!(
        subagent.allowed_agent_types,
        Some(vec!["worker".to_string()])
    );
}

async fn config_with_agent(dir: &std::path::Path, name: &str, contents: &str) -> Config {
    let file = dir.join(format!("{name}.md"));
    std::fs::write(&file, contents).expect("write");
    let mut config = crate::config::test_config().await;
    config.agent_roles.insert(
        name.to_string(),
        AgentRoleConfig {
            description: None,
            config_file: Some(file),
            nickname_candidates: None,
        },
    );
    config
}

#[tokio::test]
async fn a_session_runs_as_its_agent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut config = config_with_agent(
        dir.path(),
        "reviewer",
        "---\nname: reviewer\ndescription: Reviews code\neffort: low\n---\nYou review code.\n",
    )
    .await;
    config.developer_instructions = Some("The user's own.".to_string());

    apply_session_agent(&mut config, "reviewer", /*model_given*/ false).await;

    assert_eq!(
        config.developer_instructions.as_deref(),
        Some("You review code.")
    );
    let agent = config.claude_session_agent.clone().expect("session agent");
    assert_eq!(agent.name, "reviewer");
    assert_eq!(
        agent.instructions_before.as_deref(),
        Some("The user's own.")
    );

    // A client that loaded the configuration sends the agent's instructions back with its own.
    let mut again = config_with_agent(
        dir.path(),
        "reviewer",
        "---\nname: reviewer\ndescription: Reviews code\n---\nYou review code.\n",
    )
    .await;
    again.developer_instructions = Some("You review code.\n\nShow diagrams.".to_string());
    apply_session_agent(&mut again, "reviewer", false).await;
    assert_eq!(
        again.developer_instructions.as_deref(),
        Some("You review code.\n\nShow diagrams.")
    );
    assert_eq!(
        again
            .claude_session_agent
            .expect("session agent")
            .instructions_before
            .as_deref(),
        Some("Show diagrams.")
    );
}

#[tokio::test]
async fn the_agents_initial_prompt_comes_before_the_users() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut config = config_with_agent(
        dir.path(),
        "triage",
        "---\nname: triage\ndescription: Sorts issues\ninitialPrompt: List the open issues\n---\nYou sort issues.\n",
    )
    .await;
    assert_eq!(
        config.claude_first_prompt(Some("mine".to_string())),
        Some("mine".to_string())
    );
    assert!(!config.has_claude_initial_prompt());

    apply_session_agent(&mut config, "triage", /*model_given*/ false).await;

    assert!(config.has_claude_initial_prompt());
    assert_eq!(
        config.claude_first_prompt(Some("only the bugs".to_string())),
        Some("List the open issues\n\nonly the bugs".to_string())
    );
    assert_eq!(
        config.claude_first_prompt(None),
        Some("List the open issues".to_string())
    );
    assert_eq!(
        config.claude_first_prompt(Some(String::new())),
        Some("List the open issues".to_string())
    );
}

#[tokio::test]
async fn an_agent_without_a_prompt_keeps_the_instructions_and_one_not_found_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut config = config_with_agent(
        dir.path(),
        "bare",
        "---\nname: bare\ndescription: Nothing of its own\n---\n",
    )
    .await;
    config.developer_instructions = Some("The user's own.".to_string());
    apply_session_agent(&mut config, "bare", false).await;
    assert_eq!(
        config.developer_instructions.as_deref(),
        Some("The user's own.")
    );
    assert!(config.claude_session_agent.is_some());

    let mut config = crate::config::test_config().await;
    let before = config.developer_instructions.clone();
    apply_session_agent(&mut config, "missing", false).await;
    assert_eq!(config.developer_instructions, before);
    assert_eq!(config.claude_session_agent, None);
}
