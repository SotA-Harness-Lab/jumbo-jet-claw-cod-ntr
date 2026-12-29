// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The tools of an agent spawned from a Claude Code subagent definition. With Claude Code's
//! tools offered, the agent keeps only the tools its `tools` frontmatter lists and its
//! `disallowedTools` does not, by the names the model sees (Claude Code's names for the
//! Claude tools, `mcp__<server>__<tool>` for MCP tools). Codex tools that only serve a
//! Claude tool (`write_stdin` for `Bash`, the other agent tools for `Agent`) go with it.

use codex_claude_compat::Subagent;
use codex_claude_compat::tools::agent::LockedSettings;
use codex_claude_compat::tools::agent::ToolList;
use codex_claude_compat::tools::agent::owner_of;
use codex_protocol::protocol::AskForApproval;
use codex_protocol::protocol::HookSource;
use codex_protocol::protocol::SessionSource;
use codex_tools::ToolName;
use codex_utils_absolute_path::AbsolutePathBuf;

use crate::claude_memory::ClaudeAutoMemory;
use crate::config::AgentRoleConfig;
use crate::config::Config;
use crate::config::PermissionProfileSnapshot;
use crate::function_tool::FunctionCallError;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolInvocation;
use crate::tools::registry::ToolRegistry;

/// Removes from the registry the tools the turn's Claude subagent definition does not give
/// its agent. Nothing changes for an agent of another role.
pub(crate) fn restrict_to_subagent_tools(turn_context: &TurnContext, registry: &mut ToolRegistry) {
    // An agent started from a subagent definition, else a root session that runs as one.
    let config = &turn_context.config;
    let source = &turn_context.session_source;
    let role_name = source.get_agent_role().or_else(|| {
        config
            .claude_session_agent
            .as_ref()
            .filter(|_| !source.is_non_root_agent())
            .map(|agent| agent.name.clone())
    });
    let Some(role_name) = role_name else {
        return;
    };
    let Some(subagent) =
        crate::agent::role::resolve_role_config(config, &role_name).and_then(role_subagent)
    else {
        return;
    };
    let mut tools = subagent.tools;
    if subagent.memory.is_some()
        && crate::claude_memory::local_auto_memory_enabled(
            config.cwd.as_path(),
            config.active_project.is_trusted(),
        )
    {
        tools = tools.with_memory_tools();
    }
    if !tools.is_unrestricted() {
        restrict(registry, &tools);
    }
}

/// Refuses a call of a tool the `disallowed-tools` of a skill invoked in this turn takes
/// away. The tool stays among those the model is offered: taking it out and putting it back
/// would change the tool definitions twice in a conversation, and a model provider caches a
/// request only as far as it repeats the one before. `None` when no skill forbids the tool.
pub(crate) fn refuse_skill_denied_tool(invocation: &ToolInvocation) -> Option<FunctionCallError> {
    let denied =
        codex_skills_extension::denied_skill_tools(&invocation.step_context.turn.extension_data);
    if denied.is_empty() {
        return None;
    }
    let (model_name, owner) = list_entry(&invocation.tool_name);
    let tools = ToolList {
        allowed: None,
        disallowed: denied,
    };
    (!tools.permits(&model_name, owner)).then(|| {
        super::rejected(&format!(
            codex_prompt_texts::text!("core/tools/claude/subagent_tools/skill_denied_tool.md"),
            tool = model_name
        ))
    })
}

/// The tool list of a role read from a Claude Code subagent file (`agents/*.md`); `None`
/// for any other role.
pub(super) fn role_tool_list(role: &AgentRoleConfig) -> Option<ToolList> {
    Some(role_subagent(role)?.tools)
}

/// The model and reasoning effort a role's own configuration file (`*.toml`) sets: Codex
/// applies them over what a call asks for, so the model is told that they are fixed. A role
/// read from a Claude Code subagent file fixes neither (a call's `model` comes before the
/// file's), and a built-in role's file, which is not on disk, sets neither.
pub(super) fn role_locked_settings(role: &AgentRoleConfig) -> LockedSettings {
    let Some(path) = role.config_file.as_ref().filter(|path| {
        path.is_absolute()
            && path
                .extension()
                .is_some_and(|extension| extension == "toml")
    }) else {
        return LockedSettings::default();
    };
    let Some(settings) = std::fs::read_to_string(path)
        .ok()
        .and_then(|contents| toml::from_str::<toml::Value>(&contents).ok())
    else {
        return LockedSettings::default();
    };
    let setting = |key: &str| {
        settings
            .get(key)
            .and_then(toml::Value::as_str)
            .map(str::to_string)
    };
    LockedSettings {
        model: setting("model"),
        reasoning_effort: setting("model_reasoning_effort"),
    }
}

/// The Claude Code subagent definition a role was read from (`agents/*.md`), read again from
/// its file; `None` for any other role.
pub(crate) fn role_subagent(role: &AgentRoleConfig) -> Option<Subagent> {
    let path = role.config_file.as_ref()?;
    if path.extension().is_none_or(|extension| extension != "md") {
        return None;
    }
    let contents = std::fs::read_to_string(path)
        .inspect_err(|err| {
            tracing::warn!(
                "cannot read the subagent file \"{}\": {err}",
                path.display()
            );
        })
        .ok()?;
    codex_claude_compat::parse_subagent_at(&contents, path)
}

/// The hooks the frontmatter of the Claude Code subagent definition of `session_source`'s
/// agent declares, which run in that agent's session for as long as it lives, or, in a root
/// session that runs as a subagent (`--agent`, the `agent` setting), the hooks of that
/// subagent, which run beside the settings files' for the whole session. As in Claude Code, a
/// plugin's agent has none, and a project's agent file brings them only once the project is
/// trusted, while the user's own (`~/.claude/agents`) and those of `--agents` always do.
/// `None` for an agent of another role, or one whose definition declares no hooks.
pub(crate) fn subagent_frontmatter_hooks(
    config: &Config,
    session_source: &SessionSource,
) -> Option<codex_hooks::FrontmatterHooks> {
    let (role_name, owner) = match session_source.get_agent_role() {
        Some(role_name) => (role_name, codex_hooks::FrontmatterHookOwner::Subagent),
        None => (
            config
                .claude_session_agent
                .as_ref()
                .filter(|_| !session_source.is_non_root_agent())?
                .name
                .clone(),
            codex_hooks::FrontmatterHookOwner::SessionAgent,
        ),
    };
    let path = crate::agent::role::resolve_role_config(config, &role_name)?
        .config_file
        .as_ref()
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))?;
    let contents = std::fs::read_to_string(path).ok()?;
    let hooks = codex_claude_compat::subagent_frontmatter_hooks(&contents, path)?;
    let users_agent = codex_claude_compat::user_config_dir()
        .is_some_and(|dir| path.starts_with(dir.join("agents")))
        || crate::claude_session_agent::is_cli_agent_file(path);
    if !users_agent && !config.active_project.is_trusted() && !config.bypass_hook_trust {
        tracing::warn!(
            "agent {role_name}: the hooks of \"{}\" wait for the project to be trusted",
            path.display()
        );
        return None;
    }
    let path = AbsolutePathBuf::from_absolute_path(path).ok()?;
    Some(codex_hooks::FrontmatterHooks {
        name: role_name,
        path,
        hooks,
        owner,
        source: if users_agent {
            HookSource::User
        } else {
            HookSource::Project
        },
    })
}

/// `maxTurns` of the Claude Code subagent definition the turn's agent was started from: how
/// many model requests a turn of it may make. `None` for any other agent.
pub(crate) fn subagent_max_turns(turn_context: &TurnContext) -> Option<u32> {
    let role_name = turn_context.session_source.get_agent_role()?;
    let role = crate::agent::role::resolve_role_config(&turn_context.config, &role_name)?;
    role_subagent(role)?.max_turns
}

/// Gives an agent about to start the memory of the Claude Code subagent definition of
/// `role_name` (`memory: user`, `project` or `local`): its instructions after the agent's own
/// and its directory writable, as Claude Code does while auto memory is on.
pub(crate) async fn apply_subagent_memory(config: &mut Config, role_name: Option<&str>) {
    let Some((role_name, subagent)) = role_name.and_then(|role_name| {
        let role = crate::agent::role::resolve_role_config(config, role_name)?;
        Some((role_name, role_subagent(role)?))
    }) else {
        return;
    };
    let Some(memory) = subagent_memory(config, role_name, &subagent).await else {
        return;
    };
    add_subagent_memory(config, &memory);
}

/// Adds a subagent's memory to the configuration of the agent about to start.
fn add_subagent_memory(config: &mut Config, memory: &ClaudeAutoMemory) {
    config.developer_instructions = Some(match config.developer_instructions.take() {
        Some(instructions) if !instructions.is_empty() => {
            format!("{instructions}\n\n{}", memory.instructions)
        }
        _ => memory.instructions.clone(),
    });
    make_memory_writable(config, &memory.dir);
}

/// The memory the subagent `agent_type` keeps, its directory created; `None` without a
/// `memory`, or with auto memory off.
pub(crate) async fn subagent_memory(
    config: &Config,
    agent_type: &str,
    subagent: &Subagent,
) -> Option<ClaudeAutoMemory> {
    let scope = subagent.memory?;
    // Unit tests never read the real home directory's Claude Code settings.
    if cfg!(test) || !codex_claude_compat::enabled() {
        return None;
    }
    let home_dir = dirs::home_dir();
    crate::claude_memory::claude_agent_memory_for(
        &codex_claude_compat::LocalFiles,
        config.cwd.as_path(),
        home_dir.as_deref(),
        &crate::claude_memory::process_env,
        config.active_project.is_trusted(),
        agent_type,
        scope,
    )
    .await
}

/// Lets the sandbox write `dir` too, where the session may write its workspace but `dir`
/// lies outside it, as for auto memory.
pub(crate) fn make_memory_writable(config: &mut Config, dir: &std::path::Path) {
    let Ok(dir) = AbsolutePathBuf::from_absolute_path_checked(dir) else {
        return;
    };
    let Some(profile) = crate::claude_memory::profile_with_writable_memory_dir(
        config.permissions.permission_profile(),
        config.cwd.as_path(),
        &dir,
    ) else {
        return;
    };
    let snapshot = match config.permissions.active_permission_profile() {
        Some(active) => PermissionProfileSnapshot::active_with_profile_workspace_roots(
            profile,
            active,
            config.permissions.profile_workspace_roots().to_vec(),
        ),
        None => PermissionProfileSnapshot::legacy(profile),
    };
    if let Err(err) = config
        .permissions
        .set_permission_profile_from_session_snapshot(snapshot)
    {
        tracing::debug!(
            "the agent memory {} stays read-only: {err}",
            dir.as_path().display()
        );
    }
}

/// Applies the `permissionMode` of the Claude Code subagent definition of `role_name` to the
/// configuration of an agent about to start, where Codex has a counterpart that asks no
/// more than the parent does: `dontAsk`, which denies what would be asked, runs the agent
/// with the approval policy `never`. `default` (and `manual`) keeps the parent's, as Claude
/// Code does under a parent in default mode; `acceptEdits`, `plan`, `auto` and
/// `bypassPermissions` have no counterpart and keep the parent's too.
pub(crate) fn apply_subagent_permission_mode(config: &mut Config, role_name: Option<&str>) {
    let Some(subagent) = role_name
        .and_then(|role_name| crate::agent::role::resolve_role_config(config, role_name))
        .and_then(role_subagent)
    else {
        return;
    };
    if subagent.permission_mode.as_deref() == Some("dontAsk")
        && let Err(err) = config
            .permissions
            .approval_policy
            .set(AskForApproval::Never)
    {
        tracing::warn!(
            "agent {}: `permissionMode` `dontAsk` is not allowed here: {err}",
            subagent.name
        );
    }
}

/// Adds the MCP servers the Claude Code subagent definition of `role_name` defines inline in
/// its `mcpServers` to the configuration of an agent about to start, so that the agent alone
/// has them, beside its parent's. As in Claude Code, a project's agent file brings them only
/// once the project is trusted, while the user's own (`~/.claude/agents`) always does; a
/// server of a name the agent already has is left out, and one the requirements forbid too.
pub(crate) fn apply_subagent_mcp_servers(config: &mut Config, role_name: Option<&str>) {
    let Some(role) =
        role_name.and_then(|role_name| crate::agent::role::resolve_role_config(config, role_name))
    else {
        return;
    };
    let Some(path) = role.config_file.clone() else {
        return;
    };
    let Some(subagent) = role_subagent(role).filter(|subagent| !subagent.mcp_servers.is_empty())
    else {
        return;
    };
    let users_agent = codex_claude_compat::user_config_dir()
        .is_some_and(|dir| path.starts_with(dir.join("agents")))
        || crate::claude_session_agent::is_cli_agent_file(&path);
    if !users_agent && !config.active_project.is_trusted() {
        tracing::warn!(
            "agent {}: the MCP servers of \"{}\" wait for the project to be trusted",
            subagent.name,
            path.display()
        );
        return;
    }
    let env = |name: &str| std::env::var(name).ok();
    let declarations = subagent
        .mcp_servers
        .into_iter()
        .map(|(name, server)| (name, codex_claude_compat::expand_mcp_server(server, &env)))
        .collect::<serde_json::Map<_, _>>();
    let contents = serde_json::json!({ "mcpServers": declarations }).to_string();
    let parsed = match codex_mcp::parse_plugin_mcp_config(config.cwd.as_path(), &contents) {
        Ok(parsed) => parsed,
        Err(err) => {
            tracing::warn!(
                "agent {}: cannot read its MCP servers: {err}",
                subagent.name
            );
            return;
        }
    };
    for error in parsed.errors {
        tracing::warn!("agent {}: skipping an MCP server: {error:?}", subagent.name);
    }
    let mut servers = config.mcp_servers.get().clone();
    for (name, server) in parsed.servers {
        servers.entry(name).or_insert(server);
    }
    if let Err(err) = config.mcp_servers.set(servers) {
        tracing::warn!(
            "agent {}: its MCP servers are not allowed here: {err}",
            subagent.name
        );
    }
}

/// Keeps in the registry only the tools `tools` permits.
pub(super) fn restrict(registry: &mut ToolRegistry, tools: &ToolList) {
    let removed = registry
        .entries()
        .map(|tool| tool.runtime.tool_name())
        .filter(|name| {
            let (model_name, owner) = list_entry(name);
            !tools.permits(&model_name, owner)
        })
        .collect::<Vec<_>>();
    for name in removed {
        registry.remove(&name);
    }
}

/// A tool as a subagent's tool list sees it: the name the model sees, and the Claude tool it
/// serves, if any.
pub(super) fn list_entry(name: &ToolName) -> (String, Option<&'static str>) {
    let model_name = name.to_string();
    let owner = if model_name.starts_with("mcp__") {
        None
    } else {
        owner_of(&name.name)
    };
    (model_name, owner)
}

#[cfg(test)]
#[path = "subagent_tools_tests.rs"]
mod tests;
