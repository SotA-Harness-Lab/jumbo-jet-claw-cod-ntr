// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;
use std::sync::Arc;

use codex_protocol::ThreadId;
use codex_protocol::protocol::HookSource;
use codex_utils_absolute_path::AbsolutePathBuf;
use futures::future::BoxFuture;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;
use tempfile::TempDir;
use tempfile::tempdir;

use super::FrontmatterHookOwner;
use super::FrontmatterHooks;
use super::MAX_SOURCE_HOOKS;
use super::for_subagent_session;
use super::split_once;
use crate::Hooks;
use crate::HooksConfig;
use crate::events::pre_tool_use::PreToolUseRequest;
use crate::events::stop::StopHookTarget;
use crate::events::stop::StopRequest;
use crate::mcp::HookMcpCall;
use crate::mcp::HookMcpExecutor;
use crate::mcp::HookMcpOutput;

struct NoMcp;

impl HookMcpExecutor for NoMcp {
    fn execute(&self, _call: HookMcpCall) -> BoxFuture<'_, anyhow::Result<HookMcpOutput>> {
        Box::pin(futures::future::ready(Err::<HookMcpOutput, _>(
            anyhow::anyhow!("no MCP servers in these tests"),
        )))
    }
}

fn hooks(feature_enabled: bool) -> Hooks {
    let (hooks, _results) = Hooks::new(
        HooksConfig {
            feature_enabled,
            ..Default::default()
        },
        ThreadId::new(),
        Arc::new(NoMcp),
    )
    .expect("hooks without configuration");
    hooks
}

fn absolute(path: &Path) -> AbsolutePathBuf {
    AbsolutePathBuf::try_from(path.to_path_buf()).expect("absolute path")
}

/// A skill `name` of the user's in `temp`, declaring `hooks`.
fn skill(temp: &TempDir, name: &str, hooks: Value) -> FrontmatterHooks {
    let dir = temp.path().join(name);
    std::fs::create_dir_all(&dir).expect("skill dir");
    FrontmatterHooks {
        name: name.to_string(),
        path: absolute(&dir.join("SKILL.md")),
        hooks,
        owner: FrontmatterHookOwner::Skill {
            dir: absolute(&dir),
            limit_source: "user".to_string(),
        },
        source: HookSource::User,
    }
}

/// `PreToolUse` hooks on `Bash`, one handler for each command.
fn bash_hooks(handlers: &[Value]) -> Value {
    json!({ "PreToolUse": [{ "matcher": "Bash", "hooks": handlers }] })
}

fn command(command: &str) -> Value {
    json!({ "type": "command", "command": command })
}

fn once(command: &str) -> Value {
    json!({ "type": "command", "command": command, "once": true })
}

fn bash_call() -> PreToolUseRequest {
    PreToolUseRequest {
        session_id: ThreadId::new(),
        turn_id: "turn-1".to_string(),
        subagent: None,
        cwd: AbsolutePathBuf::current_dir().expect("current dir"),
        tool_cwd: None,
        transcript_path: None,
        model: "gpt-test".to_string(),
        permission_mode: "default".to_string(),
        tool_name: "Bash".to_string(),
        matcher_aliases: Vec::new(),
        tool_use_id: "tool-1".to_string(),
        parent_tool_use_id: None,
        tool_target_is_remote: None,
        tool_input: json!({ "command": "echo hello" }),
        review_only: false,
    }
}

fn stop(target: StopHookTarget) -> StopRequest {
    StopRequest {
        session_id: ThreadId::new(),
        turn_id: "turn-1".to_string(),
        cwd: AbsolutePathBuf::current_dir().expect("current dir"),
        transcript_path: None,
        model: "gpt-test".to_string(),
        permission_mode: "default".to_string(),
        request_metadata: None,
        stop_hook_active: false,
        last_assistant_message: None,
        target,
    }
}

#[tokio::test]
async fn a_skills_hooks_run_once_registered_and_see_its_directory() {
    let temp = tempdir().expect("tempdir");
    let seen = temp.path().join("seen.txt");
    let hooks = hooks(/*feature_enabled*/ true);
    assert!(hooks.preview_pre_tool_use(&bash_call()).is_empty());

    let declaration = skill(
        &temp,
        "guarded",
        bash_hooks(&[command(&format!(
            "printf '%s' \"$CLAUDE_PLUGIN_ROOT\" > '{}'; echo 'not here' >&2; exit 2",
            seen.display()
        ))]),
    );
    let dir = temp.path().join("guarded");
    assert_eq!(
        hooks.register_frontmatter_hooks(declaration),
        Vec::<String>::new()
    );

    assert_eq!(hooks.preview_pre_tool_use(&bash_call()).len(), 1);
    let outcome = hooks.run_pre_tool_use(bash_call()).await;
    assert!(outcome.should_block, "{outcome:?}");
    assert_eq!(
        std::fs::read_to_string(&seen).expect("the hook ran"),
        dir.display().to_string()
    );
}

#[tokio::test]
async fn a_once_handler_goes_after_its_first_successful_run_only() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ true);
    hooks.register_frontmatter_hooks(skill(
        &temp,
        "first-run",
        bash_hooks(&[
            command("echo lasting > /dev/null"),
            once("echo once > /dev/null"),
            once("echo 'refused' >&2; exit 2"),
        ]),
    ));
    assert_eq!(hooks.preview_pre_tool_use(&bash_call()).len(), 3);

    let outcome = hooks.run_pre_tool_use(bash_call()).await;
    assert!(outcome.should_block, "{outcome:?}");
    // The `once` handler that succeeded is gone; the one that blocked stays.
    assert_eq!(hooks.preview_pre_tool_use(&bash_call()).len(), 2);

    hooks.run_pre_tool_use(bash_call()).await;
    assert_eq!(hooks.preview_pre_tool_use(&bash_call()).len(), 2);
}

#[test]
fn the_hooks_are_shared_by_every_copy_and_survive_a_reread() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ true);
    let copy = hooks.with_executor_hooks(Vec::new());
    hooks.register_frontmatter_hooks(skill(&temp, "shared", bash_hooks(&[command("true")])));

    assert_eq!(copy.preview_pre_tool_use(&bash_call()).len(), 1);
    let reread = hooks.reconfigured(HooksConfig {
        feature_enabled: true,
        ..Default::default()
    });
    assert_eq!(reread.preview_pre_tool_use(&bash_call()).len(), 1);
    // Internal memory work runs none of them.
    assert!(
        hooks
            .for_memory_consolidation(Vec::new())
            .preview_pre_tool_use(&bash_call())
            .is_empty()
    );
}

#[test]
fn registering_a_file_again_replaces_its_hooks() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ true);
    hooks.register_frontmatter_hooks(skill(&temp, "again", bash_hooks(&[command("echo one")])));
    hooks.register_frontmatter_hooks(skill(&temp, "again", bash_hooks(&[command("echo two")])));
    assert_eq!(hooks.preview_pre_tool_use(&bash_call()).len(), 1);

    hooks.register_frontmatter_hooks(skill(&temp, "other", bash_hooks(&[command("echo one")])));
    assert_eq!(hooks.preview_pre_tool_use(&bash_call()).len(), 2);
}

#[test]
fn nothing_is_registered_while_hooks_are_off() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ false);
    hooks.register_frontmatter_hooks(skill(&temp, "off", bash_hooks(&[command("true")])));
    assert!(hooks.preview_pre_tool_use(&bash_call()).is_empty());
}

#[test]
fn a_skill_past_its_sources_limit_registers_none_of_its_hooks() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ true);
    let many = |count: usize| {
        (0..count)
            .map(|index| command(&format!("echo {index}")))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        hooks.register_frontmatter_hooks(skill(
            &temp,
            "most",
            bash_hooks(&many(MAX_SOURCE_HOOKS - 1))
        )),
        Vec::<String>::new()
    );
    let warnings = hooks.register_frontmatter_hooks(skill(&temp, "two-more", bash_hooks(&many(2))));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].starts_with("skill two-more registers none of its hooks"),
        "{warnings:?}"
    );
    assert_eq!(
        hooks.preview_pre_tool_use(&bash_call()).len(),
        MAX_SOURCE_HOOKS - 1
    );

    // Another source has a limit of its own.
    let mut project = skill(&temp, "project-skill", bash_hooks(&many(2)));
    project.owner = FrontmatterHookOwner::Skill {
        dir: absolute(&temp.path().join("project-skill")),
        limit_source: "project".to_string(),
    };
    assert_eq!(
        hooks.register_frontmatter_hooks(project),
        Vec::<String>::new()
    );
}

#[test]
fn matchers_count_once_for_each_hook_under_them() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ true);
    // 17 handlers under a matcher of 1,000 characters are 17,000 characters, past 16,384.
    let matcher = format!("Bash|{}", "x".repeat(995));
    let handlers = (0..17)
        .map(|index| command(&format!("echo {index}")))
        .collect::<Vec<_>>();
    let warnings = hooks.register_frontmatter_hooks(skill(
        &temp,
        "long-matcher",
        json!({ "PreToolUse": [{ "matcher": matcher, "hooks": handlers }] }),
    ));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(hooks.preview_pre_tool_use(&bash_call()).is_empty());
}

#[test]
fn a_subagents_stop_hooks_run_when_it_finishes() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ true);
    let path = temp.path().join("reviewer.md");
    std::fs::write(&path, "---\nname: reviewer\n---\n").expect("agent file");
    hooks.register_frontmatter_hooks(FrontmatterHooks {
        name: "reviewer".to_string(),
        path: absolute(&path),
        hooks: json!({
            "Stop": [{ "hooks": [command("echo stop")] }],
            "PreToolUse": [{ "matcher": "Bash", "hooks": [once("echo kept")] }],
        }),
        owner: FrontmatterHookOwner::Subagent,
        source: HookSource::User,
    });

    let subagent_stop = StopHookTarget::SubagentStop {
        agent_id: "agent-1".to_string(),
        agent_type: "reviewer".to_string(),
        agent_transcript_path: None,
    };
    assert_eq!(hooks.preview_stop(&stop(subagent_stop)).len(), 1);
    assert!(hooks.preview_stop(&stop(StopHookTarget::Stop)).is_empty());
    assert_eq!(hooks.preview_pre_tool_use(&bash_call()).len(), 1);
}

#[test]
fn the_hooks_of_the_agent_a_session_runs_as_keep_their_events() {
    let temp = tempdir().expect("tempdir");
    let hooks = hooks(/*feature_enabled*/ true);
    let path = temp.path().join("reviewer.md");
    std::fs::write(&path, "---\nname: reviewer\n---\n").expect("agent file");
    hooks.register_frontmatter_hooks(FrontmatterHooks {
        name: "reviewer".to_string(),
        path: absolute(&path),
        hooks: json!({ "Stop": [{ "hooks": [command("echo stop")] }] }),
        owner: FrontmatterHookOwner::SessionAgent,
        source: HookSource::User,
    });

    assert_eq!(hooks.preview_stop(&stop(StopHookTarget::Stop)).len(), 1);
    let subagent_stop = StopHookTarget::SubagentStop {
        agent_id: "agent-1".to_string(),
        agent_type: "reviewer".to_string(),
        agent_transcript_path: None,
    };
    assert!(hooks.preview_stop(&stop(subagent_stop)).is_empty());
}

#[test]
fn a_subagents_session_has_subagent_stop_for_stop_and_no_subagent_start() {
    assert_eq!(
        for_subagent_session(json!({
            "Stop": [{ "hooks": [command("echo a")] }],
            "SubagentStop": [{ "matcher": "reviewer", "hooks": [command("echo b")] }],
            "SubagentStart": [{ "hooks": [command("echo c")] }],
        })),
        json!({
            "SubagentStop": [
                { "matcher": "reviewer", "hooks": [command("echo b")] },
                { "hooks": [command("echo a")] },
            ],
        })
    );
}

#[test]
fn once_handlers_are_split_from_the_others_by_group() {
    let (lasting, once_part) = split_once(json!({
        "PreToolUse": [
            { "matcher": "Bash", "hooks": [command("echo a"), once("echo b")] },
            { "matcher": "Edit", "hooks": [once("echo c")] },
        ],
        "Stop": [{ "hooks": [command("echo d")] }],
    }));
    assert_eq!(
        lasting,
        json!({
            "PreToolUse": [{ "matcher": "Bash", "hooks": [command("echo a")] }],
            "Stop": [{ "hooks": [command("echo d")] }],
        })
    );
    assert_eq!(
        once_part,
        json!({
            "PreToolUse": [
                { "matcher": "Bash", "hooks": [once("echo b")] },
                { "matcher": "Edit", "hooks": [once("echo c")] },
            ],
        })
    );
    assert_eq!(split_once(json!({})), (Value::Null, Value::Null));
}
