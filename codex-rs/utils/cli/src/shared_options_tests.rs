// SPDX-FileCopyrightText: 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: test the inheritance of --agent and --agents.

//! Tests shared command-line option inheritance.

use super::SharedCliOptions;

#[test]
fn inherits_worktree_from_root_without_clearing_subcommand_choice() {
    let mut options = SharedCliOptions::default();
    let root = SharedCliOptions {
        worktree: true,
        ..Default::default()
    };
    options.inherit_exec_root_options(&root);
    assert!(options.worktree);

    options.inherit_exec_root_options(&SharedCliOptions::default());
    assert!(options.worktree);
}

#[test]
fn applies_worktree_subcommand_override_without_clearing_root_choice() {
    let mut options = SharedCliOptions::default();
    options.apply_subcommand_overrides(SharedCliOptions {
        worktree: true,
        ..Default::default()
    });
    assert!(options.worktree);

    options.apply_subcommand_overrides(SharedCliOptions::default());
    assert!(options.worktree);
}

#[test]
fn a_subcommand_keeps_its_own_claude_agent_and_inherits_the_root_one() {
    let root = SharedCliOptions {
        claude_agent: Some("reviewer".to_string()),
        claude_agents: Some("{}".to_string()),
        ..Default::default()
    };
    let mut options = SharedCliOptions::default();
    options.inherit_exec_root_options(&root);
    assert_eq!(options.claude_agent.as_deref(), Some("reviewer"));
    assert_eq!(options.claude_agents.as_deref(), Some("{}"));

    let mut options = SharedCliOptions {
        claude_agent: Some("writer".to_string()),
        ..Default::default()
    };
    options.inherit_exec_root_options(&root);
    assert_eq!(options.claude_agent.as_deref(), Some("writer"));

    let mut options = root.clone();
    options.apply_subcommand_overrides(SharedCliOptions {
        claude_agent: Some("writer".to_string()),
        ..Default::default()
    });
    assert_eq!(options.claude_agent.as_deref(), Some("writer"));
    assert_eq!(options.claude_agents.as_deref(), Some("{}"));
}
