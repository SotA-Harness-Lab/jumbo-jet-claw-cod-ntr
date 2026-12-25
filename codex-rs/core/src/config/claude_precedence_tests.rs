// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_config::ConfigLayerEntry;
use codex_config::ConfigLayerSource;
use codex_config::ConfigLayerStack;
use codex_protocol::openai_models::ReasoningEffort;
use codex_utils_absolute_path::AbsolutePathBuf;
use pretty_assertions::assert_eq;
use std::collections::HashMap;
use toml::Value as TomlValue;

use super::add_env;
use super::codex_env_set;
use super::developer_instructions;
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
