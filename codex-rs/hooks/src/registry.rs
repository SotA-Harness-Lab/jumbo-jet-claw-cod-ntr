// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: read Claude Code's configuration in place; run more of Claude Code's hooks;
// run the hooks of skills and subagents

use crate::engine::ClaudeHooksEngine;
use crate::engine::CommandShell;
use crate::engine::ConfiguredHandler;
use crate::engine::ConfiguredHandlerKind;
use crate::engine::HookListEntry;
use crate::engine::claude_settings::ClaudeHookSettings;
use crate::engine::claude_settings::ClaudeSettingsStamp;
use crate::engine::command_runner::CommandHookRuntime;
use crate::engine::discovery::DiscoveryMode;
use crate::events::claude_only::ClaudeOnlyEvent;
use crate::events::claude_only::ConfigChangeRequest;
use crate::events::claude_only::CwdChangedRequest;
use crate::events::claude_only::ElicitationAnswer;
use crate::events::claude_only::ElicitationHookRequest;
use crate::events::claude_only::ElicitationResultRequest;
use crate::events::claude_only::InstructionsLoadedRequest;
use crate::events::claude_only::NotificationRequest;
use crate::events::claude_only::PostToolUseFailureOutcome;
use crate::events::claude_only::PostToolUseFailureRequest;
use crate::events::claude_only::StopFailureRequest;
use crate::events::compact::PostCompactRequest;
use crate::events::compact::PreCompactOutcome;
use crate::events::compact::PreCompactRequest;
use crate::events::compact::StatelessHookOutcome;
use crate::events::interrupt::InterruptOutcome;
use crate::events::interrupt::InterruptRequest;
use crate::events::permission_request::PermissionRequestOutcome;
use crate::events::permission_request::PermissionRequestRequest;
use crate::events::post_tool_use::PostToolUseOutcome;
use crate::events::post_tool_use::PostToolUseRequest;
use crate::events::pre_tool_use::PreToolUseOutcome;
use crate::events::pre_tool_use::PreToolUseRequest;
use crate::events::session_end::SessionEndOutcome;
use crate::events::session_end::SessionEndRequest;
use crate::events::session_start::SessionStartOutcome;
use crate::events::session_start::SessionStartRequest;
use crate::events::stop::StopOutcome;
use crate::events::stop::StopRequest;
use crate::events::user_prompt_submit::UserPromptSubmitOutcome;
use crate::events::user_prompt_submit::UserPromptSubmitRequest;
use crate::mcp::HookMcpExecutor;
use crate::scoped::FrontmatterHooks;
use crate::scoped::RegistrationContext;
use crate::types::Hook;
use crate::types::HookEvent;
use crate::types::HookPayload;
use crate::types::HookResponse;
use async_channel::Receiver;
use codex_config::ConfigLayerStack;
use codex_plugin::ExecutorPluginHookSource;
use codex_plugin::PluginHookSource;
use codex_protocol::ThreadId;
use codex_protocol::protocol::HookCompletedEvent;
use codex_protocol::protocol::HookEventName;
use codex_protocol::protocol::HookExecutionMode;
use codex_protocol::shell_environment::scrub_non_inheritable_env_vars;
use std::borrow::Cow;
use std::ffi::OsString;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;

#[derive(Default, Clone)]
pub struct HooksConfig {
    pub legacy_notify_argv: Option<Vec<String>>,
    pub feature_enabled: bool,
    pub managed_only: bool,
    pub bypass_hook_trust: bool,
    pub config_layer_stack: Option<ConfigLayerStack>,
    pub plugin_hook_sources: Vec<PluginHookSource>,
    pub plugin_hook_load_warnings: Vec<String>,
    pub shell_program: Option<String>,
    pub shell_args: Vec<String>,
    /// Claude Code's settings files whose hooks run too.
    pub claude_settings: Option<crate::ClaudeHookSettings>,
}

impl HooksConfig {
    /// A local preference cannot disable managed hooks in an explicit session.
    pub fn validate_explicit_enablement(&self, required: Option<bool>) -> anyhow::Result<()> {
        if self.feature_enabled || required == Some(false) {
            return Ok(());
        }
        let discovered = crate::engine::discovery::discover_handlers(
            self.config_layer_stack.as_ref(),
            Vec::new(),
            Vec::new(),
            /*bypass_hook_trust*/ false,
            DiscoveryMode::ManagedOnly,
        );
        anyhow::ensure!(
            discovered.required_load_errors.is_empty()
                && discovered.managed_layer_errors.is_empty()
                && !discovered.hook_entries.iter().any(|hook| hook.is_managed),
            "explicit isolation cannot disable managed hooks"
        );
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookListOutcome {
    pub hooks: Vec<HookListEntry>,
    pub warnings: Vec<String>,
}

#[derive(Clone)]
pub struct Hooks {
    // TODO: Once legacy `notify` is removed, capture this snapshot in `CommandHookRuntime::new`
    // and remove the environment plumbing from `Hooks` and `from_config`.
    environment: Arc<Vec<(OsString, OsString)>>,
    after_agent: Arc<[Hook]>,
    engine: ClaudeHooksEngine,
    plugin_hook_sources: Arc<[PluginHookSource]>,
    plugin_hook_load_warnings: Arc<[String]>,
    /// Claude Code's settings files as they were when the hooks were read from them.
    claude_settings_stamp: Option<Arc<ClaudeSettingsStamp>>,
    /// Where Claude Code's settings files are, for the hooks skills and subagents register.
    claude_settings: Option<Arc<ClaudeHookSettings>>,
    /// Whether skills and subagents may register hooks: hooks are on, and the managed
    /// requirements do not allow managed hooks only.
    admits_frontmatter_hooks: bool,
}

impl Hooks {
    /// Bind this session's hook runtime and output files to its thread, rejecting unloadable
    /// required managed hooks.
    pub fn new(
        config: HooksConfig,
        thread_id: ThreadId,
        mcp_executor: Arc<dyn HookMcpExecutor>,
    ) -> anyhow::Result<(Self, Receiver<codex_protocol::protocol::HookCompletedEvent>)> {
        let (result_sender, result_receiver) = async_channel::unbounded();
        let environment = Arc::new(std::env::vars_os().collect());
        let hooks = Self::from_config(config, mcp_executor, Arc::clone(&environment), |shell| {
            CommandHookRuntime::new(shell, environment, thread_id, result_sender)
        });
        crate::engine::discovery::ensure_required_hooks_loaded(
            hooks.engine.required_load_errors(),
        )?;
        Ok((hooks, result_receiver))
    }

    /// Preserve in-flight background hooks while applying a refreshed configuration. The
    /// hooks skills and subagents registered stay.
    pub fn reconfigured(&self, config: HooksConfig) -> Self {
        let mut hooks = Self::from_config(
            config,
            Arc::clone(&self.engine.mcp_executor),
            Arc::clone(&self.environment),
            |shell| self.engine.command_runtime.reconfigured(shell),
        );
        hooks.engine.scoped = Arc::clone(&self.engine.scoped);
        hooks
    }

    /// Registers the hooks of a skill's or a subagent's frontmatter for the rest of the
    /// session, in place of those the same file registered before, and returns what was left
    /// out, as warnings. They run after the settings files' hooks, in every copy of these
    /// hooks, and as the settings files' hooks run: without Codex's per-hook trust, which the
    /// caller stands in for. Nothing is registered when hooks are off, a settings file sets
    /// `disableAllHooks`, or managed requirements allow managed hooks only.
    pub fn register_frontmatter_hooks(&self, declaration: FrontmatterHooks) -> Vec<String> {
        if !self.admits_frontmatter_hooks {
            return Vec::new();
        }
        let (env, http_policy) = match self.claude_settings.as_deref() {
            Some(settings) => {
                if crate::engine::claude_settings::disables_all_hooks(settings) {
                    return Vec::new();
                }
                (
                    crate::engine::discovery::claude_hook_env(settings),
                    crate::engine::claude_settings::settings_http_hook_policy(settings),
                )
            }
            None => Default::default(),
        };
        self.engine.scoped.register(
            declaration,
            RegistrationContext {
                env,
                http_policy: &http_policy,
            },
        )
    }

    /// The engine with the hooks skills and subagents registered.
    fn engine(&self) -> Cow<'_, ClaudeHooksEngine> {
        self.engine.with_scoped_hooks()
    }

    pub fn matches_plugin_hooks<'a>(
        &self,
        sources: impl IntoIterator<Item = &'a PluginHookSource>,
        warnings: impl IntoIterator<Item = &'a String>,
    ) -> bool {
        self.plugin_hook_sources.iter().eq(sources)
            && self.plugin_hook_load_warnings.iter().eq(warnings)
    }

    /// Adds only owner-admitted requirements hooks; execution remains scoped to their environment.
    pub fn with_environment_hooks(
        &self,
        sources: Vec<crate::EnvironmentHookSource>,
        executor: Arc<dyn crate::HookEnvironmentExecutor>,
    ) -> Self {
        let discovered = self.discover_environment_hooks(sources);
        let mut hooks = self.clone();
        hooks.engine.command_runtime.environment_executor = Some(executor);
        if !discovered.handlers.is_empty() {
            Arc::make_mut(&mut hooks.engine.handlers).extend(discovered.handlers);
        }
        if !discovered.warnings.is_empty() {
            let mut warnings = hooks.engine.warnings.to_vec();
            warnings.extend(discovered.warnings);
            hooks.engine.warnings = warnings.into();
        }
        hooks
    }

    /// List this session's declarations, including hooks that are disabled or not yet trusted.
    pub fn list_with_environment_hooks(
        &self,
        sources: Vec<crate::EnvironmentHookSource>,
    ) -> HookListOutcome {
        let discovered = self.discover_environment_hooks(sources);
        let mut hooks = self.engine.hook_entries.as_ref().clone();
        hooks.extend(discovered.hook_entries);
        let mut warnings = self.engine.warnings.to_vec();
        warnings.extend(discovered.warnings);
        HookListOutcome { hooks, warnings }
    }

    fn discover_environment_hooks(
        &self,
        sources: Vec<crate::EnvironmentHookSource>,
    ) -> crate::engine::discovery::DiscoveryResult {
        if !self.engine.enabled {
            return crate::engine::discovery::DiscoveryResult::default();
        }
        let display_order = self
            .engine
            .hook_entries
            .last()
            .map_or(0, |entry| entry.display_order.saturating_add(1));
        crate::engine::discovery::discover_environment_hooks(sources, display_order)
    }

    pub fn with_executor_hooks(&self, executor_hooks: Vec<ExecutorPluginHookSource>) -> Self {
        let mut hooks = self.clone();
        hooks.engine.set_executor_hooks(executor_hooks);
        hooks
    }

    /// Without a fixed catalog, any managed tool matcher could apply.
    pub fn validate_explicit_session(&self, tool_names: Option<&[&str]>) -> anyhow::Result<()> {
        crate::engine::discovery::ensure_required_hooks_loaded(&self.engine.managed_layer_errors)?;
        for handler in self.engine.handlers.iter() {
            if !matches!(handler.kind, ConfiguredHandlerKind::McpTool { .. }) {
                continue;
            }
            let matches = |input| {
                crate::events::common::matches_matcher(handler.matcher.as_ref(), Some(input))
            };
            let applies = match handler.event_name {
                HookEventName::PreToolUse
                | HookEventName::PostToolUse
                | HookEventName::PermissionRequest => {
                    tool_names.is_none_or(|names| names.iter().copied().any(matches))
                }
                HookEventName::SessionStart => matches("startup") || matches("compact"),
                HookEventName::SubagentStart | HookEventName::SubagentStop => false,
                _ => true,
            };
            anyhow::ensure!(!applies, "explicit isolation cannot run a managed MCP hook");
        }
        Ok(())
    }

    pub fn for_memory_consolidation(&self, executor_hooks: Vec<ExecutorPluginHookSource>) -> Self {
        let mut hooks = self.with_executor_hooks(executor_hooks);
        Arc::make_mut(&mut hooks.engine.handlers)
            .retain(ConfiguredHandler::runs_for_memory_consolidation);
        // Claude Code's settings hooks are the user's or a project's, never internal work's,
        // and so are the hooks of skills and subagents.
        hooks.engine.claude_only_handlers = Arc::default();
        hooks.engine.scoped = Arc::default();
        hooks
    }

    fn from_config(
        mut config: HooksConfig,
        mcp_executor: Arc<dyn HookMcpExecutor>,
        environment: Arc<Vec<(OsString, OsString)>>,
        build_runtime: impl FnOnce(CommandShell) -> CommandHookRuntime,
    ) -> Self {
        let command_runtime = build_runtime(CommandShell {
            program: config.shell_program.take().unwrap_or_default(),
            args: std::mem::take(&mut config.shell_args),
        });
        // Taken before the files are read, so that a write while they are read shows as a
        // change.
        let claude_settings_stamp = config
            .claude_settings
            .as_ref()
            .filter(|_| !config.managed_only)
            .map(|settings| Arc::new(ClaudeSettingsStamp::of(settings)));
        let admits_frontmatter_hooks = config.feature_enabled
            && !config.config_layer_stack.as_ref().is_some_and(|stack| {
                stack
                    .requirements()
                    .allow_managed_hooks_only
                    .as_ref()
                    .is_some_and(|requirement| requirement.value)
            });
        let engine = ClaudeHooksEngine::from_config(&config, command_runtime, mcp_executor);
        let after_agent = config
            .legacy_notify_argv
            .filter(|argv| !config.managed_only && !argv.is_empty() && !argv[0].is_empty())
            .map(|argv| crate::legacy_notify::notify_hook(argv, Arc::clone(&environment)))
            .into_iter()
            .collect();
        Self {
            environment,
            after_agent,
            engine,
            plugin_hook_sources: config.plugin_hook_sources.into(),
            plugin_hook_load_warnings: config.plugin_hook_load_warnings.into(),
            claude_settings_stamp,
            claude_settings: config.claude_settings.map(Arc::new),
            admits_frontmatter_hooks,
        }
    }

    /// Whether one of Claude Code's settings files these hooks were read from was written,
    /// created or removed since, so that the hooks are to be read again.
    pub fn claude_settings_changed(&self) -> bool {
        self.claude_settings_stamp
            .as_ref()
            .is_some_and(|stamp| stamp.changed())
    }

    /// The notices of `asyncRewake` handlers that exited with code 2, for the session to give
    /// the model; the same receiver for every reconfiguration of these hooks.
    pub fn async_rewakes(&self) -> Receiver<crate::AsyncRewake> {
        self.engine.command_runtime.async_rewakes()
    }

    /// Abort and join outstanding async hooks during session shutdown.
    pub async fn shutdown(&self) {
        self.engine.command_runtime.shutdown().await;
    }

    pub fn startup_warnings(&self) -> &[String] {
        self.engine.warnings()
    }

    fn hooks_for_event(&self, hook_event: &HookEvent) -> &[Hook] {
        match hook_event {
            HookEvent::AfterAgent { .. } => &self.after_agent,
        }
    }

    pub async fn dispatch(&self, hook_payload: HookPayload) -> Vec<HookResponse> {
        let hooks = self.hooks_for_event(&hook_payload.hook_event);
        let mut outcomes = Vec::with_capacity(hooks.len());
        for hook in hooks {
            let outcome = hook.execute(&hook_payload).await;
            let should_abort_operation = outcome.result.should_abort_operation();
            outcomes.push(outcome);
            if should_abort_operation {
                break;
            }
        }

        outcomes
    }

    pub fn preview_session_start(
        &self,
        request: &SessionStartRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_session_start(request)
    }

    pub fn preview_pre_tool_use(
        &self,
        request: &PreToolUseRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_pre_tool_use(request)
    }

    pub fn preview_permission_request(
        &self,
        request: &PermissionRequestRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_permission_request(request)
    }

    /// Maximum configured timeout among PermissionRequest hooks.
    ///
    /// Matching handlers run concurrently, so their aggregate timeout is bounded by this maximum.
    pub fn max_permission_request_timeout(&self) -> Duration {
        self.engine().max_permission_request_timeout()
    }

    /// Check the same names used by PostToolUse before preparing a large tool response.
    pub fn has_post_tool_use_match(&self, name: &str, aliases: &[String]) -> bool {
        let inputs = crate::events::common::matcher_inputs(name, aliases);
        crate::engine::dispatcher::matching_handlers(
            &self.engine().handlers,
            HookEventName::PostToolUse,
            &inputs,
        )
        .next()
        .is_some()
    }

    /// Whether any matching PreToolUse handler can block or rewrite a call.
    pub fn has_blocking_pre_tool_use(&self, names: &[&str]) -> bool {
        crate::engine::dispatcher::matching_handlers(
            &self.engine().handlers,
            HookEventName::PreToolUse,
            names,
        )
        .any(ConfiguredHandler::can_apply_control_effects)
    }

    pub fn preview_post_tool_use(
        &self,
        request: &PostToolUseRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_post_tool_use(request)
    }

    pub async fn run_session_start(
        &self,
        request: SessionStartRequest,
        turn_id: Option<String>,
    ) -> SessionStartOutcome {
        self.engine().run_session_start(request, turn_id).await
    }

    pub async fn run_pre_tool_use(&self, request: PreToolUseRequest) -> PreToolUseOutcome {
        self.engine().run_pre_tool_use(request).await
    }

    pub async fn run_permission_request(
        &self,
        request: PermissionRequestRequest,
    ) -> PermissionRequestOutcome {
        self.engine().run_permission_request(request).await
    }

    pub async fn run_post_tool_use(&self, request: PostToolUseRequest) -> PostToolUseOutcome {
        self.engine().run_post_tool_use(request).await
    }

    pub fn preview_pre_compact(
        &self,
        request: &PreCompactRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_pre_compact(request)
    }

    pub async fn run_pre_compact(&self, request: PreCompactRequest) -> PreCompactOutcome {
        self.engine().run_pre_compact(request).await
    }

    pub fn preview_post_compact(
        &self,
        request: &PostCompactRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_post_compact(request)
    }

    pub async fn run_post_compact(&self, request: PostCompactRequest) -> StatelessHookOutcome {
        self.engine().run_post_compact(request).await
    }

    pub fn preview_user_prompt_submit(
        &self,
        request: &UserPromptSubmitRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_user_prompt_submit(request)
    }

    pub async fn run_user_prompt_submit(
        &self,
        request: UserPromptSubmitRequest,
    ) -> UserPromptSubmitOutcome {
        self.engine().run_user_prompt_submit(request).await
    }

    pub fn preview_stop(
        &self,
        request: &StopRequest,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_stop(request)
    }

    pub async fn run_stop(&self, request: StopRequest) -> StopOutcome {
        self.engine().run_stop(request).await
    }

    pub fn preview_session_end(&self) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_session_end()
    }

    pub async fn run_session_end(&self, request: SessionEndRequest) -> SessionEndOutcome {
        self.engine().run_session_end(request).await
    }

    pub fn preview_interrupt(&self) -> Vec<codex_protocol::protocol::HookRunSummary> {
        self.engine().preview_interrupt()
    }

    pub async fn run_interrupt(&self, request: InterruptRequest) -> InterruptOutcome {
        self.engine().run_interrupt(request).await
    }

    /// Whether Claude Code's settings declare `Notification` hooks.
    pub fn has_notification_hooks(&self) -> bool {
        self.engine()
            .has_claude_only_handlers(ClaudeOnlyEvent::Notification)
    }

    /// Starts Claude Code's `Notification` hooks in the background while Codex waits for
    /// the user.
    pub fn spawn_notification(&self, request: NotificationRequest) {
        self.engine().spawn_notification(request);
    }

    /// Whether Claude Code's settings declare `PostToolUseFailure` hooks.
    pub fn has_post_tool_use_failure_hooks(&self) -> bool {
        self.engine()
            .has_claude_only_handlers(ClaudeOnlyEvent::PostToolUseFailure)
    }

    /// Runs Claude Code's `PostToolUseFailure` hooks after a tool call failed.
    pub async fn run_post_tool_use_failure(
        &self,
        request: PostToolUseFailureRequest,
    ) -> PostToolUseFailureOutcome {
        self.engine().run_post_tool_use_failure(request).await
    }

    /// Whether Claude Code's settings declare `StopFailure` hooks.
    pub fn has_stop_failure_hooks(&self) -> bool {
        self.engine()
            .has_claude_only_handlers(ClaudeOnlyEvent::StopFailure)
    }

    /// Starts Claude Code's `StopFailure` hooks in the background after a turn ended on an
    /// error.
    pub fn spawn_stop_failure(&self, request: StopFailureRequest) {
        self.engine().spawn_stop_failure(request);
    }

    /// Whether Claude Code's settings declare `InstructionsLoaded` hooks.
    pub fn has_instructions_loaded_hooks(&self) -> bool {
        self.engine
            .has_claude_only_handlers(ClaudeOnlyEvent::InstructionsLoaded)
    }

    /// Starts Claude Code's `InstructionsLoaded` hooks for an instruction file that went into
    /// the context, without waiting for them.
    pub fn spawn_instructions_loaded(&self, request: InstructionsLoadedRequest) {
        self.engine.spawn_instructions_loaded(request);
    }

    /// Whether Claude Code's settings declare `CwdChanged` hooks.
    pub fn has_cwd_changed_hooks(&self) -> bool {
        self.engine()
            .has_claude_only_handlers(ClaudeOnlyEvent::CwdChanged)
    }

    /// Runs Claude Code's `CwdChanged` hooks after a command changed the session's directory.
    pub async fn run_cwd_changed(&self, request: CwdChangedRequest) {
        self.engine().run_cwd_changed(request).await;
    }

    /// Whether Claude Code's settings declare `ConfigChange` hooks.
    pub fn has_config_change_hooks(&self) -> bool {
        self.engine()
            .has_claude_only_handlers(ClaudeOnlyEvent::ConfigChange)
    }

    /// Runs Claude Code's `ConfigChange` hooks for a changed settings file; `true` when one
    /// blocks the change.
    pub async fn run_config_change(&self, request: ConfigChangeRequest) -> bool {
        self.engine().run_config_change(request).await
    }

    /// Whether Claude Code's settings declare `Elicitation` or `ElicitationResult` hooks.
    pub fn has_elicitation_hooks(&self) -> bool {
        self.engine()
            .has_claude_only_handlers(ClaudeOnlyEvent::Elicitation)
            || self
                .engine()
                .has_claude_only_handlers(ClaudeOnlyEvent::ElicitationResult)
    }

    /// Runs Claude Code's `Elicitation` hooks before the user is asked.
    pub async fn run_elicitation(
        &self,
        request: ElicitationHookRequest,
    ) -> Option<ElicitationAnswer> {
        self.engine().run_elicitation(request).await
    }

    /// Runs Claude Code's `ElicitationResult` hooks on the user's answer.
    pub async fn run_elicitation_result(
        &self,
        request: ElicitationResultRequest,
    ) -> Option<ElicitationAnswer> {
        self.engine().run_elicitation_result(request).await
    }

    /// None if unconfigured; Sync if any handler must finish before continuing.
    pub fn execution_mode_for_event(&self, event: HookEventName) -> Option<HookExecutionMode> {
        self.engine()
            .handlers
            .iter()
            .filter(|handler| handler.event_name == event)
            .map(ConfiguredHandler::execution_mode)
            .min_by_key(|mode| matches!(mode, HookExecutionMode::Async))
    }

    /// Includes queued hooks and hooks that have not yet published their results.
    pub fn has_pending_async_tasks(&self) -> bool {
        self.engine.command_runtime.has_pending_tasks()
    }

    /// Run a hook task independently of the turn, but abort and join it at session shutdown.
    pub fn schedule_async_task(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.engine.command_runtime.schedule_async_task(task);
    }

    pub fn preview_model_request(
        &self,
        request: &crate::ModelRequestHookInput,
    ) -> Vec<codex_protocol::protocol::HookRunSummary> {
        crate::events::model_request::preview(&self.engine().handlers, request)
    }

    pub async fn run_model_request(
        &self,
        request: crate::ModelRequestHookInput,
        on_completed: impl FnMut(&HookCompletedEvent) + Send,
    ) -> (
        Vec<codex_protocol::protocol::HookCompletedEvent>,
        crate::ModelRequestHookOutcome,
    ) {
        crate::events::model_request::run(&self.engine(), request, on_completed).await
    }
}

pub fn list_hooks(config: HooksConfig) -> HookListOutcome {
    if !config.feature_enabled {
        return HookListOutcome::default();
    }

    let discovered = crate::engine::discovery::discover_handlers_with_claude_settings(
        config.config_layer_stack.as_ref(),
        config.plugin_hook_sources,
        config.plugin_hook_load_warnings,
        config.bypass_hook_trust,
        if config.managed_only {
            DiscoveryMode::ManagedOnly
        } else {
            DiscoveryMode::Listing
        },
        // Claude Code's settings hooks are the user's or a project's, never managed ones.
        if config.managed_only {
            None
        } else {
            config.claude_settings.as_ref()
        },
    );
    HookListOutcome {
        hooks: discovered.hook_entries,
        warnings: discovered.warnings,
    }
}

// TODO: Remove this legacy-notify-only command builder when `notify` support is removed.
pub(crate) fn command_from_argv(
    argv: &[String],
    environment: impl IntoIterator<Item = (OsString, OsString)>,
) -> Option<Command> {
    let (program, args) = argv.split_first()?;
    if program.is_empty() {
        return None;
    }
    let mut command = Command::from(codex_utils_process::background_command(program));
    command.args(args);
    command.env_clear();
    command.envs(environment);
    scrub_non_inheritable_env_vars(command.as_std_mut());
    Some(command)
}
