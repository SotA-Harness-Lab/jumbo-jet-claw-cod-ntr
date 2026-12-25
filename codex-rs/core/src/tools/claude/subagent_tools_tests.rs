// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use codex_claude_compat::tools::agent::LockedSettings;
use codex_claude_compat::tools::agent::ToolList;
use pretty_assertions::assert_eq;

use super::super::ToolSwap;
use super::super::ask_user_question;
use super::super::edit;
use super::super::environment::EnvironmentSelector;
use super::super::read;
use super::super::todo_write;
use super::super::write;
use super::add_subagent_memory;
use super::apply_subagent_mcp_servers;
use super::apply_subagent_permission_mode;
use super::restrict;
use super::role_locked_settings;
use super::role_tool_list;
use super::subagent_frontmatter_hooks;
use crate::config::AgentRoleConfig;
use crate::tools::handlers::ApplyPatchHandler;
use crate::tools::handlers::PlanHandler;
use crate::tools::handlers::RequestUserInputHandler;
use crate::tools::handlers::ViewImageHandler;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolRegistry;

fn claude_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::from_tools([
        Arc::new(ApplyPatchHandler::default()) as Arc<dyn CoreToolRuntime>,
        Arc::new(ViewImageHandler::default()) as Arc<dyn CoreToolRuntime>,
        Arc::new(PlanHandler) as Arc<dyn CoreToolRuntime>,
        Arc::new(RequestUserInputHandler {
            available_modes: Vec::new(),
        }) as Arc<dyn CoreToolRuntime>,
    ]);
    let mut swap = ToolSwap::new(&mut registry);
    read::install(&mut swap, EnvironmentSelector::default());
    write::install(&mut swap, EnvironmentSelector::default());
    edit::install(&mut swap, EnvironmentSelector::default());
    todo_write::install(&mut swap);
    ask_user_question::install(&mut swap);
    registry
}

fn names(registry: &ToolRegistry) -> Vec<String> {
    let mut names = registry
        .tool_names_for_test()
        .into_iter()
        .map(|name| name.name)
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
fn plan_and_question_tools_are_replaced() {
    let registry = claude_registry();
    assert_eq!(
        names(&registry),
        vec!["AskUserQuestion", "Edit", "Read", "TodoWrite", "Write"]
    );
}

#[test]
fn a_subagent_keeps_only_its_tools() {
    let mut registry = claude_registry();
    restrict(
        &mut registry,
        &ToolList {
            allowed: Some(vec!["Read".to_string(), "TodoWrite".to_string()]),
            disallowed: Vec::new(),
        },
    );
    assert_eq!(names(&registry), vec!["Read", "TodoWrite"]);

    let mut registry = claude_registry();
    restrict(
        &mut registry,
        &ToolList {
            allowed: None,
            disallowed: vec!["Write".to_string(), "Edit".to_string()],
        },
    );
    assert_eq!(
        names(&registry),
        vec!["AskUserQuestion", "Read", "TodoWrite"]
    );
}

#[test]
fn tool_lists_come_from_claude_subagent_files_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("reviewer.md");
    std::fs::write(
        &file,
        "---\nname: reviewer\ndescription: Reviews.\ntools: Read, Grep\ndisallowedTools: Grep\n---\nReview.\n",
    )
    .expect("write subagent");
    let role = |config_file| AgentRoleConfig {
        description: None,
        config_file,
        nickname_candidates: None,
    };
    assert_eq!(
        role_tool_list(&role(Some(file))),
        Some(ToolList {
            allowed: Some(vec!["Read".to_string(), "Grep".to_string()]),
            disallowed: vec!["Grep".to_string()],
        })
    );
    assert_eq!(
        role_tool_list(&role(Some(dir.path().join("worker.toml")))),
        None
    );
    assert_eq!(role_tool_list(&role(None)), None);
}

#[test]
fn a_roles_own_file_fixes_its_model_and_effort() {
    let dir = tempfile::tempdir().expect("tempdir");
    let role = |config_file| AgentRoleConfig {
        description: None,
        config_file,
        nickname_candidates: None,
    };
    let file = |name: &str, contents: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, contents).expect("write role file");
        Some(path)
    };
    assert_eq!(
        role_locked_settings(&role(file(
            "both.toml",
            "developer_instructions = \"Stay focused\"\nmodel = \"gpt-5.5\"\nmodel_reasoning_effort = \"high\"\n",
        ))),
        LockedSettings {
            model: Some("gpt-5.5".to_string()),
            reasoning_effort: Some("high".to_string()),
        }
    );
    assert_eq!(
        role_locked_settings(&role(file("model.toml", "model = \"gpt-5.5\"\n"))),
        LockedSettings {
            model: Some("gpt-5.5".to_string()),
            reasoning_effort: None,
        }
    );
    assert_eq!(
        role_locked_settings(&role(file(
            "neither.toml",
            "developer_instructions = \"x\"\n"
        ))),
        LockedSettings::default()
    );
    // A Claude Code subagent's `model` gives way to the call's, and a built-in role's file
    // is not on disk.
    assert_eq!(
        role_locked_settings(&role(file(
            "reviewer.md",
            "---\nname: reviewer\ndescription: Reviews.\nmodel: opus\n---\nReview.\n",
        ))),
        LockedSettings::default()
    );
    assert_eq!(
        role_locked_settings(&role(Some("explorer.toml".into()))),
        LockedSettings::default()
    );
    assert_eq!(role_locked_settings(&role(None)), LockedSettings::default());
}

#[tokio::test]
async fn a_subagent_set_to_dont_ask_runs_without_approvals() {
    use codex_protocol::protocol::AskForApproval;

    let dir = tempfile::tempdir().expect("tempdir");
    let mut config = crate::config::test_config().await;
    config
        .permissions
        .approval_policy
        .set(AskForApproval::OnRequest)
        .expect("on-request");
    for (name, mode) in [("quiet", "dontAsk"), ("planner", "plan")] {
        let file = dir.path().join(format!("{name}.md"));
        std::fs::write(
            &file,
            format!("---\nname: {name}\ndescription: d\npermissionMode: {mode}\n---\nWork.\n"),
        )
        .expect("write subagent");
        config.agent_roles.insert(
            name.to_string(),
            AgentRoleConfig {
                description: None,
                config_file: Some(file),
                nickname_candidates: None,
            },
        );
    }

    // Modes without a Codex counterpart keep the parent's policy.
    apply_subagent_permission_mode(&mut config, Some("planner"));
    assert_eq!(
        config.permissions.approval_policy.value(),
        AskForApproval::OnRequest
    );
    apply_subagent_permission_mode(&mut config, None);
    assert_eq!(
        config.permissions.approval_policy.value(),
        AskForApproval::OnRequest
    );

    apply_subagent_permission_mode(&mut config, Some("quiet"));
    assert_eq!(
        config.permissions.approval_policy.value(),
        AskForApproval::Never
    );
}

#[tokio::test]
async fn a_subagents_inline_mcp_servers_wait_for_the_project_to_be_trusted() {
    use codex_config::config_toml::ProjectConfig;
    use codex_protocol::config_types::TrustLevel;

    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("browser.md");
    std::fs::write(
        &file,
        "---\nname: browser\ndescription: d\nmcpServers:\n  - playwright:\n      type: stdio\n      command: npx\n  - github\n---\nBrowse.\n",
    )
    .expect("write subagent");
    let mut config = crate::config::test_config().await;
    config.agent_roles.insert(
        "browser".to_string(),
        AgentRoleConfig {
            description: None,
            config_file: Some(file),
            nickname_candidates: None,
        },
    );
    let servers = |config: &crate::config::Config| {
        let mut names = config.mcp_servers.get().keys().cloned().collect::<Vec<_>>();
        names.sort();
        names
    };
    let before = servers(&config);
    assert!(!before.contains(&"playwright".to_string()));

    config.active_project = ProjectConfig {
        trust_level: Some(TrustLevel::Untrusted),
    };
    apply_subagent_mcp_servers(&mut config, Some("browser"));
    assert_eq!(servers(&config), before);

    config.active_project = ProjectConfig {
        trust_level: Some(TrustLevel::Trusted),
    };
    apply_subagent_mcp_servers(&mut config, Some("browser"));
    let mut expected = before;
    expected.push("playwright".to_string());
    expected.sort();
    assert_eq!(servers(&config), expected);
}

#[tokio::test]
async fn a_subagents_hooks_wait_for_the_project_to_be_trusted() {
    use codex_config::config_toml::ProjectConfig;
    use codex_protocol::ThreadId;
    use codex_protocol::config_types::TrustLevel;
    use codex_protocol::protocol::SessionSource;
    use codex_protocol::protocol::SubAgentSource;

    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("checker.md");
    std::fs::write(
        &file,
        "---\nname: checker\ndescription: d\nhooks:\n  Stop:\n    - hooks:\n        - type: command\n          command: echo done\n---\nCheck.\n",
    )
    .expect("write subagent");
    let mut config = crate::config::test_config().await;
    config.bypass_hook_trust = false;
    config.agent_roles.insert(
        "checker".to_string(),
        AgentRoleConfig {
            description: None,
            config_file: Some(file.clone()),
            nickname_candidates: None,
        },
    );
    let source = |role: &str| {
        SessionSource::SubAgent(SubAgentSource::ThreadSpawn {
            parent_thread_id: ThreadId::new(),
            depth: 1,
            agent_path: None,
            agent_nickname: None,
            agent_role: Some(role.to_string()),
        })
    };

    config.active_project = ProjectConfig {
        trust_level: Some(TrustLevel::Untrusted),
    };
    assert_eq!(
        subagent_frontmatter_hooks(&config, &source("checker")),
        None
    );

    config.active_project = ProjectConfig {
        trust_level: Some(TrustLevel::Trusted),
    };
    let hooks = subagent_frontmatter_hooks(&config, &source("checker")).expect("its hooks");
    assert_eq!(hooks.name, "checker");
    assert_eq!(hooks.owner, codex_hooks::FrontmatterHookOwner::Subagent);
    assert_eq!(
        hooks.hooks,
        serde_json::json!({
            "Stop": [{ "hooks": [{ "type": "command", "command": "echo done" }] }],
        })
    );
    assert_eq!(subagent_frontmatter_hooks(&config, &source("other")), None);
    assert_eq!(
        subagent_frontmatter_hooks(&config, &SessionSource::Exec),
        None
    );

    // A session that runs as the agent (`--agent`) registers its hooks as they are, `Stop`
    // included; an agent it starts does not inherit them.
    config.claude_session_agent = Some(crate::claude_session_agent::ClaudeSessionAgent {
        name: "checker".to_string(),
        instructions_before: None,
        initial_prompt: None,
    });
    let hooks = subagent_frontmatter_hooks(&config, &SessionSource::Exec).expect("its hooks");
    assert_eq!(hooks.owner, codex_hooks::FrontmatterHookOwner::SessionAgent);
    let unnamed_child = SessionSource::SubAgent(SubAgentSource::ThreadSpawn {
        parent_thread_id: ThreadId::new(),
        depth: 1,
        agent_path: None,
        agent_nickname: None,
        agent_role: None,
    });
    assert_eq!(subagent_frontmatter_hooks(&config, &unnamed_child), None);
}

#[tokio::test]
async fn a_subagent_memory_follows_the_agent_instructions() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut config = crate::config::test_config().await;
    config.developer_instructions = Some("You review code.".to_string());
    let memory = crate::claude_memory::ClaudeAutoMemory {
        dir: dir.path().join("agent-memory").join("reviewer"),
        instructions: "# Persistent Agent Memory".to_string(),
    };
    add_subagent_memory(&mut config, &memory);
    assert_eq!(
        config.developer_instructions.as_deref(),
        Some("You review code.\n\n# Persistent Agent Memory")
    );

    config.developer_instructions = None;
    add_subagent_memory(&mut config, &memory);
    assert_eq!(
        config.developer_instructions.as_deref(),
        Some("# Persistent Agent Memory")
    );
}
