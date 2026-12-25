// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_agent_roles::AgentRoleConfig;
use codex_config::ConfigLayerEntry;
use codex_config::ConfigLayerSource;
use codex_config::ConfigLayerStack;
use codex_config::RequirementSource;
use codex_config::types::McpServerConfig;
use codex_protocol::openai_models::ReasoningEffort;
use codex_utils_absolute_path::AbsolutePathBuf;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use toml::Value as TomlValue;

use super::add_claude_role;
use super::add_env;
use super::claude_server_replaces;
use super::codex_env_set;
use super::concurrent_subagents_cap;
use super::developer_instructions;
use super::path_set_above_config_files;
use super::reasoning_effort;
use super::set_above_config_files;

fn toml(text: &str) -> TomlValue {
    toml::from_str(text).expect("valid TOML")
}

fn user_file_stack(text: &str) -> ConfigLayerStack {
    let dir = tempfile::tempdir().expect("temporary directory");
    let file =
        AbsolutePathBuf::from_absolute_path(dir.path().join("config.toml")).expect("absolute path");
    ConfigLayerStack::new(
        vec![ConfigLayerEntry::new(
            ConfigLayerSource::User {
                file,
                profile: None,
            },
            toml(text),
        )],
        Default::default(),
        Default::default(),
    )
    .expect("layer stack")
}

#[test]
fn a_key_of_the_user_file_is_not_set_above_the_files() {
    let stack = user_file_stack("model_reasoning_effort = \"low\"");

    assert_eq!(
        set_above_config_files(&stack, "model_reasoning_effort"),
        false
    );
}

#[test]
fn a_key_given_for_the_run_is_set_above_the_files() {
    let stack = user_file_stack("model_reasoning_effort = \"low\"")
        .with_session_config(toml("model_reasoning_effort = \"high\""))
        .expect("session layer");

    assert_eq!(
        set_above_config_files(&stack, "model_reasoning_effort"),
        true
    );
    assert_eq!(set_above_config_files(&stack, "model"), false);
}

#[test]
fn effort_level_wins_over_the_effort_of_codex_files() {
    assert_eq!(
        reasoning_effort(
            Some(ReasoningEffort::Low),
            /*codex_set_above_config_files*/ false,
            || Some(ReasoningEffort::High),
        ),
        Some(ReasoningEffort::High)
    );
}

#[test]
fn an_effort_given_for_the_run_wins_over_effort_level() {
    assert_eq!(
        reasoning_effort(
            Some(ReasoningEffort::Low),
            /*codex_set_above_config_files*/ true,
            || Some(ReasoningEffort::High),
        ),
        Some(ReasoningEffort::Low)
    );
}

#[test]
fn the_effort_of_codex_files_is_used_without_an_effort_level() {
    assert_eq!(
        reasoning_effort(
            Some(ReasoningEffort::Low),
            /*codex_set_above_config_files*/ false,
            || None,
        ),
        Some(ReasoningEffort::Low)
    );
    assert_eq!(
        reasoning_effort(
            None,
            /*codex_set_above_config_files*/ true,
            || Some(ReasoningEffort::High),
        ),
        Some(ReasoningEffort::High)
    );
}

fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

#[test]
fn claude_code_env_wins_over_the_policy_set_for_a_variable_both_set() {
    let mut set = env(&[("BOTH", "codex"), ("CODEX_ONLY", "codex")]);

    add_env(
        &mut set,
        env(&[("BOTH", "claude"), ("CLAUDE_ONLY", "claude")]),
    );

    assert_eq!(
        set,
        env(&[
            ("BOTH", "claude"),
            ("CODEX_ONLY", "codex"),
            ("CLAUDE_ONLY", "claude"),
        ])
    );
}

#[test]
fn the_policy_set_is_read_from_the_merged_configuration() {
    let config = toml(
        r#"
model = "some-model"

[shell_environment_policy]
inherit = "core"
set = { A = "1", B = "two" }
"#,
    );

    assert_eq!(codex_env_set(&config), env(&[("A", "1"), ("B", "two")]));
    assert_eq!(codex_env_set(&toml("model = \"some-model\"")), env(&[]));
}

#[test]
fn the_reply_language_is_kept_beside_developer_instructions() {
    let language = || Some("Reply in French.".to_string());

    assert_eq!(
        developer_instructions(Some("Be brief.".to_string()), language),
        Some("Be brief.\n\nReply in French.".to_string())
    );
    assert_eq!(
        developer_instructions(None, language),
        Some("Reply in French.".to_string())
    );
    assert_eq!(
        developer_instructions(Some("Be brief.".to_string()), || None),
        Some("Be brief.".to_string())
    );
}

#[test]
fn instructions_that_hold_the_reply_language_do_not_get_it_twice() {
    let loaded = developer_instructions(Some("Be brief.".to_string()), || {
        Some("Reply in French.".to_string())
    });

    assert_eq!(
        developer_instructions(loaded.clone(), || Some("Reply in French.".to_string())),
        loaded
    );
}

#[test]
fn a_key_inside_tables_is_found_by_its_path() {
    let path = ["agents", "max_concurrent_threads_per_session"];
    let in_file = user_file_stack("[agents]\nmax_concurrent_threads_per_session = 2");
    let for_the_run = in_file
        .clone()
        .with_session_config(toml("[agents]\nmax_concurrent_threads_per_session = 4"))
        .expect("session layer");
    let another_key_for_the_run = in_file
        .clone()
        .with_session_config(toml("[agents]\nmax_depth = 2"))
        .expect("session layer");

    assert_eq!(path_set_above_config_files(&in_file, &path), false);
    assert_eq!(path_set_above_config_files(&for_the_run, &path), true);
    assert_eq!(
        path_set_above_config_files(&another_key_for_the_run, &path),
        false
    );
}

#[test]
fn claude_code_cap_on_subagents_wins_over_the_cap_of_codex_files() {
    assert_eq!(
        concurrent_subagents_cap(/*codex_set_above_config_files*/ false, || Some(20)),
        Some(20)
    );
    assert_eq!(
        concurrent_subagents_cap(/*codex_set_above_config_files*/ true, || Some(20)),
        None
    );
    assert_eq!(
        concurrent_subagents_cap(/*codex_set_above_config_files*/ false, || None),
        None
    );
}

fn role(description: &str) -> AgentRoleConfig {
    AgentRoleConfig {
        description: Some(description.to_string()),
        ..Default::default()
    }
}

#[test]
fn a_claude_code_subagent_replaces_codex_s_role_and_yields_to_an_earlier_claude_code_one() {
    let mut agent_roles = BTreeMap::from([
        ("reviewer".to_string(), role("Codex's reviewer")),
        ("writer".to_string(), role("Codex's writer")),
    ]);
    let mut claude_names = BTreeSet::new();

    for (name, description) in [
        ("reviewer", "the project's reviewer"),
        ("reviewer", "a plugin's reviewer"),
        ("tester", "a plugin's tester"),
    ] {
        add_claude_role(
            &mut agent_roles,
            &mut claude_names,
            name.to_string(),
            role(description),
        );
    }

    assert_eq!(
        agent_roles,
        BTreeMap::from([
            ("reviewer".to_string(), role("the project's reviewer")),
            ("tester".to_string(), role("a plugin's tester")),
            ("writer".to_string(), role("Codex's writer")),
        ])
    );
}

fn server(source: &str) -> McpServerConfig {
    toml::from_str(source).expect("an MCP server's settings")
}

#[test]
fn a_claude_code_server_replaces_codex_s_unless_requirements_disabled_it() {
    let enabled = server("command = \"own\"\n");
    let turned_off = server("command = \"own\"\nenabled = false\n");
    let mut kept_out = server("command = \"own\"\n");
    kept_out.disable_by_requirements(RequirementSource::Unknown);
    let mut turned_off_and_kept_out = turned_off.clone();
    turned_off_and_kept_out.disable_by_requirements(RequirementSource::Unknown);

    assert_eq!(
        [
            claude_server_replaces(None),
            claude_server_replaces(Some(&enabled)),
            claude_server_replaces(Some(&turned_off)),
            claude_server_replaces(Some(&kept_out)),
            claude_server_replaces(Some(&turned_off_and_kept_out)),
        ],
        [true, true, true, false, false]
    );
}
