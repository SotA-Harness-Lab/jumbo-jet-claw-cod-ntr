// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `Skill`: Claude Code's tool for invoking a skill by name, with arguments.
//!
//! The skill is one of those Codex lists for the turn, read from this machine and expanded
//! as `/<name> <arguments>` expands it (frontmatter left out, headed by its directory, its
//! arguments, `${CLAUDE_SKILL_DIR}` and a plugin's variables filled in, its shell commands
//! run). A `context: fork` skill is delegated to the `Agent` tool, which runs the expanded
//! text in a subagent, in the background unless `background: false` or an earlier
//! invocation of the same skill still runs there. A skill that runs
//! inline sets the effort of the rest of the turn. Added: Claude Code's parameters,
//! description, refusals and result texts.

use std::collections::BTreeMap;
use std::sync::Arc;

use codex_claude_compat::SkillFrontmatter;
use codex_claude_compat::tools::AGENT;
use codex_claude_compat::tools::SKILL;
use codex_claude_compat::tools::bash;
use codex_claude_compat::tools::skill;
use codex_protocol::openai_models::ReasoningEffort;
use codex_protocol::protocol::AgentStatus;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::HookSource;
use codex_protocol::protocol::SkillScope;
use codex_protocol::protocol::TurnSettingsUpdate;
use codex_protocol::protocol::TurnSettingsUpdateOutcome;
use codex_protocol::protocol::WarningEvent;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use codex_utils_absolute_path::AbsolutePathBuf;
use serde::Deserialize;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::ClientAttendance;
use super::PermissionInput;
use super::SkillShell;
use super::ToolSwap;
use super::check_permission;
use super::failed;
use super::output::ClaudeToolOutput;
use super::parse_claude_arguments;
use super::rejected;
use super::running_forks::RUNNING_FORKS;
use crate::agent::agent_resolver::resolve_agent_target;
use crate::function_tool::FunctionCallError;
use crate::session::session::Session;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;

/// Offers `Skill`, which no Codex tool stands for.
pub(super) fn install(swap: &mut ToolSwap<'_>) {
    swap.add(SkillHandler);
}

struct SkillHandler;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillArgs {
    skill: String,
    #[serde(default)]
    args: Option<String>,
}

impl ToolExecutor<ToolInvocation> for SkillHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(SKILL)
    }

    fn spec(&self) -> ToolSpec {
        let properties = BTreeMap::from([
            (
                "skill".to_string(),
                JsonSchema::string(Some(skill::SKILL_PARAM_DESCRIPTION.to_string())),
            ),
            (
                "args".to_string(),
                JsonSchema::string(Some(skill::ARGS_PARAM_DESCRIPTION.to_string())),
            ),
        ]);
        ToolSpec::Function(ResponsesApiTool {
            name: SKILL.to_string(),
            description: skill::DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(vec!["skill".to_string()]),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(handle_call(invocation))
    }
}

impl CoreToolRuntime for SkillHandler {
    /// Takes a `PreToolUse` hook's input only when the tool can read it, so that a rewrite it
    /// cannot take stops the call before the tool is said to have started.
    fn with_updated_hook_input(
        &self,
        invocation: &ToolInvocation,
        updated_input: serde_json::Value,
    ) -> Result<ToolPayload, FunctionCallError> {
        super::with_validated_hook_input(None, invocation, updated_input, |arguments| {
            super::claude_input::<SkillArgs>(SKILL, arguments)
        })
    }

    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

/// The text of each skill a subagent's `skills` names, to start the agent with, as Claude
/// Code preloads them: the first [`skill::MAX_PRELOADED_SKILLS`] distinct names, each found
/// among the skills the model may invoke this turn by [`skill::resolve_preloaded_skill`] and
/// expanded as the `Skill` tool expands it. One that is not found or cannot be read is left
/// out, with a line in the log.
pub(super) async fn preloaded_skills(
    invocation: &ToolInvocation,
    agent_type: &str,
    names: &[String],
) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    let environments = invocation
        .session
        .services
        .turn_environments
        .snapshot()
        .await;
    let snapshot = invocation
        .session
        .host_skills_for_step(&invocation.step_context.turn, &environments)
        .await;
    let outcome = snapshot.outcome();
    let invocable = outcome
        .skills
        .iter()
        .filter(|candidate| {
            outcome.is_skill_enabled(candidate) && candidate.allows_implicit_invocation()
        })
        .collect::<Vec<_>>();
    let available = invocable
        .iter()
        .map(|candidate| candidate.name.as_str())
        .collect::<Vec<_>>();
    let session_id = invocation.session.session_id().to_string();
    let variables = crate::session::turn::claude_skill_variables(&invocation.step_context);
    let mut wanted = Vec::new();
    for name in names {
        let name = skill::normalize_name(name);
        if !name.is_empty() && !wanted.contains(&name) {
            wanted.push(name);
        }
    }
    wanted.truncate(skill::MAX_PRELOADED_SKILLS);
    let mut texts = Vec::new();
    for name in wanted {
        let Some(found) = skill::resolve_preloaded_skill(&available, agent_type, name)
            .and_then(|found| invocable.iter().find(|candidate| candidate.name == found))
        else {
            tracing::warn!("agent {agent_type}: skill {name} of its skills was not found");
            continue;
        };
        let Ok(path) = found.path_to_skills_md.to_abs_path() else {
            tracing::warn!("agent {agent_type}: skill {name} is not a file on this machine");
            continue;
        };
        let contents = match tokio::fs::read_to_string(path.as_path()).await {
            Ok(contents) => contents,
            Err(err) => {
                tracing::warn!("agent {agent_type}: cannot read skill {name}: {err}");
                continue;
            }
        };
        let skill_dir = path
            .as_path()
            .parent()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default();
        let expanded = codex_claude_compat::render_invoked_skill(
            &contents,
            &skill_dir,
            &session_id,
            /*arguments*/ "",
        );
        texts.push(skill::result_text(
            &found.name,
            &variables.substitute(expanded),
        ));
    }
    texts
}

async fn handle_call(invocation: ToolInvocation) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
    let args: SkillArgs = parse_claude_arguments(SKILL, &invocation)?;
    let name = skill::normalize_name(&args.skill).to_string();

    let environments = invocation
        .session
        .services
        .turn_environments
        .snapshot()
        .await;
    let snapshot = invocation
        .session
        .host_skills_for_step(&invocation.step_context.turn, &environments)
        .await;
    let outcome = snapshot.outcome();
    let Some(found) = outcome
        .skills
        .iter()
        .find(|candidate| candidate.name == name && outcome.is_skill_enabled(candidate))
    else {
        return Err(rejected(&skill::unknown_skill_message(&name)));
    };
    if !found.allows_implicit_invocation() {
        return Err(rejected(&skill::model_invocation_disabled_message(&name)));
    }
    let _permission = check_permission(&invocation, SKILL, PermissionInput::Content(&name)).await?;

    let Ok(path) = found.path_to_skills_md.to_abs_path() else {
        return Err(failed(format!(
            "Skill {name} is not a file on this machine and cannot be loaded with the {SKILL} tool."
        )));
    };
    let contents = tokio::fs::read_to_string(path.as_path())
        .await
        .map_err(|err| failed(format!("Failed to read skill {name}: {err}")))?;
    let skill_dir = path
        .as_path()
        .parent()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    let session_id = invocation.session.session_id().to_string();
    let expanded = codex_claude_compat::render_invoked_skill(
        &contents,
        &skill_dir,
        &session_id,
        args.args.as_deref().unwrap_or_default(),
    );
    let variables = crate::session::turn::claude_skill_variables(&invocation.step_context);
    let expanded = codex_claude_compat::substitute_in_plugin_content(
        variables.substitute(expanded),
        path.as_path(),
    );
    let frontmatter = codex_claude_compat::skill_frontmatter_at(&contents, path.as_path());
    let grants = codex_skills_extension::skill_tool_grants(
        &contents,
        &path.as_path().to_string_lossy(),
        variables.project_dir.as_deref(),
    );
    let agent = invocation
        .step_context
        .tool_router
        .registered_tool(&ToolName::plain(AGENT))
        .map(|tool| Arc::clone(&tool.runtime))
        .filter(|_| frontmatter.context_fork);
    // The skill's shell commands run now, and their output takes their place; one that is
    // refused or fails stops the invocation.
    let expanded = SkillShell::new(
        &invocation.session,
        &invocation.step_context,
        &invocation.cancellation_token,
        grants.clone(),
        agent.is_some() && frontmatter.agent.is_some(),
    )
    .expand(&expanded)
    .await
    .map_err(failed)?;
    if let Some(agent) = agent {
        return run_forked(&invocation, agent, &name, &expanded, &frontmatter).await;
    }
    register_skill_hooks(
        &invocation.session,
        &invocation.step_context.turn,
        &found.name,
        &path,
        found.scope,
        found.plugin_id.as_deref(),
        &contents,
    )
    .await;
    // The skill's `effort` holds for the rest of this turn.
    apply_skill_effort(&invocation, &frontmatter).await;
    // The skill's `allowed-tools` run without asking for the rest of this turn, and its
    // `disallowed-tools` are taken away from the next request on.
    codex_skills_extension::deny_skill_tools(
        &invocation.step_context.turn.extension_data,
        &contents,
    );
    codex_skills_extension::grant_skill_tools(&invocation.step_context.turn.extension_data, grants);
    Ok(boxed_tool_output(
        ClaudeToolOutput::new(
            skill::result_text(&name, &expanded),
            json!({ "success": true, "commandName": name }),
        )
        .with_invoked_skill(&name),
    ))
}

/// Registers the hooks the frontmatter of the skill `name` (its `SKILL.md` at `path`, holding
/// `contents`) declares, for the rest of the session, as Claude Code registers them when the
/// skill is invoked; the caller leaves out a `context: fork` skill, which registers none. A
/// project's skill registers them only once the project is trusted, as a project's settings
/// files' hooks wait for it. What is left out is told as a warning.
pub(crate) async fn register_skill_hooks(
    session: &Session,
    turn_context: &TurnContext,
    name: &str,
    path: &AbsolutePathBuf,
    scope: SkillScope,
    plugin_id: Option<&str>,
    contents: &str,
) {
    let Some(hooks) = codex_claude_compat::frontmatter_hooks(contents) else {
        return;
    };
    let (source, limit_source) = match (plugin_id, scope) {
        (Some(plugin_id), _) => (HookSource::Plugin, format!("plugin:{plugin_id}")),
        (None, SkillScope::User) => (HookSource::User, "user".to_string()),
        (None, SkillScope::Repo) => (HookSource::Project, "project".to_string()),
        (None, SkillScope::System | SkillScope::Admin) => {
            (HookSource::System, "system".to_string())
        }
    };
    let config = &turn_context.config;
    let warnings = if source == HookSource::Project
        && !config.active_project.is_trusted()
        && !config.bypass_hook_trust
    {
        vec![format!(
            "the hooks of skill \"{name}\" wait for the project to be trusted: {}",
            path.display()
        )]
    } else {
        let Some(dir) = path.parent() else {
            return;
        };
        session
            .hooks()
            .register_frontmatter_hooks(codex_hooks::FrontmatterHooks {
                name: name.to_string(),
                path: path.clone(),
                hooks,
                owner: codex_hooks::FrontmatterHookOwner::Skill { dir, limit_source },
                source,
            })
    };
    for message in warnings {
        session
            .send_event(turn_context, EventMsg::Warning(WarningEvent { message }))
            .await;
    }
}

/// Sets the rest of the turn `turn` to the `effort` of a skill that runs inline, and with
/// `with_model` (a skill the user invoked as `/<name>`) to its `model`, mapped to a Codex
/// model through `[hooks.models]` of `ccn-config.toml` and left out when no entry fits.
/// Whether the turn's settings changed.
pub(crate) async fn apply_skill_turn_settings(
    session: &Session,
    turn: &TurnContext,
    frontmatter: &SkillFrontmatter,
    with_model: bool,
) -> bool {
    let effort = frontmatter
        .effort
        .as_deref()
        .and_then(codex_claude_compat::codex_effort)
        .and_then(|effort| effort.parse::<ReasoningEffort>().ok());
    let model = frontmatter
        .model
        .as_deref()
        .filter(|_| with_model)
        .and_then(|model| turn.config.mod_config.hooks.model_for(Some(model)))
        .map(str::to_string);
    if effort.is_none() && model.is_none() {
        return false;
    }
    let update = TurnSettingsUpdate {
        model,
        effort: effort.map(Some),
        ..Default::default()
    };
    match session
        .apply_skill_turn_settings(&turn.sub_id, update)
        .await
    {
        TurnSettingsUpdateOutcome::Applied => true,
        outcome => {
            tracing::warn!("the model or effort of a skill was not applied: {outcome:?}");
            false
        }
    }
}

/// Sets the effort of the rest of the turn to the skill's `effort`. The model stays the
/// session's, as Claude Code keeps it for a skill the model invokes.
async fn apply_skill_effort(invocation: &ToolInvocation, frontmatter: &SkillFrontmatter) {
    apply_skill_turn_settings(
        &invocation.session,
        &invocation.step_context.turn,
        frontmatter,
        /*with_model*/ false,
    )
    .await;
}

/// Whether a `context: fork` skill runs in the background, as Claude Code runs it unless its
/// `background` is `false`: not in a session nobody attends (`jjcn exec`, a program's
/// app-server), in a VS Code client, or with `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` set.
/// An earlier invocation that still runs is the caller's to check
/// ([`earlier_invocation_runs`]).
fn runs_in_background(invocation: &ToolInvocation, frontmatter: &SkillFrontmatter) -> bool {
    frontmatter.background != Some(false)
        && ClientAttendance::of_invocation(invocation) == bash::Attendance::Attended
        && !matches!(
            invocation.step_context.turn.session_source,
            codex_protocol::protocol::SessionSource::VSCode
        )
        && !codex_claude_compat::background_tasks_disabled(
            std::env::var(codex_claude_compat::DISABLE_BACKGROUND_TASKS_ENV)
                .ok()
                .as_deref(),
        )
}

/// Whether an agent that an earlier invocation of the skill `name` started in the background
/// of this session is still at work; the agents that have ended are forgotten.
async fn earlier_invocation_runs(invocation: &ToolInvocation, name: &str) -> bool {
    let session = invocation.session.session_id();
    let started = RUNNING_FORKS.started_for(session, name);
    if started.is_empty() {
        return false;
    }
    let control = invocation
        .session
        .services
        .local_agent_runtime
        .control(session);
    let mut ended = Vec::new();
    for agent in &started {
        // An agent that was closed is no longer found.
        if !matches!(
            control.get_status(*agent).await,
            AgentStatus::PendingInit | AgentStatus::Running
        ) {
            ended.push(*agent);
        }
    }
    RUNNING_FORKS.ended(session, name, &ended);
    ended.len() < started.len()
}

/// Runs a `context: fork` skill as Claude Code runs it: its expanded text is the prompt of
/// a subagent of the type `agent` names (`general-purpose` when it names none), with the
/// skill's `model` (through `[hooks.models]` of `ccn-config.toml`) and `effort`, started by
/// the `Agent` tool, in the background (see [`runs_in_background`]) or waited for, in which
/// case the subagent's answer is the result. It is waited for too while an agent of an
/// earlier invocation of the same skill still runs in the background.
async fn run_forked(
    invocation: &ToolInvocation,
    agent: Arc<dyn CoreToolRuntime>,
    name: &str,
    prompt: &str,
    frontmatter: &SkillFrontmatter,
) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
    let mut arguments = Map::new();
    arguments.insert("description".to_string(), json!(format!("Skill {name}")));
    arguments.insert("prompt".to_string(), json!(prompt));
    if let Some(agent_type) = &frontmatter.agent {
        arguments.insert("subagent_type".to_string(), json!(agent_type));
    }
    if let Some(model) = frontmatter.model.as_deref().and_then(|model| {
        invocation
            .step_context
            .turn
            .config
            .mod_config
            .hooks
            .model_for(Some(model))
    }) {
        arguments.insert("model".to_string(), json!(model));
    }
    if let Some(effort) = &frontmatter.effort {
        arguments.insert("effort".to_string(), json!(effort));
    }
    let background = runs_in_background(invocation, frontmatter)
        && !earlier_invocation_runs(invocation, name).await;
    if background {
        arguments.insert("run_in_background".to_string(), json!(true));
    }
    let payload = ToolPayload::Function {
        arguments: Value::Object(arguments).to_string(),
    };
    let output = agent
        .handle(ToolInvocation {
            tool_name: ToolName::plain(AGENT),
            payload: payload.clone(),
            ..invocation.clone()
        })
        .await?;
    if background {
        // The `Agent` tool's notice that the subagent started; its answer comes later, as
        // that of any agent in the background.
        let agent_id = output
            .post_tool_use_response(/*call_id*/ "", &payload)
            .and_then(|response| Some(response.get("agentId")?.as_str()?.to_string()));
        if let Some(agent_id) = agent_id
            && let Ok(agent) = resolve_agent_target(
                &invocation.session,
                &invocation.step_context.turn,
                &agent_id,
            )
            .await
        {
            RUNNING_FORKS.started(invocation.session.session_id(), name, agent);
        }
        return Ok(output);
    }
    let result = match output.code_mode_result(&payload).into_json() {
        Value::String(text) => text,
        other => other.to_string(),
    };
    Ok(boxed_tool_output(ClaudeToolOutput::new(
        skill::forked_result_text(name, &result),
        json!({
            "success": true,
            "commandName": name,
            "status": "forked",
            "result": result,
        }),
    )))
}
