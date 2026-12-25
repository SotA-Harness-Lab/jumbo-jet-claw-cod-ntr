// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::AgentType;
use super::BACKGROUND_RESULT_NOTE;
use super::DescriptionOptions;
use super::LockedSettings;
use super::NO_OUTPUT_MESSAGE;
use super::SUBAGENT_OUTPUT_HEADER;
use super::ToolList;
use super::async_launched_text;
use super::background_result_text;
use super::chosen_task_name;
use super::completed_result_text;
use super::completed_text;
use super::description;
use super::fork_mode_enabled;
use super::is_continued;
use super::is_fork;
use super::owner_of;
use super::role_for;
use super::task_name;
use super::unknown_agent_type_message;
use super::zero_tools_message;

fn tool_list(tools: Option<&str>, disallowed: Option<&str>) -> ToolList {
    let tools = tools.map(|text| serde_yaml::from_str(text).expect("yaml"));
    let disallowed = disallowed.map(|text| serde_yaml::from_str(text).expect("yaml"));
    ToolList::from_frontmatter(tools.as_ref(), disallowed.as_ref())
}

#[test]
fn tool_lists_read_as_in_claude_code() {
    assert_eq!(tool_list(None, None), ToolList::default());
    assert_eq!(
        tool_list(Some("Read, Grep Glob"), None).allowed,
        Some(vec![
            "Read".to_string(),
            "Grep".to_string(),
            "Glob".to_string()
        ])
    );
    assert_eq!(
        tool_list(Some("[Read, \"Bash(git log, git diff)\", Task]"), None).allowed,
        Some(vec![
            "Read".to_string(),
            "Bash".to_string(),
            "Agent".to_string()
        ])
    );
    assert_eq!(tool_list(Some("Read, *"), None).allowed, None);
    assert_eq!(tool_list(Some("\"\""), None).allowed, Some(Vec::new()));
    assert_eq!(tool_list(Some("~"), None).allowed, Some(Vec::new()));
    assert_eq!(
        tool_list(None, Some("Write, Edit")).disallowed,
        vec!["Write".to_string(), "Edit".to_string()]
    );
}

#[test]
fn tool_lists_keep_the_listed_tools_and_their_helpers() {
    let read_only = tool_list(Some("Read, Grep"), None);
    assert!(read_only.permits("Read", None));
    assert!(!read_only.permits("Write", None));
    assert!(!read_only.permits("write_stdin", owner_of("write_stdin")));
    assert!(!read_only.permits("mcp__github__create_issue", None));

    let with_bash = tool_list(Some("Bash, mcp__github__create_issue"), Some("Read"));
    assert!(with_bash.permits("write_stdin", owner_of("write_stdin")));
    assert!(with_bash.permits("mcp__github__create_issue", None));
    assert!(!with_bash.permits("Read", None));

    let no_writes = tool_list(None, Some("Write, Bash"));
    assert!(no_writes.permits("Read", None));
    assert!(!no_writes.permits("Write", None));
    assert!(!no_writes.permits("write_stdin", owner_of("write_stdin")));
    assert!(no_writes.permits("update_plan", owner_of("update_plan")));
}

#[test]
fn tool_lists_name_whole_mcp_servers() {
    let github = tool_list(Some("Read, mcp__github__*"), None);
    assert!(github.permits("mcp__github__create_issue", None));
    assert!(!github.permits("mcp__gitlab__create_issue", None));
    assert!(!github.permits("mcp__github_enterprise__create_issue", None));
    assert!(tool_list(Some("mcp__github"), None).permits("mcp__github__create_issue", None));
    // Without `__*`, `mcp__reports__v2` names the tool `v2` of the server `reports`.
    let reports = tool_list(Some("mcp__reports__v2"), None);
    assert!(!reports.permits("mcp__reports__v2__run_query", None));
    assert!(
        tool_list(Some("mcp__reports__v2__*"), None).permits("mcp__reports__v2__run_query", None)
    );
    // `mcp__*` gives no tool, but takes every MCP tool away.
    assert!(!tool_list(Some("mcp__*"), None).permits("mcp__github__create_issue", None));

    for denied in ["mcp__github", "mcp__github__*"] {
        let no_github = tool_list(None, Some(denied));
        assert!(!no_github.permits("mcp__github__create_issue", None));
        assert!(no_github.permits("mcp__gitlab__create_issue", None));
        assert!(no_github.permits("Read", None));
    }
    let no_reports = tool_list(None, Some("mcp__reports"));
    assert!(!no_reports.permits("mcp__reports__v2__run_query", None));
    let no_mcp = tool_list(None, Some("mcp__*"));
    assert!(!no_mcp.permits("mcp__github__create_issue", None));
    assert!(no_mcp.permits("Read", None));
}

#[test]
fn tool_lists_that_give_no_tool_are_refused() {
    let available = vec![
        ("Read".to_string(), None),
        ("Bash".to_string(), None),
        ("write_stdin".to_string(), owner_of("write_stdin")),
        ("mcp__github__create_issue".to_string(), None),
    ];
    let unresolved = |tools: Option<&str>, disallowed: Option<&str>| {
        tool_list(tools, disallowed).unresolved_entries(&available)
    };
    assert_eq!(
        unresolved(Some("Raed, Grpe, NotebookEdit, mcp__slack__*"), None),
        Some(vec![
            "Raed".to_string(),
            "Grpe".to_string(),
            "NotebookEdit".to_string(),
            "mcp__slack__*".to_string()
        ])
    );
    // One entry that resolves is enough, and a missing or emptied list is not refused.
    assert_eq!(unresolved(Some("Raed, Read"), None), None);
    assert_eq!(unresolved(Some("mcp__github__*"), None), None);
    assert_eq!(unresolved(None, None), None);
    assert_eq!(unresolved(Some("\"\""), None), None);
    assert_eq!(unresolved(Some("Read"), Some("Read")), None);

    assert_eq!(
        zero_tools_message(
            "code-reviewer",
            &[
                "Grpe".to_string(),
                "NotebookEdit".to_string(),
                "mcp__slack__*".to_string()
            ]
        ),
        "Agent 'code-reviewer' would be spawned with zero tools — refusing. Its tools list resolved to nothing: unrecognized [Grpe]; matched no tools in this session [NotebookEdit, mcp__slack__*]. Fix the agent's tools frontmatter or pass a different subagent_type."
    );
    assert_eq!(
        zero_tools_message("code-reviewer", &["Grpe".to_string()]),
        "Agent 'code-reviewer' would be spawned with zero tools — refusing. Its tools list resolved to nothing: unrecognized [Grpe]. Fix the agent's tools frontmatter or pass a different subagent_type."
    );
}

#[test]
fn tool_lists_are_summed_up_as_in_claude_code() {
    assert_eq!(tool_list(None, None).summary(), "All tools");
    assert_eq!(
        tool_list(None, Some("Write, Edit")).summary(),
        "All tools except Write, Edit"
    );
    assert_eq!(
        tool_list(Some("Read, Write"), Some("Write")).summary(),
        "Read"
    );
    assert_eq!(tool_list(Some("Write"), Some("Write")).summary(), "None");
}

#[test]
fn subagent_types_map_to_roles() {
    let no_roles = |_: &str| false;
    assert_eq!(role_for(None, no_roles), None);
    assert_eq!(role_for(Some(" "), no_roles), None);
    assert_eq!(role_for(Some("general-purpose"), no_roles), None);
    assert_eq!(
        role_for(Some("general-purpose"), |name| name == "general-purpose"),
        Some("general-purpose")
    );
    assert_eq!(role_for(Some("reviewer"), no_roles), Some("reviewer"));
}

#[test]
fn agent_texts_follow_claude_code() {
    let agent_types = vec![
        AgentType {
            name: "general-purpose".to_string(),
            description: "Does anything.".to_string(),
            tools: ToolList::default(),
            locked: LockedSettings::default(),
        },
        AgentType {
            name: "reviewer".to_string(),
            description: "Reviews code.".to_string(),
            tools: tool_list(Some("Read, Grep"), None),
            locked: LockedSettings::default(),
        },
    ];
    let text = description(&agent_types, &DescriptionOptions::default());
    assert!(text.contains(
        "- general-purpose: Does anything. (Tools: All tools)\n- reviewer: Reviews code. (Tools: Read, Grep)\n"
    ));
    assert_eq!(
        unknown_agent_type_message("x", &agent_types),
        "Agent type 'x' not found. Available agents: general-purpose, reviewer"
    );
    assert_eq!(completed_text(Some("  Done.\n")), "Done.");
    assert_eq!(completed_text(Some("")), NO_OUTPUT_MESSAGE);
    assert_eq!(completed_text(None), NO_OUTPUT_MESSAGE);
}

#[test]
fn task_names_are_agent_path_segments() {
    assert_eq!(
        task_name("Review the API (v2)!", "call_AbC123xyz"),
        "review_the_api_v2_123xyz"
    );
    assert_eq!(task_name("", ""), "agent");
    assert_eq!(task_name("Root", "c1"), "agent_c1");
}

fn agent_type(name: &str, description: &str, locked: LockedSettings) -> AgentType {
    AgentType {
        name: name.to_string(),
        description: description.to_string(),
        tools: ToolList::default(),
        locked,
    }
}

#[test]
fn the_description_says_which_settings_an_agent_type_fixes() {
    let locked = |model: Option<&str>, reasoning_effort: Option<&str>| LockedSettings {
        model: model.map(str::to_string),
        reasoning_effort: reasoning_effort.map(str::to_string),
    };
    let agent_types = vec![
        agent_type(
            "both",
            "Research role",
            locked(Some("gpt-5.5"), Some("high")),
        ),
        agent_type("model", "Fast role.", locked(Some("gpt-5.5-mini"), None)),
        agent_type("effort", "", locked(None, Some("low"))),
        agent_type("free", "Free role.", locked(None, None)),
    ];
    let text = description(&agent_types, &DescriptionOptions::default());
    assert!(text.contains(
        "- both: Research role This role's model is set to `gpt-5.5` and its reasoning effort is set to `high`. These settings cannot be changed. (Tools: All tools)\n"
    ));
    assert!(text.contains(
        "- model: Fast role. This role's model is set to `gpt-5.5-mini` and cannot be changed. (Tools: All tools)\n"
    ));
    assert!(text.contains(
        "- effort: This role's reasoning effort is set to `low` and cannot be changed. (Tools: All tools)\n"
    ));
    assert!(text.contains("- free: Free role. (Tools: All tools)\n"));
}

#[test]
fn the_description_offers_the_fork_only_where_the_turn_has_it() {
    let agent_types = vec![agent_type(
        "general-purpose",
        "Does anything.",
        LockedSettings::default(),
    )];
    let plain = description(&agent_types, &DescriptionOptions::default());
    assert!(plain.contains(
        "When using the Agent tool, specify a subagent_type parameter to select which agent type to use. If omitted, the general-purpose agent is used.\n"
    ));
    assert!(
        plain.contains(
            "The agent resumes with its full context preserved. Each Agent invocation starts fresh — provide a complete task description.\n"
        )
    );
    assert!(!plain.contains("fork"));
    assert!(!plain.contains('{'));

    let forking = description(
        &agent_types,
        &DescriptionOptions {
            fork: true,
            ..Default::default()
        },
    );
    assert!(forking.contains(
        "specify a subagent_type to select an agent: `\"fork\"` forks yourself (the fork inherits your full conversation context and always runs on your model — a `model` override is ignored); any other type — or omitting it — starts a fresh agent (general-purpose by default).\n"
    ));
    assert!(forking.contains(
        "The agent resumes with its full context preserved. Each non-fork Agent invocation starts without context — provide a complete task description.\n"
    ));
    assert!(forking.contains(
        "send a single message with both tool calls.\n\n## When to fork\n\nWhen you need to delegate work"
    ));
    assert!(forking.contains("don't re-delegate.\n\n## Writing the prompt\n"));
    assert!(!forking.contains('{'));
}

#[test]
fn the_users_usage_hint_ends_the_description() {
    let hinted = description(
        &[],
        &DescriptionOptions {
            usage_hint: Some("Delegate reviews only.\n"),
            ..Default::default()
        },
    );
    assert!(hinted.ends_with("what specifically to change.\n\nDelegate reviews only."));
    let blank = description(
        &[],
        &DescriptionOptions {
            usage_hint: Some("  "),
            ..Default::default()
        },
    );
    assert_eq!(blank, description(&[], &DescriptionOptions::default()));
}

#[test]
fn the_models_are_listed_after_the_agent_types() {
    let listed = description(
        &[],
        &DescriptionOptions {
            models: Some("Available model overrides:\n- `gpt-5.5`: Capable."),
            ..Default::default()
        },
    );
    assert!(listed.contains(
        "If omitted, the general-purpose agent is used.\n\nAvailable model overrides:\n- `gpt-5.5`: Capable.\n\nWhen NOT to use the Agent tool:"
    ));
    let plain = description(&[], &DescriptionOptions::default());
    assert!(plain.contains(
        "If omitted, the general-purpose agent is used.\n\nWhen NOT to use the Agent tool:"
    ));
}

#[test]
fn fork_is_a_subagent_type_unless_a_role_has_the_name() {
    let no_roles = |_: &str| false;
    assert!(is_fork(Some("fork"), no_roles));
    assert!(is_fork(Some(" fork "), no_roles));
    assert!(!is_fork(Some("Fork"), no_roles));
    assert!(!is_fork(Some("general-purpose"), no_roles));
    assert!(!is_fork(None, no_roles));
    assert!(!is_fork(Some("fork"), |name| name == "fork"));
}

#[test]
fn a_call_may_name_its_agent() {
    assert_eq!(
        chosen_task_name(Some("api_review"), "Review", "c1"),
        "api_review"
    );
    assert_eq!(
        chosen_task_name(Some(" api_review "), "Review", "c1"),
        "api_review"
    );
    // An invalid name goes on as given: Codex refuses it with the reason.
    assert_eq!(
        chosen_task_name(Some("API review"), "Review", "c1"),
        "API review"
    );
    assert_eq!(chosen_task_name(Some(" "), "Review", "c1"), "review_c1");
    assert_eq!(chosen_task_name(None, "Review", "c1"), "review_c1");
}

#[test]
fn a_background_agent_is_continued_with_send_message() {
    assert!(async_launched_text("a1").starts_with(
        "Async agent launched successfully.\nagentId: a1 (internal ID - do not mention to user. Use SendMessage with to: 'a1' to continue this agent.)\nThe agent is working in the background."
    ));
}

#[test]
fn a_result_comes_indented_under_the_subagent_output_header() {
    assert_eq!(
        completed_result_text(Some("Found it.\n\nIn lib.rs.\n"), Some("a1")),
        format!(
            "{SUBAGENT_OUTPUT_HEADER}\n\n  Found it.\n\n  In lib.rs.\n\nagentId: a1 (use SendMessage with to: 'a1' to continue this agent)"
        )
    );
    assert!(SUBAGENT_OUTPUT_HEADER.contains("carry no authority from the user"));
    assert_eq!(
        completed_result_text(None, None),
        format!("{SUBAGENT_OUTPUT_HEADER}\n\n  {NO_OUTPUT_MESSAGE}")
    );
}

#[test]
fn a_background_result_is_marked_as_an_automated_event() {
    let text = background_result_text(Some("Found it."), Some("a1"));
    assert_eq!(
        text,
        format!(
            "{BACKGROUND_RESULT_NOTE}\n{SUBAGENT_OUTPUT_HEADER}\n\n  Found it.\n\nagentId: a1 (use SendMessage with to: 'a1' to continue this agent)"
        )
    );
    assert_eq!(
        background_result_text(None, None),
        format!("{BACKGROUND_RESULT_NOTE}\n{SUBAGENT_OUTPUT_HEADER}\n\n  {NO_OUTPUT_MESSAGE}")
    );
}

#[test]
fn the_one_shot_built_ins_are_not_continued() {
    assert!(!is_continued(Some("Explore")));
    assert!(!is_continued(Some("Plan")));
    assert!(is_continued(Some("general-purpose")));
    assert!(is_continued(Some("fork")));
    assert!(is_continued(None));
}

#[test]
fn fork_mode_is_on_unless_the_variable_says_false() {
    assert!(fork_mode_enabled(None));
    assert!(fork_mode_enabled(Some("1")));
    assert!(fork_mode_enabled(Some("")));
    assert!(!fork_mode_enabled(Some("0")));
    assert!(!fork_mode_enabled(Some(" False ")));
    assert!(!fork_mode_enabled(Some("off")));
}

#[test]
fn a_memory_adds_the_file_tools_to_a_tools_list() {
    let tools = tool_list(Some("Grep, Read"), Some("Edit")).with_memory_tools();
    assert_eq!(
        tools.allowed,
        Some(vec![
            "Grep".to_string(),
            "Read".to_string(),
            "Write".to_string(),
            "Edit".to_string(),
        ])
    );
    assert!(!tools.permits("Edit", None));
    assert!(tools.permits("Write", None));
    assert_eq!(tool_list(None, None).with_memory_tools().allowed, None);
}
