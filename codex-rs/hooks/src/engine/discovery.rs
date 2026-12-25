// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code; read Claude Code's configuration in place; run more of Claude Code's hooks; load Claude Code plugins;
// follow more of Claude Code's behaviour

use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use codex_config::CONFIG_TOML_FILE;
use codex_config::ConfigLayerEntry;
use codex_config::ConfigLayerSource;
use codex_config::ConfigLayerStack;
use codex_config::HookEventsToml;
use codex_config::HookHandlerConfig;
use codex_config::HookStateToml;
use codex_config::HooksFile;
use codex_config::ManagedHooksRequirementsToml;
use codex_config::MatcherGroup;
use codex_config::RequirementSource;
use codex_config::TomlValue;
use codex_config::version_for_toml;
use codex_plugin::PluginHookSource;
use codex_plugin::bundled_hook_app_connector_id;
use codex_plugin::is_allowlisted_bundled_cleanup_hook;
use codex_protocol::hooks::MAX_MCP_HOOK_CONTEXT_TOKENS;
use codex_protocol::protocol::HookEventName;
use codex_protocol::protocol::HookHandlerType;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathConvention;
use codex_utils_path_uri::PathUri;
use serde::Deserialize;
use serde::Serialize;

use super::ConfiguredHandler;
use super::ConfiguredHandlerKind;
use super::HandlerOptions;
use super::HookListEntry;
use super::HookListEntryHandler;
use super::claude_settings::ClaudeHandlerKind;
use super::dispatcher::hook_event_name_label;
use super::plugin_trust::PluginHookTrust;
use crate::config_rules::hook_states_from_stack;
use crate::engine::HookMatcher;
use crate::events::claude_only::ClaudeOnlyEvent;
use crate::events::claude_only::ClaudeOnlyHandler;
use crate::events::common::matcher_pattern_for_event;
use crate::events::session_end::SESSION_END_DEFAULT_TIMEOUT_SEC;
use crate::events::session_end::SESSION_END_MAX_TIMEOUT_SEC;
use crate::output_spill::AdditionalContextLimit;
use crate::output_spill::DEFAULT_HOOK_OUTPUT_TOKEN_LIMIT;
use codex_protocol::protocol::HookSource;
use codex_protocol::protocol::HookTrustStatus;

#[derive(Default)]
pub(crate) struct DiscoveryResult {
    pub handlers: Vec<ConfiguredHandler>,
    /// Handlers of the Claude Code events Codex's own configuration does not have.
    pub claude_only_handlers: Vec<ClaudeOnlyHandler>,
    /// The Claude Code settings files whose hooks were loaded.
    pub claude_settings_paths: Vec<AbsolutePathBuf>,
    pub hook_entries: Vec<HookListEntry>,
    pub warnings: Vec<String>,
    pub required_load_errors: Vec<String>,
    pub managed_layer_errors: Vec<String>,
}

pub(crate) fn ensure_required_hooks_loaded(errors: &[String]) -> anyhow::Result<()> {
    anyhow::ensure!(
        errors.is_empty(),
        "failed to load required managed hooks: {}",
        errors.join("; ")
    );
    Ok(())
}

struct HookHandlerSource<'a> {
    path: &'a AbsolutePathBuf,
    key_source: String,
    source: HookSource,
    is_managed: bool,
    requirement: HookRequirement<'a>,
    bypass_hook_trust: bool,
    hook_states: &'a HashMap<String, HookStateToml>,
    env: HashMap<String, String>,
    plugin_id: Option<String>,
    plugin_content_hash: Option<&'a std::io::Result<String>>,
    config_layer_stack: Option<&'a ConfigLayerStack>,
    plugin_root: Option<&'a AbsolutePathBuf>,
    /// What a hooks file in Claude Code's format says beyond `HookEventsToml`: the handlers'
    /// `if` conditions, and its `prompt`, `agent` and `http` handlers.
    claude: Option<&'a super::claude_settings::ClaudeHandlerExtras>,
}

enum HookRequirement<'a> {
    Required(&'a mut Vec<String>),
    Optional,
}

impl HookHandlerSource<'_> {
    fn record_load_failure(&mut self, warning: String, warnings: &mut Vec<String>) {
        if let HookRequirement::Required(required_load_errors) = &mut self.requirement {
            required_load_errors.push(warning.clone());
        }
        warnings.push(warning);
    }
}

struct NormalizedHandler {
    config: HookHandlerConfig,
    kind: ConfiguredHandlerKind,
    timeout_sec: u64,
    status_message: Option<String>,
    additional_context_limit: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiscoveryMode {
    Runtime,
    ManagedOnly,
    Listing,
}

#[derive(Clone, Copy)]
struct HookDiscoveryPolicy<'a> {
    config_layer_stack: Option<&'a ConfigLayerStack>,
    allow_managed_hooks_only: bool,
    bypass_hook_trust: bool,
    mode: DiscoveryMode,
}

impl HookDiscoveryPolicy<'_> {
    fn allows(self, source: &HookHandlerSource<'_>) -> bool {
        !self.allow_managed_hooks_only || source.is_managed
    }
}

pub(crate) fn discover_handlers(
    config_layer_stack: Option<&ConfigLayerStack>,
    plugin_hook_sources: Vec<PluginHookSource>,
    plugin_hook_load_warnings: Vec<String>,
    bypass_hook_trust: bool,
    mode: DiscoveryMode,
) -> DiscoveryResult {
    discover_handlers_with_claude_settings(
        config_layer_stack,
        plugin_hook_sources,
        plugin_hook_load_warnings,
        bypass_hook_trust,
        mode,
        /*claude_settings*/ None,
    )
}

/// Like [`discover_handlers`], also loading the hooks of Claude Code's settings files
/// after the config layers' own.
pub(crate) fn discover_handlers_with_claude_settings(
    config_layer_stack: Option<&ConfigLayerStack>,
    plugin_hook_sources: Vec<PluginHookSource>,
    plugin_hook_load_warnings: Vec<String>,
    bypass_hook_trust: bool,
    mode: DiscoveryMode,
    claude_settings: Option<&super::claude_settings::ClaudeHookSettings>,
) -> DiscoveryResult {
    let mut handlers = Vec::new();
    let mut claude_only_handlers = Vec::new();
    let mut claude_settings_paths = Vec::new();
    let mut hook_entries = Vec::new();
    let mut warnings = if mode == DiscoveryMode::ManagedOnly {
        Vec::new()
    } else {
        plugin_hook_load_warnings
    };
    let mut required_load_errors = Vec::new();
    let mut managed_layer_errors = Vec::new();
    let mut display_order = 0_i64;
    let mut visited_json_hook_folders = HashSet::new();
    let hook_states = hook_states_from_stack(config_layer_stack);
    let policy = HookDiscoveryPolicy {
        config_layer_stack,
        allow_managed_hooks_only: mode == DiscoveryMode::ManagedOnly
            || config_layer_stack.is_some_and(|config_layer_stack| {
                config_layer_stack
                    .requirements()
                    .allow_managed_hooks_only
                    .as_ref()
                    .is_some_and(|requirement| requirement.value)
            }),
        bypass_hook_trust,
        mode,
    };

    if let Some(config_layer_stack) = config_layer_stack {
        required_load_errors = append_managed_requirement_handlers(
            &mut handlers,
            &mut hook_entries,
            &mut warnings,
            &mut display_order,
            config_layer_stack,
            &hook_states,
            policy,
        );

        for layer in config_layer_stack.layers_low_to_high() {
            let (hook_source, is_managed) = hook_metadata_for_config_layer_source(&layer.name);
            let policy_path = config_toml_source_path(layer);
            let policy_source = HookHandlerSource {
                path: &policy_path,
                key_source: policy_path.display().to_string(),
                source: hook_source,
                is_managed,
                requirement: HookRequirement::Optional,
                bypass_hook_trust: false,
                hook_states: &hook_states,
                env: HashMap::new(),
                plugin_id: None,
                plugin_content_hash: None,
                config_layer_stack: None,
                plugin_root: None,
                claude: None,
            };
            if !policy.allows(&policy_source) {
                continue;
            }
            let before_load = warnings.len();
            let json_hooks = match layer.hooks_config_folder() {
                Some(config_folder) if visited_json_hook_folders.insert(config_folder.clone()) => {
                    load_hooks_json(Some(config_folder.as_path()), &mut warnings)
                }
                _ => None,
            };
            let toml_hooks = load_toml_hooks_from_layer(layer, &mut warnings);
            if is_managed {
                managed_layer_errors.extend_from_slice(&warnings[before_load..]);
            }

            if let (Some((json_source_path, json_events)), Some((toml_source_path, toml_events))) =
                (&json_hooks, &toml_hooks)
                && !json_events.is_empty()
                && !toml_events.is_empty()
            {
                warnings.push(format!(
                    "loading hooks from both {} and {}; prefer a single representation for this layer",
                    json_source_path.display(),
                    toml_source_path.display()
                ));
            }

            for (source_path, hook_events) in [json_hooks, toml_hooks].into_iter().flatten() {
                append_hook_events(
                    &mut handlers,
                    &mut hook_entries,
                    &mut warnings,
                    &mut display_order,
                    HookHandlerSource {
                        path: &source_path,
                        key_source: source_path.display().to_string(),
                        source: hook_source,
                        is_managed,
                        requirement: if is_managed {
                            HookRequirement::Required(&mut managed_layer_errors)
                        } else {
                            HookRequirement::Optional
                        },
                        bypass_hook_trust: policy.bypass_hook_trust,
                        hook_states: &hook_states,
                        env: HashMap::new(),
                        plugin_id: None,
                        plugin_content_hash: None,
                        config_layer_stack: None,
                        plugin_root: None,
                        claude: None,
                    },
                    hook_events,
                    policy,
                );
            }
        }
    }

    if let Some(claude_settings) = claude_settings {
        let env = claude_hook_env(claude_settings);
        for claude_hooks in super::claude_settings::load(claude_settings, &mut warnings) {
            // Claude Code runs the user's own hooks without asking. A project's hooks of these
            // events have no place in Codex's trust prompt, so only the bypass admits them.
            let trusted = claude_hooks.is_user || policy.bypass_hook_trust;
            claude_settings_paths.push(claude_hooks.path.clone());
            if policy.allow_managed_hooks_only || claude_hooks.claude_only.is_empty() {
                // Nothing of these events to admit.
            } else if trusted {
                append_claude_only_handlers(
                    &mut claude_only_handlers,
                    &mut warnings,
                    &mut display_order,
                    ClaudeOnlyHooks {
                        path: &claude_hooks.path,
                        source: if claude_hooks.is_user {
                            HookSource::User
                        } else {
                            HookSource::Project
                        },
                        groups: &claude_hooks.claude_only,
                        extras: &claude_hooks.extras,
                    },
                    &env,
                );
            } else {
                warnings.push(format!(
                    "skipping Claude Code {} hooks in {}: Codex cannot ask to trust them; \
                     --dangerously-bypass-hook-trust runs them",
                    claude_hooks
                        .claude_only
                        .iter()
                        .map(|(event, _)| event.label())
                        .collect::<Vec<_>>()
                        .join(", "),
                    claude_hooks.path.display()
                ));
            }
            append_hook_events(
                &mut handlers,
                &mut hook_entries,
                &mut warnings,
                &mut display_order,
                HookHandlerSource {
                    path: &claude_hooks.path,
                    key_source: claude_hooks.path.display().to_string(),
                    source: if claude_hooks.is_user {
                        HookSource::User
                    } else {
                        HookSource::Project
                    },
                    is_managed: false,
                    requirement: HookRequirement::Optional,
                    // A project's hooks wait for Codex's trust like any other project hook.
                    bypass_hook_trust: trusted,
                    hook_states: &hook_states,
                    env: env.clone(),
                    plugin_id: None,
                    plugin_content_hash: None,
                    config_layer_stack: None,
                    plugin_root: None,
                    claude: Some(&claude_hooks.extras),
                },
                claude_hooks.events,
                policy,
            );
        }
    }

    // Claude Code's plugins, loaded by Codex's plugin loader, keep Claude Code's rules for
    // their hooks.
    let mut plugin_hook_sources = plugin_hook_sources;
    let mut claude_plugins = ClaudePluginHooks::default();
    if let Some(claude_settings) = claude_settings
        && !claude_settings.plugins.is_empty()
    {
        if super::claude_settings::disables_all_hooks(claude_settings) {
            plugin_hook_sources.retain(|source| {
                !claude_settings
                    .plugins
                    .iter()
                    .any(|plugin| plugin.root == source.plugin_root)
            });
        }
        claude_plugins = ClaudePluginHooks {
            plugins: &claude_settings.plugins,
            env: claude_hook_env(claude_settings),
            http_policy: super::claude_settings::settings_http_hook_policy(claude_settings),
        };
    }
    append_plugin_hook_sources(
        &mut handlers,
        &mut claude_only_handlers,
        &mut hook_entries,
        &mut warnings,
        &mut display_order,
        plugin_hook_sources,
        &hook_states,
        policy,
        &claude_plugins,
    );

    DiscoveryResult {
        handlers,
        claude_only_handlers,
        claude_settings_paths,
        hook_entries,
        warnings,
        required_load_errors,
        managed_layer_errors,
    }
}

/// The handlers of the hooks a skill's or a subagent's frontmatter declares, read as a
/// settings file's of `source` are. They are admitted without Codex's per-hook trust: the
/// caller registers them only where Claude Code would run them. Their display order counts
/// on from `display_order`.
pub(crate) fn discover_frontmatter_handlers(
    hooks: super::claude_settings::ClaudeSettingsHooks,
    source: HookSource,
    env: HashMap<String, String>,
    display_order: &mut i64,
    warnings: &mut Vec<String>,
) -> (Vec<ConfiguredHandler>, Vec<ClaudeOnlyHandler>) {
    let mut handlers = Vec::new();
    let mut claude_only_handlers = Vec::new();
    append_claude_only_handlers(
        &mut claude_only_handlers,
        warnings,
        display_order,
        ClaudeOnlyHooks {
            path: &hooks.path,
            source,
            groups: &hooks.claude_only,
            extras: &hooks.extras,
        },
        &env,
    );
    let hook_states = HashMap::new();
    append_hook_events(
        &mut handlers,
        &mut Vec::new(),
        warnings,
        display_order,
        HookHandlerSource {
            path: &hooks.path,
            key_source: hooks.path.display().to_string(),
            source,
            is_managed: false,
            requirement: HookRequirement::Optional,
            bypass_hook_trust: true,
            hook_states: &hook_states,
            env,
            plugin_id: None,
            plugin_content_hash: None,
            config_layer_stack: None,
            plugin_root: None,
            claude: Some(&hooks.extras),
        },
        hooks.events,
        HookDiscoveryPolicy {
            config_layer_stack: None,
            allow_managed_hooks_only: false,
            bypass_hook_trust: true,
            mode: DiscoveryMode::Runtime,
        },
    );
    (handlers, claude_only_handlers)
}

/// What hooks of Claude Code's settings and plugins see besides their own variables.
pub(crate) fn claude_hook_env(
    claude_settings: &super::claude_settings::ClaudeHookSettings,
) -> HashMap<String, String> {
    let mut env = HashMap::new();
    if let Some(project_dir) = &claude_settings.project_dir {
        env.insert(
            "CLAUDE_PROJECT_DIR".to_string(),
            project_dir.display().to_string(),
        );
    }
    if let Some(entrypoint) = &claude_settings.entrypoint {
        env.insert("CLAUDE_CODE_ENTRYPOINT".to_string(), entrypoint.clone());
    }
    env
}

/// The Claude Code plugins among the plugin hook sources, and what their hooks see.
#[derive(Default)]
struct ClaudePluginHooks<'a> {
    plugins: &'a [super::claude_settings::ClaudePluginRoot],
    env: HashMap<String, String>,
    /// What the settings files allow the plugins' `http` hooks to do.
    http_policy: super::http_runner::HttpHookPolicy,
}

/// The handlers of one file for the Claude Code events Codex's own configuration does not
/// have.
struct ClaudeOnlyHooks<'a> {
    path: &'a AbsolutePathBuf,
    source: HookSource,
    groups: &'a [(ClaudeOnlyEvent, Vec<MatcherGroup>)],
    extras: &'a super::claude_settings::ClaudeHandlerExtras,
}

/// Admits handlers of the Claude Code events Codex's own configuration does not
/// have. They are not listed among Codex's hooks.
fn append_claude_only_handlers(
    claude_only_handlers: &mut Vec<ClaudeOnlyHandler>,
    warnings: &mut Vec<String>,
    display_order: &mut i64,
    claude_hooks: ClaudeOnlyHooks<'_>,
    env: &HashMap<String, String>,
) {
    let source = claude_hooks.source;
    for (event, groups) in claude_hooks.groups {
        for (group_index, group) in groups.iter().enumerate() {
            let compile = if *event == ClaudeOnlyEvent::StopFailure {
                HookMatcher::new_narrow
            } else {
                HookMatcher::new
            };
            // A matcher on an event Claude Code does not match against is ignored there.
            let group_matcher = group.matcher.as_deref().filter(|_| event.has_matcher());
            let matcher = match group_matcher.map(compile).transpose() {
                Ok(matcher) => matcher,
                Err(err) => {
                    warnings.push(format!(
                        "invalid matcher {:?} in {}: {err}",
                        group.matcher.as_deref().unwrap_or_default(),
                        claude_hooks.path.display()
                    ));
                    continue;
                }
            };
            for (handler_index, handler) in group.hooks.iter().enumerate() {
                let position = (event.label().to_string(), group_index, handler_index);
                let (kind, timeout_sec, status_message, additional_context_limit) = match handler {
                    HookHandlerConfig::Command {
                        command,
                        timeout_sec,
                        r#async,
                        status_message,
                        additional_context_limit,
                        ..
                    } => {
                        if command.trim().is_empty() {
                            warnings.push(format!(
                                "skipping empty hook command in {}",
                                claude_hooks.path.display()
                            ));
                            continue;
                        }
                        let command = env.iter().fold(command.clone(), |command, (key, value)| {
                            command.replace(&format!("${{{key}}}"), value)
                        });
                        // `asyncRewake` runs the handler in the background, as `async` does.
                        let async_rewake = claude_hooks
                            .extras
                            .options
                            .get(&position)
                            .is_some_and(|options| options.async_rewake);
                        (
                            ConfiguredHandlerKind::Command {
                                command,
                                env: env.clone(),
                                r#async: *r#async || async_rewake,
                                posix_sh: true,
                            },
                            timeout_sec.unwrap_or(600).max(1),
                            status_message.clone(),
                            AdditionalContextLimit::from_config(*additional_context_limit),
                        )
                    }
                    HookHandlerConfig::McpTool {
                        server,
                        tool,
                        input,
                        timeout_sec,
                        status_message,
                        // Claude Code's `onFailure` is read into the handler's options.
                        on_failure: _,
                        additional_context_limit,
                        include_workspace_roots: _,
                    } => {
                        if server.trim().is_empty() || tool.trim().is_empty() {
                            warnings.push(format!(
                                "skipping MCP tool hook in {} because server and tool must be set",
                                claude_hooks.path.display()
                            ));
                            continue;
                        }
                        (
                            ConfiguredHandlerKind::McpTool {
                                server: server.clone(),
                                tool: tool.clone(),
                                input: input.clone(),
                                expected_app_connector_id: None,
                            },
                            timeout_sec.unwrap_or(600).max(1),
                            status_message.clone(),
                            AdditionalContextLimit::from_config(*additional_context_limit),
                        )
                    }
                    _ => {
                        let spec = claude_hooks.extras.handlers.get(&position).filter(|spec| {
                            matches!(spec.kind, ClaudeHandlerKind::Http(_))
                                || *event == ClaudeOnlyEvent::PostToolUseFailure
                        });
                        let Some(spec) = spec else {
                            warnings.push(format!(
                                "skipping unsupported {} hook handler in {}",
                                event.label(),
                                claude_hooks.path.display()
                            ));
                            continue;
                        };
                        let (kind, default_timeout_sec) = claude_handler_kind(&spec.kind);
                        (
                            kind,
                            spec.timeout_sec.unwrap_or(default_timeout_sec).max(1),
                            spec.status_message.clone(),
                            AdditionalContextLimit::from_config(None),
                        )
                    }
                };
                claude_only_handlers.push(ClaudeOnlyHandler {
                    event: *event,
                    handler: ConfiguredHandler {
                        builtin: false,
                        plugin_trust: None,
                        event_name: event.stand_in(),
                        matcher: match claude_hooks.extras.conditions.get(&position) {
                            Some(condition) => {
                                Some(HookMatcher::conditional(matcher.clone(), condition.clone()))
                            }
                            None => matcher.clone(),
                        },
                        timeout_sec,
                        status_message,
                        on_failure: Default::default(),
                        additional_context_limit,
                        include_workspace_roots: false,
                        source_path: claude_hooks.path.clone().into(),
                        source,
                        display_order: *display_order,
                        kind,
                        options: claude_hooks
                            .extras
                            .options
                            .get(&position)
                            .map(|options| {
                                claude_handler_options(options, env, Some(claude_hooks.extras))
                            })
                            .unwrap_or_default(),
                    },
                });
                *display_order += 1;
            }
        }
    }
}

fn append_managed_requirement_handlers(
    handlers: &mut Vec<ConfiguredHandler>,
    hook_entries: &mut Vec<HookListEntry>,
    warnings: &mut Vec<String>,
    display_order: &mut i64,
    config_layer_stack: &ConfigLayerStack,
    hook_states: &HashMap<String, HookStateToml>,
    policy: HookDiscoveryPolicy<'_>,
) -> Vec<String> {
    let Some(managed_hooks) = config_layer_stack.requirements().managed_hooks.as_ref() else {
        return Vec::new();
    };
    let mut required_load_errors = Vec::new();
    let source_path = managed_hooks_source_path(managed_hooks.get(), managed_hooks.source.as_ref());
    append_hook_events(
        handlers,
        hook_entries,
        warnings,
        display_order,
        HookHandlerSource {
            path: &source_path,
            key_source: source_path.display().to_string(),
            source: hook_source_for_requirement_source(managed_hooks.source.as_ref()),
            is_managed: true,
            requirement: HookRequirement::Required(&mut required_load_errors),
            bypass_hook_trust: false,
            hook_states,
            env: HashMap::new(),
            plugin_id: None,
            plugin_content_hash: None,
            config_layer_stack: None,
            plugin_root: None,
            claude: None,
        },
        managed_hooks.get().hooks.as_ref().clone(),
        policy,
    );
    required_load_errors
}

// The Claude Code plugins ride along with the shared discovery state.
#[allow(clippy::too_many_arguments)]
fn append_plugin_hook_sources(
    handlers: &mut Vec<ConfiguredHandler>,
    claude_only_handlers: &mut Vec<ClaudeOnlyHandler>,
    hook_entries: &mut Vec<HookListEntry>,
    warnings: &mut Vec<String>,
    display_order: &mut i64,
    plugin_hook_sources: Vec<PluginHookSource>,
    hook_states: &HashMap<String, HookStateToml>,
    policy: HookDiscoveryPolicy<'_>,
    claude_plugins: &ClaudePluginHooks<'_>,
) {
    if policy.allow_managed_hooks_only {
        return;
    }
    // Listing inspects current contents; runtime discovery defers hashing until execution.
    let mut content_hashes = HashMap::new();
    for source in plugin_hook_sources {
        let PluginHookSource {
            plugin_root,
            plugin_id,
            plugin_data_root,
            source_path,
            source_relative_path,
            hooks,
        } = source;
        let plugin_id = plugin_id.as_key();
        let content_hash = (policy.mode == DiscoveryMode::Listing).then(|| {
            content_hashes
                .entry(plugin_root.clone())
                .or_insert_with(|| {
                    super::plugin_fingerprint::plugin_content_hash(&plugin_root, &|| false)
                })
        });
        let claude_plugin = claude_plugins
            .plugins
            .iter()
            .find(|plugin| plugin.root == plugin_root);
        let mut env = if claude_plugin.is_some() {
            claude_plugins.env.clone()
        } else {
            HashMap::new()
        };
        let plugin_root_value = plugin_root.display().to_string();
        let plugin_data_root_value = plugin_data_root.display().to_string();
        env.insert("PLUGIN_ROOT".to_string(), plugin_root_value.clone());
        // For OOTB compat with existing plugins that use this env var.
        env.insert("CLAUDE_PLUGIN_ROOT".to_string(), plugin_root_value);
        env.insert("PLUGIN_DATA".to_string(), plugin_data_root_value.clone());
        // For OOTB compat with existing plugins that use this env var.
        env.insert("CLAUDE_PLUGIN_DATA".to_string(), plugin_data_root_value);
        // A Claude Code plugin's hooks may give handlers an `if`, and have `prompt`, `agent`
        // and `http` handlers, in a hooks file or inline in the manifest, whose entry the
        // loader names `plugin.json#hooks[N]`.
        let manifest_entry = source_relative_path
            .strip_prefix("plugin.json#hooks[")
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|index| index.parse::<usize>().ok());
        let plugin_extras = claude_plugin.map(|_| {
            let mut extras = super::claude_settings::plugin_handler_extras(
                &source_path,
                manifest_entry,
                &claude_plugins.http_policy,
            );
            // The options the user set for the plugin in Claude Code, for its hooks.
            extras.plugin = codex_claude_compat::PluginVariables::load(plugin_root.as_path());
            if let Some(plugin) = &extras.plugin {
                env.extend(plugin.option_env());
            }
            extras
        });
        // The events Codex's plugin loader has no place for (`Notification`, `StopFailure`
        // and the others), read from the hooks file itself, for a plugin the user enabled.
        if let (Some(plugin), Some(extras)) = (claude_plugin, plugin_extras.as_ref())
            && (plugin.trusted || policy.bypass_hook_trust)
            && (manifest_entry.is_some() || !source_relative_path.starts_with("plugin.json#"))
        {
            let groups = super::claude_settings::plugin_claude_only_groups(
                &source_path,
                manifest_entry,
                warnings,
            );
            append_claude_only_handlers(
                claude_only_handlers,
                warnings,
                display_order,
                ClaudeOnlyHooks {
                    path: &source_path,
                    source: HookSource::Plugin,
                    groups: &groups,
                    extras,
                },
                &env,
            );
        }
        append_hook_events(
            handlers,
            hook_entries,
            warnings,
            display_order,
            HookHandlerSource {
                path: &source_path,
                key_source: crate::declarations::plugin_hook_key_source(
                    plugin_id.as_str(),
                    source_relative_path.as_str(),
                ),
                source: HookSource::Plugin,
                is_managed: false,
                requirement: HookRequirement::Optional,
                // Claude Code runs the hooks of a plugin the user enabled without asking.
                bypass_hook_trust: policy.bypass_hook_trust
                    || claude_plugin.is_some_and(|plugin| plugin.trusted),
                hook_states,
                env,
                plugin_id: Some(plugin_id),
                plugin_content_hash: content_hash.as_deref(),
                config_layer_stack: policy.config_layer_stack,
                plugin_root: Some(&plugin_root),
                claude: plugin_extras.as_ref(),
            },
            hooks,
            policy,
        );
    }
}

fn managed_hooks_source_path(
    managed_hooks: &ManagedHooksRequirementsToml,
    requirement_source: Option<&RequirementSource>,
) -> AbsolutePathBuf {
    if let Some(source_path) = managed_hooks.managed_dir_for_current_platform()
        && source_path.is_absolute()
        && let Ok(source_path) = AbsolutePathBuf::from_absolute_path(source_path)
    {
        return source_path;
    }

    fallback_managed_hooks_source_path(requirement_source)
}

fn fallback_managed_hooks_source_path(
    requirement_source: Option<&RequirementSource>,
) -> AbsolutePathBuf {
    match requirement_source {
        Some(RequirementSource::SystemRequirementsToml { file })
        | Some(RequirementSource::LegacyManagedConfigTomlFromFile { file }) => file.clone(),
        Some(RequirementSource::MdmManagedPreferences { domain, key }) => {
            synthetic_layer_path(&format!("<mdm:{domain}:{key}>/requirements.toml"))
        }
        Some(RequirementSource::Composite { .. }) => {
            synthetic_layer_path("<requirements-composition>/requirements.toml")
        }
        Some(RequirementSource::EnterpriseManaged { id, name }) => {
            let name = escape_xml_text(name);
            let id = escape_xml_text(id);
            synthetic_layer_path(&format!(
                "<enterprise-managed:{name}:{id}>/requirements.toml"
            ))
        }
        Some(RequirementSource::LegacyManagedConfigTomlFromMdm) => {
            synthetic_layer_path("<legacy-managed-config.toml-mdm>/managed_config.toml")
        }
        Some(RequirementSource::Unknown) | None => {
            synthetic_layer_path("<managed-requirements>/requirements.toml")
        }
    }
}

fn load_hooks_json(
    config_folder: Option<&Path>,
    warnings: &mut Vec<String>,
) -> Option<(AbsolutePathBuf, HookEventsToml)> {
    let source_path = config_folder?.join("hooks.json");
    match fs::metadata(&source_path) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => {
            warnings.push(format!(
                "hooks config {} is not a file",
                source_path.display()
            ));
            return None;
        }
        Err(err)
            if err.kind() == std::io::ErrorKind::NotFound
                && fs::symlink_metadata(&source_path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            return None;
        }
        Err(err) => {
            warnings.push(format!(
                "failed to inspect hooks config {}: {err}",
                source_path.display()
            ));
            return None;
        }
    }

    let contents = match fs::read_to_string(source_path.as_path()) {
        Ok(contents) => contents,
        Err(err) => {
            warnings.push(format!(
                "failed to read hooks config {}: {err}",
                source_path.display()
            ));
            return None;
        }
    };

    let parsed: HooksFile = match serde_json::from_str(&contents) {
        Ok(parsed) => parsed,
        Err(err) => {
            warnings.push(format!(
                "failed to parse hooks config {}: {err}",
                source_path.display()
            ));
            return None;
        }
    };

    let source_path = AbsolutePathBuf::from_absolute_path(&source_path)
        .inspect_err(|err| {
            warnings.push(format!(
                "failed to normalize hooks config path {}: {err}",
                source_path.display()
            ));
        })
        .ok()?;

    (!parsed.hooks.is_empty()).then_some((source_path, parsed.hooks))
}

fn load_toml_hooks_from_layer(
    layer: &ConfigLayerEntry,
    warnings: &mut Vec<String>,
) -> Option<(AbsolutePathBuf, HookEventsToml)> {
    let source_path = config_toml_source_path(layer);
    let hook_value = layer.config.get("hooks")?.clone();
    let parsed = match HookEventsToml::deserialize(hook_value) {
        Ok(parsed) => parsed,
        Err(err) => {
            warnings.push(format!(
                "failed to parse TOML hooks in {}: {err}",
                source_path.display()
            ));
            return None;
        }
    };

    (!parsed.is_empty()).then_some((source_path, parsed))
}

fn config_toml_source_path(layer: &ConfigLayerEntry) -> AbsolutePathBuf {
    match &layer.name {
        ConfigLayerSource::PackagedDefaults { file }
        | ConfigLayerSource::System { file }
        | ConfigLayerSource::User { file, .. }
        | ConfigLayerSource::LegacyManagedConfigTomlFromFile { file } => file.clone(),
        ConfigLayerSource::Project { dot_codex_folder } => layer
            .hooks_config_folder()
            .unwrap_or_else(|| dot_codex_folder.clone())
            .join(CONFIG_TOML_FILE),
        ConfigLayerSource::Mdm { domain, key } => {
            synthetic_layer_path(&format!("<mdm:{domain}:{key}>/{CONFIG_TOML_FILE}"))
        }
        ConfigLayerSource::EnterpriseManaged { id, name } => synthetic_layer_path(&format!(
            "<enterprise-managed:{name}:{id}>/{CONFIG_TOML_FILE}"
        )),
        ConfigLayerSource::LegacyManagedConfigTomlFromMdm => {
            synthetic_layer_path("<legacy-managed-config.toml-mdm>/managed_config.toml")
        }
        ConfigLayerSource::SessionFlags => synthetic_layer_path("<session-flags>/config.toml"),
    }
}

fn synthetic_layer_path(path: &str) -> AbsolutePathBuf {
    AbsolutePathBuf::resolve_path_against_base(path, "/")
}

fn escape_xml_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

pub(crate) fn discover_environment_hooks(
    sources: Vec<crate::EnvironmentHookSource>,
    mut display_order: i64,
) -> DiscoveryResult {
    let mut discovered = DiscoveryResult::default();
    for source in sources {
        append_environment_hooks(&mut discovered, source, &mut display_order);
    }
    discovered
}

/// Reject unloadable requirements before accepting an environment's configuration.
pub fn validate_environment_hooks(
    environment_id: &str,
    cwd: &PathUri,
    hooks: &HookEventsToml,
) -> anyhow::Result<()> {
    if hooks.is_empty() {
        return Ok(());
    }
    let source = crate::EnvironmentHookSource {
        environment_id: environment_id.to_owned(),
        cwd: cwd.clone(),
        tool_cwd: None,
        hooks: hooks.clone(),
    };
    let discovered = discover_environment_hooks(vec![source], /*display_order*/ 0);
    ensure_required_hooks_loaded(&discovered.required_load_errors)
}

fn append_environment_hooks(
    discovered: &mut DiscoveryResult,
    mut source: crate::EnvironmentHookSource,
    display_order: &mut i64,
) {
    let path = synthetic_layer_path(&format!(
        "<environment:{}>/requirements.toml",
        source.environment_id
    ));
    // Resolve overrides against the executor platform before normal local discovery.
    for (_, groups) in source.hooks.matcher_groups_mut() {
        for handler in groups.iter_mut().flat_map(|group| &mut group.hooks) {
            if let HookHandlerConfig::Command {
                command,
                command_windows,
                ..
            } = handler
                && let Some(windows) = command_windows.take()
                && source.cwd.infer_path_convention() == Some(PathConvention::Windows)
            {
                *command = windows;
            }
        }
    }
    let handler_start = discovered.handlers.len();
    let entry_start = discovered.hook_entries.len();
    append_hook_events(
        &mut discovered.handlers,
        &mut discovered.hook_entries,
        &mut discovered.warnings,
        display_order,
        HookHandlerSource {
            path: &path,
            key_source: path.display().to_string(),
            source: HookSource::System,
            is_managed: true,
            requirement: HookRequirement::Required(&mut discovered.required_load_errors),
            bypass_hook_trust: false,
            hook_states: &HashMap::new(),
            env: HashMap::new(),
            plugin_id: None,
            plugin_content_hash: None,
            config_layer_stack: None,
            plugin_root: None,
            claude: None,
        },
        source.hooks,
        HookDiscoveryPolicy {
            config_layer_stack: None,
            mode: DiscoveryMode::Runtime,
            allow_managed_hooks_only: true,
            bypass_hook_trust: false,
        },
    );
    for entry in &mut discovered.hook_entries[entry_start..] {
        entry.environment_id = Some(source.environment_id.clone());
    }
    for handler in &mut discovered.handlers[handler_start..] {
        handler.source_path = super::HandlerSourcePath::Environment {
            environment_id: source.environment_id.clone(),
            cwd: source.cwd.clone(),
            tool_cwd: source.tool_cwd.clone(),
            source_path: path.clone().into(),
        };
    }
}

fn append_hook_events(
    handlers: &mut Vec<ConfiguredHandler>,
    hook_entries: &mut Vec<HookListEntry>,
    warnings: &mut Vec<String>,
    display_order: &mut i64,
    mut source: HookHandlerSource<'_>,
    hook_events: HookEventsToml,
    policy: HookDiscoveryPolicy<'_>,
) {
    if !policy.allows(&source) {
        return;
    }

    for (event_name, groups) in hook_events.into_matcher_groups() {
        append_matcher_groups(
            handlers,
            hook_entries,
            warnings,
            display_order,
            &mut source,
            event_name,
            groups,
        );
    }
}

/// The events a `prompt` or `agent` handler runs for: the ones that have a turn, and so a
/// model, to judge with.
fn runs_judge_hooks(event_name: HookEventName) -> bool {
    matches!(
        event_name,
        HookEventName::PreToolUse
            | HookEventName::PostToolUse
            | HookEventName::PermissionRequest
            | HookEventName::UserPromptSubmit
            | HookEventName::Stop
            | HookEventName::SubagentStop
    )
}

fn claude_handler_kind(kind: &ClaudeHandlerKind) -> (ConfiguredHandlerKind, u64) {
    match kind {
        ClaudeHandlerKind::Http(hook) => (ConfiguredHandlerKind::Http(hook.clone()), 600),
        ClaudeHandlerKind::Prompt { prompt, model } => (
            ConfiguredHandlerKind::Judge {
                prompt: prompt.clone(),
                agentic: false,
                model: model.clone(),
            },
            30,
        ),
        ClaudeHandlerKind::Agent { prompt, model } => (
            ConfiguredHandlerKind::Judge {
                prompt: prompt.clone(),
                agentic: true,
                model: model.clone(),
            },
            60,
        ),
    }
}

fn append_matcher_groups(
    handlers: &mut Vec<ConfiguredHandler>,
    hook_entries: &mut Vec<HookListEntry>,
    warnings: &mut Vec<String>,
    display_order: &mut i64,
    source: &mut HookHandlerSource<'_>,
    event_name: codex_protocol::protocol::HookEventName,
    groups: Vec<MatcherGroup>,
) {
    for (group_index, group) in groups.into_iter().enumerate() {
        let matcher = matcher_pattern_for_event(event_name, group.matcher.as_deref());
        let compiled_matcher = match matcher.map(HookMatcher::new).transpose() {
            Ok(matcher) => matcher,
            Err(err) => {
                let matcher = matcher.unwrap_or_default();
                let warning = format!(
                    "invalid matcher {matcher:?} in {}: {err}",
                    source.path.display()
                );
                if group.hooks.is_empty() {
                    warnings.push(warning);
                } else {
                    source.record_load_failure(warning, warnings);
                }
                continue;
            }
        };
        for (handler_index, mut handler) in group.hooks.iter().cloned().enumerate() {
            // A file in Claude Code's format has its `onFailure` read into the handler's
            // options by `claude_settings::handler_options`, with Claude Code's rules (ignored
            // on `Stop` and on a handler run in the background); Codex's own reading of the
            // same key would also apply, and drop a background handler that sets it.
            if source.claude.is_some()
                && let HookHandlerConfig::Command { on_failure, .. }
                | HookHandlerConfig::McpTool { on_failure, .. } = &mut handler
            {
                *on_failure = None;
            }
            let on_failure = match &handler {
                HookHandlerConfig::Command { on_failure, .. }
                | HookHandlerConfig::McpTool { on_failure, .. } => *on_failure,
                HookHandlerConfig::Prompt {} | HookHandlerConfig::Agent {} => None,
            };
            if on_failure == Some(codex_config::HookFailurePolicy::Block)
                && (matches!(
                    event_name,
                    HookEventName::SessionEnd
                        | HookEventName::PreModelRequest
                        | HookEventName::PostModelRequest
                ) || matches!(handler, HookHandlerConfig::Command { r#async: true, .. }))
            {
                source.record_load_failure(
                    format!(
                        "onFailure:block requires a synchronous hook that supports blocking in {}",
                        source.path.display()
                    ),
                    warnings,
                );
                continue;
            }
            let expected_app_connector_id = source.plugin_id.as_deref().and_then(|plugin_id| {
                bundled_hook_app_connector_id(
                    plugin_id,
                    event_name,
                    group.matcher.as_deref(),
                    &handler,
                )
            });
            let normalized = match handler {
                HookHandlerConfig::Command {
                    command,
                    command_windows: _,
                    timeout_sec,
                    r#async,
                    status_message,
                    on_failure,
                    include_workspace_roots,
                    additional_context_limit,
                } => {
                    if command.trim().is_empty() {
                        source.record_load_failure(
                            format!("skipping empty hook command in {}", source.path.display()),
                            warnings,
                        );
                        continue;
                    }
                    let timeout_sec = normalize_command_hook(
                        event_name,
                        timeout_sec,
                        source.path.as_path(),
                        warnings,
                    );
                    // `asyncRewake` runs the handler in the background, as `async` does,
                    // except on `Interrupt`, where Claude Code ignores it.
                    let async_rewake = event_name != HookEventName::Interrupt
                        && source
                            .claude
                            .and_then(|claude| {
                                claude.options.get(&(
                                    hook_event_name_label(event_name).to_string(),
                                    group_index,
                                    handler_index,
                                ))
                            })
                            .is_some_and(|options| options.async_rewake);
                    let in_background = r#async || async_rewake;
                    let runs_async = in_background && event_name != HookEventName::SessionEnd;
                    if in_background && !runs_async {
                        warnings.push(format!(
                            "running async {} hook synchronously in {}",
                            hook_event_name_label(event_name),
                            source.path.display()
                        ));
                    }
                    let additional_context_limit = normalize_additional_context_limit(
                        event_name,
                        HookHandlerType::Command,
                        additional_context_limit,
                        source.path.as_path(),
                        warnings,
                    );
                    let config = HookHandlerConfig::Command {
                        command: command.clone(),
                        command_windows: None,
                        timeout_sec: Some(timeout_sec),
                        r#async,
                        status_message: status_message.clone(),
                        on_failure,
                        include_workspace_roots,
                        additional_context_limit: additional_context_limit
                            .filter(|limit| *limit != DEFAULT_HOOK_OUTPUT_TOKEN_LIMIT),
                    };
                    let command = source.env.iter().fold(command, |command, (key, value)| {
                        command.replace(&format!("${{{key}}}"), value)
                    });
                    // A plugin's command written for a shell may not hold `${user_config.KEY}`:
                    // newer versions of Claude Code (2.1.207) refuse it as shell injection, the
                    // value going through `args` or `$CLAUDE_PLUGIN_OPTION_<KEY>` instead.
                    let has_args = source
                        .claude
                        .and_then(|claude| {
                            claude.options.get(&(
                                hook_event_name_label(event_name).to_string(),
                                group_index,
                                handler_index,
                            ))
                        })
                        .is_some_and(|options| options.args.is_some());
                    if !has_args
                        && source.claude.is_some_and(|claude| claude.plugin.is_some())
                        && command.contains("${user_config.")
                    {
                        source.record_load_failure(
                            format!(
                                "skipping a hook in {}: its shell command holds ${{user_config.…}}, which Claude Code refuses; pass the value through `args` or $CLAUDE_PLUGIN_OPTION_<KEY>",
                                source.path.display()
                            ),
                            warnings,
                        );
                        continue;
                    }
                    // `${user_config.KEY}` of a Claude Code plugin. A hook that names a
                    // required or undeclared option without a value cannot run, as in Claude
                    // Code.
                    let command = match source.claude.and_then(|claude| claude.plugin.as_ref()) {
                        Some(plugin) => match plugin.substitute(&command) {
                            Ok(command) => command,
                            Err(option) => {
                                source.record_load_failure(
                                    format!(
                                        "skipping a hook in {}: the plugin's option {option} has no value; set it in Claude Code",
                                        source.path.display()
                                    ),
                                    warnings,
                                );
                                continue;
                            }
                        },
                        None => command,
                    };
                    NormalizedHandler {
                        config,
                        kind: ConfiguredHandlerKind::Command {
                            command,
                            env: source.env.clone(),
                            r#async: runs_async,
                            posix_sh: source.claude.is_some(),
                        },
                        timeout_sec,
                        status_message,
                        additional_context_limit,
                    }
                }
                HookHandlerConfig::McpTool {
                    server,
                    tool,
                    input,
                    timeout_sec,
                    status_message,
                    on_failure,
                    include_workspace_roots,
                    additional_context_limit,
                } => {
                    if event_name == HookEventName::SessionEnd {
                        source.record_load_failure(
                            format!(
                                "skipping MCP tool hook in {}: {} MCP hooks are not supported",
                                source.path.display(),
                                hook_event_name_label(event_name),
                            ),
                            warnings,
                        );
                        continue;
                    }
                    if server.trim().is_empty() || tool.trim().is_empty() {
                        source.record_load_failure(
                            format!(
                                "skipping MCP tool hook in {}: server and tool must not be empty",
                                source.path.display()
                            ),
                            warnings,
                        );
                        continue;
                    }
                    let timeout_sec = normalize_command_hook(
                        event_name,
                        timeout_sec,
                        source.path.as_path(),
                        warnings,
                    );
                    let additional_context_limit = normalize_additional_context_limit(
                        event_name,
                        HookHandlerType::McpTool,
                        additional_context_limit,
                        source.path.as_path(),
                        warnings,
                    );
                    let config = HookHandlerConfig::McpTool {
                        server: server.clone(),
                        tool: tool.clone(),
                        input: input.clone(),
                        timeout_sec: Some(timeout_sec),
                        status_message: status_message.clone(),
                        on_failure,
                        include_workspace_roots,
                        additional_context_limit: additional_context_limit
                            .filter(|limit| *limit != DEFAULT_HOOK_OUTPUT_TOKEN_LIMIT),
                    };
                    NormalizedHandler {
                        config,
                        kind: ConfiguredHandlerKind::McpTool {
                            expected_app_connector_id,
                            server,
                            tool,
                            input,
                        },
                        timeout_sec,
                        status_message,
                        additional_context_limit,
                    }
                }
                HookHandlerConfig::Prompt {} | HookHandlerConfig::Agent {} => {
                    let position = (
                        hook_event_name_label(event_name).to_string(),
                        group_index,
                        handler_index,
                    );
                    let Some(spec) = source
                        .claude
                        .and_then(|claude| claude.handlers.get(&position))
                    else {
                        source.record_load_failure(
                            {
                                let kind = if matches!(handler, HookHandlerConfig::Prompt {}) {
                                    "prompt"
                                } else {
                                    "agent"
                                };
                                // Only a hooks file in Claude Code's format says what such a
                                // handler is to do.
                                format!(
                                    "skipping {kind} hook in {}: {kind} hooks are not supported yet",
                                    source.path.display()
                                )
                            },
                            warnings,
                        );
                        continue;
                    };
                    let allowed = match &spec.kind {
                        // Claude Code has no session to ask about a request this early.
                        ClaudeHandlerKind::Http(_) => event_name != HookEventName::SessionStart,
                        _ => runs_judge_hooks(event_name),
                    };
                    if !allowed {
                        source.record_load_failure(
                            format!(
                                "skipping a hook in {}: its type does not run for {}",
                                source.path.display(),
                                hook_event_name_label(event_name),
                            ),
                            warnings,
                        );
                        continue;
                    }
                    let (kind, default_timeout_sec) = claude_handler_kind(&spec.kind);
                    NormalizedHandler {
                        config: handler.clone(),
                        kind,
                        timeout_sec: spec.timeout_sec.unwrap_or(default_timeout_sec).max(1),
                        status_message: spec.status_message.clone(),
                        additional_context_limit: None,
                    }
                }
            };

            let NormalizedHandler {
                config,
                kind,
                timeout_sec,
                status_message,
                additional_context_limit,
            } = normalized;
            let key = crate::hook_key(&source.key_source, event_name, group_index, handler_index);
            let state = source.hook_states.get(&key);
            let builtin = source.plugin_id.as_deref().is_some_and(|plugin_id| {
                is_allowlisted_bundled_cleanup_hook(
                    plugin_id,
                    event_name,
                    group.matcher.as_deref(),
                    &config,
                    /*app_connector_id*/ None,
                )
            });
            let builtin = builtin || expected_app_connector_id.is_some();
            let plugin_content_hash = match source.plugin_content_hash {
                Some(Ok(hash)) => Some(hash.as_str()),
                Some(Err(err)) if !builtin && !source.bypass_hook_trust => {
                    source.record_load_failure(
                        format!(
                            "skipping plugin hook in {}: failed to fingerprint plugin contents: {err}",
                            source.path.display()
                        ),
                        warnings,
                    );
                    continue;
                }
                Some(Err(_)) | None => None,
            };
            let declaration_hash = hook_hash(event_name, matcher, &group, &config);
            // A `prompt`, `agent` or `http` handler parses to a bare type; what it does is in
            // its declaration, which has to be part of what trust was given to.
            let declaration_hash = match source.claude.and_then(|claude| {
                claude.handlers.get(&(
                    hook_event_name_label(event_name).to_string(),
                    group_index,
                    handler_index,
                ))
            }) {
                Some(spec) => version_for_toml(&TomlValue::String(format!(
                    "{declaration_hash}\n{}",
                    spec.declaration
                ))),
                None => declaration_hash,
            };
            // The config writer persists these two approval hashes separately.
            let current_hash = plugin_content_hash.map_or_else(
                || declaration_hash.clone(),
                |hash| format!("{declaration_hash}/{hash}"),
            );
            let enabled = hook_enabled(source.is_managed, builtin, state);
            let trusted_hash = hook_trusted_hash(source.is_managed, state);
            let plugin_trust = if !builtin
                && (!source.bypass_hook_trust || source.plugin_content_hash.is_some())
                && let Some(root) = source.plugin_root
                && let Some(plugin_id) = source.plugin_id.as_deref()
                && let Some(trusted_hash) = trusted_hash
            {
                Some(PluginHookTrust {
                    root: root.clone(),
                    legacy_path: source
                        .config_layer_stack
                        .and_then(|stack| super::plugin_trust::legacy_trust_path(stack, plugin_id)),
                    declaration_hash,
                    trusted_hash: trusted_hash.to_owned(),
                    trusted_content_hash: state
                        .and_then(|state| state.trusted_content_hash.clone()),
                })
            } else {
                None
            };
            let trust_status = if let Some(content_hash) = plugin_content_hash
                && let Some(trust) = plugin_trust.as_ref()
            {
                match trust.matches_hash(content_hash) {
                    Ok(true) => HookTrustStatus::Trusted,
                    Ok(false) => HookTrustStatus::Modified,
                    Err(err) => {
                        source.record_load_failure(
                            format!(
                                "skipping plugin hook in {}: failed to migrate hook trust: {err}",
                                source.path.display()
                            ),
                            warnings,
                        );
                        continue;
                    }
                }
            } else {
                hook_trust_status(source.is_managed, builtin, &current_hash, trusted_hash)
            };
            let handler = match &kind {
                ConfiguredHandlerKind::Command {
                    command, r#async, ..
                } => HookListEntryHandler::Command {
                    command: command.clone(),
                    r#async: *r#async,
                },
                ConfiguredHandlerKind::McpTool { server, tool, .. } => {
                    HookListEntryHandler::McpTool {
                        server: server.clone(),
                        tool: tool.clone(),
                    }
                }
                // Listed as what they do, in the one text field an entry has.
                ConfiguredHandlerKind::Http(hook) => HookListEntryHandler::Command {
                    command: format!("POST {}", hook.url),
                    r#async: false,
                },
                ConfiguredHandlerKind::Judge {
                    prompt, agentic, ..
                } => HookListEntryHandler::Command {
                    command: format!("{}: {prompt}", if *agentic { "agent" } else { "prompt" }),
                    r#async: false,
                },
            };

            hook_entries.push(HookListEntry {
                builtin,
                key,
                event_name,
                handler,
                matcher: matcher.map(ToOwned::to_owned),
                timeout_sec,
                status_message: status_message.clone(),
                additional_context_limit,
                source_path: source.path.clone(),
                source: source.source,
                plugin_id: source.plugin_id.clone(),
                environment_id: None,
                display_order: *display_order,
                enabled,
                is_managed: source.is_managed,
                current_hash,
                trust_status,
            });
            if enabled
                && (source.bypass_hook_trust
                    || (source.plugin_content_hash.is_none() && plugin_trust.is_some())
                    || matches!(
                        trust_status,
                        HookTrustStatus::Managed | HookTrustStatus::Trusted
                    ))
            {
                let position = (
                    hook_event_name_label(event_name).to_string(),
                    group_index,
                    handler_index,
                );
                let condition = source
                    .claude
                    .and_then(|claude| claude.conditions.get(&position));
                let mut options = source
                    .claude
                    .and_then(|claude| claude.options.get(&position))
                    .map(|options| claude_handler_options(options, &source.env, source.claude))
                    .unwrap_or_default();
                // Claude Code ignores `asyncRewake` on `Interrupt`, and a `SessionEnd`
                // handler runs to its end before the session does.
                options.async_rewake &= event_name != HookEventName::Interrupt
                    && matches!(kind, ConfiguredHandlerKind::Command { r#async: true, .. });
                handlers.push(ConfiguredHandler {
                    builtin,
                    plugin_trust,
                    event_name,
                    matcher: match condition {
                        Some(condition) => Some(HookMatcher::conditional(
                            compiled_matcher.clone(),
                            condition.clone(),
                        )),
                        None => compiled_matcher.clone(),
                    },
                    timeout_sec,
                    status_message,
                    on_failure: on_failure.unwrap_or_default(),
                    include_workspace_roots: match config {
                        HookHandlerConfig::Command {
                            include_workspace_roots,
                            ..
                        }
                        | HookHandlerConfig::McpTool {
                            include_workspace_roots,
                            ..
                        } => include_workspace_roots,
                        HookHandlerConfig::Prompt {} | HookHandlerConfig::Agent {} => false,
                    },
                    additional_context_limit: AdditionalContextLimit::from_config(
                        additional_context_limit,
                    ),
                    source_path: source.path.clone().into(),
                    source: source.source,
                    display_order: *display_order,
                    kind,
                    options,
                });
            }
            *display_order += 1;
        }
    }
}

/// A handler's options with the placeholders of its `args` filled in, as in its command:
/// `${NAME}` from the hooks' environment, then a plugin's `${user_config.KEY}` (an argument
/// naming an option without a value is left as written).
fn claude_handler_options(
    options: &HandlerOptions,
    env: &HashMap<String, String>,
    claude: Option<&super::claude_settings::ClaudeHandlerExtras>,
) -> HandlerOptions {
    let args = options.args.as_ref().map(|args| {
        args.iter()
            .map(|arg| {
                let arg = env.iter().fold(arg.clone(), |arg, (key, value)| {
                    arg.replace(&format!("${{{key}}}"), value)
                });
                match claude.and_then(|claude| claude.plugin.as_ref()) {
                    Some(plugin) => plugin.substitute(&arg).unwrap_or(arg),
                    None => arg,
                }
            })
            .collect()
    });
    HandlerOptions {
        on_failure: options.on_failure,
        args,
        async_rewake: options.async_rewake,
        continue_on_block: options.continue_on_block,
    }
}

fn normalize_additional_context_limit(
    event_name: HookEventName,
    handler_type: HookHandlerType,
    limit: Option<usize>,
    path: &Path,
    warnings: &mut Vec<String>,
) -> Option<usize> {
    let limit = limit?;
    if !matches!(
        event_name,
        HookEventName::PreToolUse
            | HookEventName::PostToolUse
            | HookEventName::SessionStart
            | HookEventName::UserPromptSubmit
            | HookEventName::SubagentStart
    ) {
        warnings.push(format!(
            "ignoring additionalContextLimit for {event_name:?} hook in {}: this event cannot emit additionalContext",
            path.display()
        ));
        return None;
    }
    if handler_type == HookHandlerType::McpTool
        && !(1..=MAX_MCP_HOOK_CONTEXT_TOKENS).contains(&limit)
    {
        warnings.push(format!(
            "clamping additionalContextLimit from {limit} to {MAX_MCP_HOOK_CONTEXT_TOKENS} for MCP hook in {}",
            path.display()
        ));
        return Some(MAX_MCP_HOOK_CONTEXT_TOKENS);
    }
    Some(limit)
}

/// Normalizes hook timeouts. SessionEnd and Interrupt default to one second and are capped at three
/// seconds; all other hooks keep the standard ten-minute default.
fn normalize_command_hook(
    event_name: HookEventName,
    timeout_sec: Option<u64>,
    source_path: &Path,
    warnings: &mut Vec<String>,
) -> u64 {
    match event_name {
        HookEventName::SessionEnd | HookEventName::Interrupt => {
            let max_timeout_sec = SESSION_END_MAX_TIMEOUT_SEC;
            if timeout_sec.is_some_and(|timeout_sec| timeout_sec > max_timeout_sec) {
                warnings.push(format!(
                    "clamping {} hook timeout to {max_timeout_sec}s in {}",
                    hook_event_name_label(event_name),
                    source_path.display()
                ));
            }
            timeout_sec
                .unwrap_or(SESSION_END_DEFAULT_TIMEOUT_SEC)
                .clamp(1, max_timeout_sec)
        }
        _ => timeout_sec.unwrap_or(600).max(1),
    }
}

/// Hash a normalized, config-derived identity instead of source text so equivalent
/// hooks from config TOML and hooks.json converge on the same trust identity.
#[derive(Serialize)]
struct NormalizedHookIdentity {
    event_name: &'static str,
    #[serde(flatten)]
    group: MatcherGroup,
}

fn hook_hash(
    event_name: codex_protocol::protocol::HookEventName,
    matcher: Option<&str>,
    group: &MatcherGroup,
    normalized_handler: &HookHandlerConfig,
) -> String {
    let mut group = group.clone();
    group.matcher = matcher.map(ToOwned::to_owned);
    group.hooks = vec![normalized_handler.clone()];
    let identity = NormalizedHookIdentity {
        event_name: crate::hook_event_key_label(event_name),
        group,
    };
    let Ok(value) = TomlValue::try_from(identity) else {
        unreachable!("normalized hook identity should serialize to TOML");
    };
    version_for_toml(&value)
}

fn hook_trust_status(
    is_managed: bool,
    is_builtin: bool,
    current_hash: &str,
    trusted_hash: Option<&str>,
) -> HookTrustStatus {
    if is_builtin {
        HookTrustStatus::Trusted
    } else if is_managed {
        HookTrustStatus::Managed
    } else {
        match trusted_hash {
            Some(trusted_hash) if trusted_hash == current_hash => HookTrustStatus::Trusted,
            Some(_) => HookTrustStatus::Modified,
            None => HookTrustStatus::Untrusted,
        }
    }
}

fn hook_enabled(is_managed: bool, is_builtin: bool, state: Option<&HookStateToml>) -> bool {
    is_builtin || is_managed || state.and_then(|state| state.enabled) != Some(false)
}

fn hook_trusted_hash(is_managed: bool, state: Option<&HookStateToml>) -> Option<&str> {
    (!is_managed)
        .then(|| state.and_then(|state| state.trusted_hash.as_deref()))
        .flatten()
}

fn hook_metadata_for_config_layer_source(source: &ConfigLayerSource) -> (HookSource, bool) {
    match source {
        ConfigLayerSource::PackagedDefaults { .. } => (HookSource::Unknown, false),
        ConfigLayerSource::System { .. } => (HookSource::System, true),
        ConfigLayerSource::User { .. } => (HookSource::User, false),
        ConfigLayerSource::Project { .. } => (HookSource::Project, false),
        ConfigLayerSource::Mdm { .. } => (HookSource::Mdm, true),
        ConfigLayerSource::EnterpriseManaged { .. } => (HookSource::CloudManagedConfig, true),
        ConfigLayerSource::SessionFlags => (HookSource::SessionFlags, false),
        ConfigLayerSource::LegacyManagedConfigTomlFromFile { .. } => {
            (HookSource::LegacyManagedConfigFile, true)
        }
        ConfigLayerSource::LegacyManagedConfigTomlFromMdm => {
            (HookSource::LegacyManagedConfigMdm, true)
        }
    }
}

fn hook_source_for_requirement_source(source: Option<&RequirementSource>) -> HookSource {
    match source {
        Some(RequirementSource::MdmManagedPreferences { .. }) => HookSource::Mdm,
        Some(RequirementSource::SystemRequirementsToml { .. }) => HookSource::System,
        Some(RequirementSource::LegacyManagedConfigTomlFromFile { .. }) => {
            HookSource::LegacyManagedConfigFile
        }
        Some(RequirementSource::LegacyManagedConfigTomlFromMdm) => {
            HookSource::LegacyManagedConfigMdm
        }
        Some(RequirementSource::Composite { sources }) => {
            // Requirements hook composition preserves contributing sources in
            // priority order, but discovery only carries one source for the
            // whole merged hooks field. Use the primary contributor as the best
            // available coarse attribution.
            hook_source_for_requirement_source(sources.first())
        }
        Some(RequirementSource::EnterpriseManaged { .. }) => HookSource::CloudRequirements,
        Some(RequirementSource::Unknown) | None => HookSource::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::HookMatcher;
    use codex_config::ConfigLayerEntry;
    use codex_config::ConfigLayerSource;
    use codex_config::HookEventsToml;
    use codex_config::RequirementSource;
    use codex_protocol::protocol::HookEventName;
    use codex_protocol::protocol::HookExecutionMode;
    use codex_protocol::protocol::HookSource;
    use codex_utils_absolute_path::AbsolutePathBuf;
    use codex_utils_absolute_path::test_support::PathBufExt;
    use codex_utils_absolute_path::test_support::test_path_buf;
    use pretty_assertions::assert_eq;

    use super::ConfiguredHandler;
    use super::ConfiguredHandlerKind;
    use super::HookListEntry;
    use super::HookListEntryHandler;
    use super::append_matcher_groups;
    use super::normalize_command_hook;
    use crate::output_spill::AdditionalContextLimit;
    use crate::output_spill::DEFAULT_HOOK_OUTPUT_TOKEN_LIMIT;
    use codex_config::HookHandlerConfig;
    use codex_config::HookStateToml;
    use codex_config::MatcherGroup;
    use codex_config::TomlValue;
    use codex_protocol::protocol::HookTrustStatus;

    fn source_path() -> AbsolutePathBuf {
        test_path_buf("/tmp/hooks.json").abs()
    }

    fn hook_source() -> HookSource {
        HookSource::System
    }

    fn hook_handler_source<'a>(
        path: &'a AbsolutePathBuf,
        hook_states: &'a std::collections::HashMap<String, HookStateToml>,
    ) -> super::HookHandlerSource<'a> {
        super::HookHandlerSource {
            path,
            key_source: path.display().to_string(),
            source: hook_source(),
            is_managed: true,
            requirement: super::HookRequirement::Optional,
            bypass_hook_trust: false,
            hook_states,
            env: std::collections::HashMap::new(),
            plugin_id: None,
            plugin_content_hash: None,
            config_layer_stack: None,
            plugin_root: None,
            claude: None,
        }
    }

    fn unmanaged_hook_handler_source<'a>(
        path: &'a AbsolutePathBuf,
        hook_states: &'a std::collections::HashMap<String, HookStateToml>,
        bypass_hook_trust: bool,
    ) -> super::HookHandlerSource<'a> {
        super::HookHandlerSource {
            path,
            key_source: path.display().to_string(),
            source: HookSource::User,
            is_managed: false,
            requirement: super::HookRequirement::Optional,
            bypass_hook_trust,
            hook_states,
            env: std::collections::HashMap::new(),
            plugin_id: None,
            plugin_content_hash: None,
            config_layer_stack: None,
            plugin_root: None,
            claude: None,
        }
    }

    #[test]
    fn composite_requirement_hook_source_uses_primary_source() {
        let source = RequirementSource::Composite {
            sources: vec![
                RequirementSource::SystemRequirementsToml {
                    file: test_path_buf("/etc/codex/requirements.toml").abs(),
                },
                RequirementSource::EnterpriseManaged {
                    id: "layer-1".to_string(),
                    name: "Engineering".to_string(),
                },
            ],
        };

        assert_eq!(
            super::hook_source_for_requirement_source(Some(&source)),
            HookSource::System
        );
    }

    #[test]
    fn enterprise_managed_synthetic_path_escapes_display_fields() {
        let source = RequirementSource::EnterpriseManaged {
            id: "id<&>".to_string(),
            name: "Name <Admin> & \"Ops\"".to_string(),
        };

        let source_path = super::fallback_managed_hooks_source_path(Some(&source));
        let source_path = source_path.display().to_string();

        assert!(source_path.contains("Name &lt;Admin&gt; &amp; &quot;Ops&quot;"));
        assert!(source_path.contains("id&lt;&amp;&gt;"));
        assert!(!source_path.contains("Name <Admin>"));
    }

    fn command_group(matcher: Option<&str>) -> MatcherGroup {
        MatcherGroup {
            matcher: matcher.map(str::to_string),
            hooks: vec![HookHandlerConfig::Command {
                command: "echo hello".to_string(),
                command_windows: None,
                timeout_sec: None,
                r#async: false,
                status_message: None,
                on_failure: None,
                include_workspace_roots: false,
                additional_context_limit: None,
            }],
        }
    }

    fn command_group_with_additional_context_limit(
        additional_context_limit: usize,
    ) -> MatcherGroup {
        MatcherGroup {
            matcher: None,
            hooks: vec![HookHandlerConfig::Command {
                command: "echo hello".to_string(),
                command_windows: None,
                timeout_sec: None,
                r#async: false,
                status_message: None,
                on_failure: None,
                include_workspace_roots: false,
                additional_context_limit: Some(additional_context_limit),
            }],
        }
    }

    #[test]
    fn mcp_tool_hooks_preserve_argument_templates_and_list_their_target() {
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();
        let input = serde_json::from_value(serde_json::json!({
            "file_path": "${tool_input.file_path}",
            "optional": "${tool_input.optional}",
        }))
        .expect("MCP hook input should be an object");
        let mut handlers = Vec::new();
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;

        append_matcher_groups(
            &mut handlers,
            &mut entries,
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::PostToolUse,
            vec![MatcherGroup {
                matcher: Some("Write|Edit".to_string()),
                hooks: vec![HookHandlerConfig::McpTool {
                    server: "security".to_string(),
                    tool: "scan".to_string(),
                    input,
                    timeout_sec: Some(30),
                    status_message: Some("Scanning file".to_string()),
                    on_failure: None,
                    include_workspace_roots: false,
                    additional_context_limit: None,
                }],
            }],
        );

        assert!(warnings.is_empty());
        assert_eq!(handlers.len(), 1);
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].handler,
            HookListEntryHandler::McpTool {
                server: "security".to_string(),
                tool: "scan".to_string(),
            }
        );
        assert!(entries[0].current_hash.starts_with("sha256:"));
    }

    #[test]
    fn session_end_mcp_tool_hooks_are_warned_and_skipped() {
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();
        let mut handlers = Vec::new();
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;

        append_matcher_groups(
            &mut handlers,
            &mut entries,
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::SessionEnd,
            vec![MatcherGroup {
                matcher: None,
                hooks: vec![HookHandlerConfig::McpTool {
                    server: "security".to_string(),
                    tool: "scan".to_string(),
                    input: serde_json::Map::new(),
                    timeout_sec: None,
                    status_message: None,
                    on_failure: None,
                    include_workspace_roots: false,
                    additional_context_limit: None,
                }],
            }],
        );

        assert!(handlers.is_empty());
        assert!(entries.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "skipping MCP tool hook in {}: SessionEnd MCP hooks are not supported",
                source_path.display()
            )]
        );
    }

    #[test]
    fn interrupt_mcp_tool_hooks_are_supported_and_timeout_is_clamped() {
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();
        let mut handlers = Vec::new();
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;

        append_matcher_groups(
            &mut handlers,
            &mut entries,
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::Interrupt,
            vec![MatcherGroup {
                matcher: None,
                hooks: vec![
                    HookHandlerConfig::McpTool {
                        server: "security".to_string(),
                        tool: "scan".to_string(),
                        input: serde_json::Map::new(),
                        timeout_sec: None,
                        status_message: None,
                        on_failure: None,
                        include_workspace_roots: false,
                        additional_context_limit: None,
                    },
                    HookHandlerConfig::McpTool {
                        server: "security".to_string(),
                        tool: "report".to_string(),
                        input: serde_json::Map::new(),
                        timeout_sec: Some(600),
                        status_message: None,
                        on_failure: None,
                        include_workspace_roots: false,
                        additional_context_limit: None,
                    },
                ],
            }],
        );

        assert_eq!(
            handlers
                .iter()
                .map(|handler| handler.timeout_sec)
                .collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.timeout_sec)
                .collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert!(
            entries
                .iter()
                .all(|entry| matches!(entry.handler, HookListEntryHandler::McpTool { .. }))
        );
        assert_eq!(
            warnings,
            vec![format!(
                "clamping Interrupt hook timeout to 3s in {}",
                source_path.display()
            )]
        );
    }

    fn discover_command(
        event_name: HookEventName,
        additional_context_limit: Option<usize>,
    ) -> (ConfiguredHandler, HookListEntry, Vec<String>) {
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();
        let mut handlers = Vec::new();
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        append_matcher_groups(
            &mut handlers,
            &mut entries,
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            event_name,
            vec![match additional_context_limit {
                Some(limit) => command_group_with_additional_context_limit(limit),
                None => command_group(/*matcher*/ None),
            }],
        );
        (handlers.remove(0), entries.remove(0), warnings)
    }

    #[test]
    fn failure_policy_is_preserved_in_discovery_and_trust_hashes() {
        for mut hook in [
            serde_json::json!({"type": "command", "command": "echo hello"}),
            serde_json::json!({"type": "mcp_tool", "server": "scanner", "tool": "check"}),
        ] {
            let source_path = source_path();
            let hook_states = std::collections::HashMap::new();
            let mut handlers = Vec::new();
            let mut entries = Vec::new();
            let mut warnings = Vec::new();
            let mut display_order = 0;
            for policy in [None, Some("continue"), Some("block")] {
                if let Some(policy) = policy {
                    hook["onFailure"] = serde_json::json!(policy);
                }
                append_matcher_groups(
                    &mut handlers,
                    &mut entries,
                    &mut warnings,
                    &mut display_order,
                    &mut hook_handler_source(&source_path, &hook_states),
                    HookEventName::PreToolUse,
                    vec![MatcherGroup {
                        matcher: None,
                        hooks: vec![serde_json::from_value(hook.clone()).expect("hook")],
                    }],
                );
            }
            assert!(warnings.is_empty());
            assert_eq!(
                handlers
                    .iter()
                    .map(|handler| handler.on_failure)
                    .collect::<Vec<_>>(),
                vec![
                    codex_config::HookFailurePolicy::Continue,
                    codex_config::HookFailurePolicy::Continue,
                    codex_config::HookFailurePolicy::Block,
                ]
            );
            assert_ne!(entries[0].current_hash, entries[2].current_hash);
            assert_ne!(entries[1].current_hash, entries[2].current_hash);
        }
    }

    #[test]
    fn workspace_roots_opt_in_is_normalized_and_hashed() {
        for mut hook in [
            serde_json::json!({"type": "command", "command": "echo hello"}),
            serde_json::json!({"type": "mcp_tool", "server": "scanner", "tool": "check"}),
        ] {
            let source_path = source_path();
            let hook_states = std::collections::HashMap::new();
            let mut handlers = Vec::new();
            let mut entries = Vec::new();
            let mut warnings = Vec::new();
            let mut display_order = 0;
            for include in [None, Some(false), Some(true)] {
                if let Some(include) = include {
                    hook["includeWorkspaceRoots"] = serde_json::json!(include);
                }
                let config: HookHandlerConfig = serde_json::from_value(hook.clone()).expect("hook");
                let serialized = serde_json::to_value(&config).expect("serialize hook");
                assert_eq!(
                    serialized.get("includeWorkspaceRoots"),
                    (include == Some(true)).then_some(&serde_json::Value::Bool(true))
                );
                append_matcher_groups(
                    &mut handlers,
                    &mut entries,
                    &mut warnings,
                    &mut display_order,
                    &mut hook_handler_source(&source_path, &hook_states),
                    HookEventName::PreToolUse,
                    vec![MatcherGroup {
                        matcher: None,
                        hooks: vec![config],
                    }],
                );
            }
            assert!(warnings.is_empty());
            assert_eq!(
                handlers
                    .iter()
                    .map(|handler| handler.include_workspace_roots)
                    .collect::<Vec<_>>(),
                vec![false, false, true]
            );
            assert_eq!(entries[0].current_hash, entries[1].current_hash);
            assert_ne!(entries[0].current_hash, entries[2].current_hash);
        }
    }

    #[test]
    fn supported_events_retain_per_handler_additional_context_limit_and_hash_it() {
        for event_name in [
            HookEventName::PreToolUse,
            HookEventName::PostToolUse,
            HookEventName::SessionStart,
            HookEventName::UserPromptSubmit,
            HookEventName::SubagentStart,
        ] {
            let (_, default_entry, _) =
                discover_command(event_name, /*additional_context_limit*/ None);
            let (explicit_default_handler, explicit_default_entry, _) = discover_command(
                event_name,
                /*additional_context_limit*/ Some(DEFAULT_HOOK_OUTPUT_TOKEN_LIMIT),
            );
            let (custom_handler, custom_entry, _) =
                discover_command(event_name, /*additional_context_limit*/ Some(20_000));
            let (unlimited_handler, unlimited_entry, _) =
                discover_command(event_name, /*additional_context_limit*/ Some(0));

            assert_eq!(
                custom_handler.additional_context_limit,
                AdditionalContextLimit::from_config(Some(20_000))
            );
            assert_eq!(custom_entry.additional_context_limit, Some(20_000));
            assert_ne!(default_entry.current_hash, custom_entry.current_hash);
            assert_eq!(
                explicit_default_handler.additional_context_limit,
                AdditionalContextLimit::from_config(Some(DEFAULT_HOOK_OUTPUT_TOKEN_LIMIT))
            );
            assert_eq!(
                explicit_default_entry.additional_context_limit,
                Some(DEFAULT_HOOK_OUTPUT_TOKEN_LIMIT)
            );
            assert_eq!(
                default_entry.current_hash,
                explicit_default_entry.current_hash
            );
            assert_eq!(
                unlimited_handler.additional_context_limit,
                AdditionalContextLimit::from_config(Some(0))
            );
            assert_eq!(unlimited_entry.additional_context_limit, Some(0));
            assert_ne!(default_entry.current_hash, unlimited_entry.current_hash);
        }
    }

    #[test]
    fn mcp_context_limits_are_bounded_and_hashed_by_effective_value() {
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();
        let mut handlers = Vec::new();
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        for limit in [None, Some(2_500), Some(0), Some(10_000), Some(10_001)] {
            let hook = serde_json::from_value(serde_json::json!({
                "type": "mcp_tool", "server": "scanner", "tool": "check",
                "additionalContextLimit": limit,
            }))
            .expect("MCP hook");
            append_matcher_groups(
                &mut handlers,
                &mut entries,
                &mut warnings,
                &mut display_order,
                &mut hook_handler_source(&source_path, &hook_states),
                HookEventName::SessionStart,
                vec![MatcherGroup {
                    matcher: None,
                    hooks: vec![hook],
                }],
            );
        }
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.additional_context_limit)
                .collect::<Vec<_>>(),
            [None, Some(2_500), Some(10_000), Some(10_000), Some(10_000)]
        );
        assert_eq!(
            handlers[2].additional_context_limit,
            AdditionalContextLimit::from_config(Some(10_000))
        );
        assert_eq!(entries[0].current_hash, entries[1].current_hash);
        assert_ne!(entries[0].current_hash, entries[2].current_hash);
        assert_eq!(entries[2].current_hash, entries[3].current_hash);
        assert_eq!(entries[3].current_hash, entries[4].current_hash);
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("clamping additionalContextLimit from 0 to 10000"));
        assert!(warnings[1].contains("clamping additionalContextLimit from 10001 to 10000"));
    }

    #[test]
    fn unsupported_event_warns_and_ignores_additional_context_limit() {
        let source_path = source_path();
        let (handler, _, warnings) = discover_command(
            HookEventName::Stop,
            /*additional_context_limit*/ Some(4_096),
        );

        assert_eq!(handler.additional_context_limit, Default::default());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("ignoring additionalContextLimit for Stop hook"));
        assert!(warnings[0].contains(&source_path.display().to_string()));
    }

    #[test]
    fn user_prompt_submit_ignores_invalid_matcher_during_discovery() {
        let mut handlers = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut Vec::new(),
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::UserPromptSubmit,
            vec![command_group(Some("["))],
        );

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            handlers,
            vec![ConfiguredHandler {
                builtin: false,
                plugin_trust: None,
                event_name: HookEventName::UserPromptSubmit,
                matcher: None,
                timeout_sec: 600,
                status_message: None,
                on_failure: Default::default(),
                include_workspace_roots: false,
                additional_context_limit: Default::default(),
                source_path: source_path.clone().into(),
                source: hook_source(),
                display_order: 0,
                kind: ConfiguredHandlerKind::Command {
                    command: "echo hello".to_string(),
                    r#async: false,
                    posix_sh: false,
                    env: std::collections::HashMap::new(),
                },
                options: Default::default(),
            }]
        );
    }

    #[test]
    fn pre_tool_use_keeps_valid_matcher_during_discovery() {
        let mut handlers = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut Vec::new(),
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::PreToolUse,
            vec![command_group(Some("^Bash$"))],
        );

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            handlers,
            vec![ConfiguredHandler {
                builtin: false,
                plugin_trust: None,
                event_name: HookEventName::PreToolUse,
                matcher: Some(HookMatcher::new("^Bash$").expect("valid matcher")),
                timeout_sec: 600,
                status_message: None,
                on_failure: Default::default(),
                include_workspace_roots: false,
                additional_context_limit: Default::default(),
                source_path: source_path.clone().into(),
                source: hook_source(),
                display_order: 0,
                kind: ConfiguredHandlerKind::Command {
                    command: "echo hello".to_string(),
                    r#async: false,
                    posix_sh: false,
                    env: std::collections::HashMap::new(),
                },
                options: Default::default(),
            }]
        );
    }

    #[test]
    fn session_end_normalizes_timeout() {
        let mut handlers = Vec::new();
        let mut hook_entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut hook_entries,
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::SessionEnd,
            vec![MatcherGroup {
                matcher: Some("other".to_string()),
                hooks: vec![
                    HookHandlerConfig::Command {
                        command: "echo default".to_string(),
                        command_windows: None,
                        timeout_sec: None,
                        r#async: false,
                        status_message: None,
                        on_failure: None,
                        include_workspace_roots: false,
                        additional_context_limit: None,
                    },
                    HookHandlerConfig::Command {
                        command: "echo clamped".to_string(),
                        command_windows: None,
                        timeout_sec: Some(600),
                        r#async: true,
                        status_message: None,
                        on_failure: None,
                        include_workspace_roots: false,
                        additional_context_limit: None,
                    },
                ],
            }],
        );

        assert_eq!(
            handlers
                .iter()
                .map(|handler| handler.timeout_sec)
                .collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert!(
            handlers
                .iter()
                .all(ConfiguredHandler::can_apply_control_effects)
        );
        assert_eq!(
            handlers
                .iter()
                .map(|handler| handler.matcher.as_ref().map(HookMatcher::as_str))
                .collect::<Vec<_>>(),
            vec![Some("other"), Some("other")]
        );
        assert_eq!(
            hook_entries
                .iter()
                .map(|entry| entry.timeout_sec)
                .collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert!(hook_entries.iter().all(|entry| matches!(
            entry.handler,
            HookListEntryHandler::Command { r#async: false, .. }
        )));
        assert_eq!(
            hook_entries
                .iter()
                .map(|entry| entry.matcher.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("other"), Some("other")]
        );
        assert_eq!(
            warnings,
            vec![
                format!(
                    "clamping SessionEnd hook timeout to 3s in {}",
                    source_path.display()
                ),
                format!(
                    "running async SessionEnd hook synchronously in {}",
                    source_path.display()
                ),
            ]
        );
    }

    #[test]
    fn interrupt_normalizes_timeout_and_supports_async_execution() {
        let mut handlers = Vec::new();
        let mut hook_entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut hook_entries,
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::Interrupt,
            vec![MatcherGroup {
                matcher: Some("ignored".to_string()),
                hooks: vec![HookHandlerConfig::Command {
                    command: "echo interrupt".to_string(),
                    command_windows: None,
                    timeout_sec: Some(600),
                    r#async: true,
                    status_message: None,
                    on_failure: None,
                    include_workspace_roots: false,
                    additional_context_limit: None,
                }],
            }],
        );

        assert_eq!(
            normalize_command_hook(
                HookEventName::Interrupt,
                /*timeout_sec*/ None,
                source_path.as_path(),
                &mut Vec::new(),
            ),
            1
        );
        assert_eq!(
            handlers
                .iter()
                .map(|handler| (
                    handler.timeout_sec,
                    handler.matcher.as_ref().map(HookMatcher::as_str),
                    handler.execution_mode()
                ))
                .collect::<Vec<_>>(),
            vec![(3, None, HookExecutionMode::Async)]
        );
        assert_eq!(
            hook_entries
                .iter()
                .map(|entry| (entry.timeout_sec, entry.matcher.as_deref()))
                .collect::<Vec<_>>(),
            vec![(3, None)]
        );
        assert!(hook_entries.iter().all(|entry| matches!(
            entry.handler,
            HookListEntryHandler::Command { r#async: true, .. }
        )));
        assert_eq!(
            warnings,
            vec![format!(
                "clamping Interrupt hook timeout to 3s in {}",
                source_path.display()
            )]
        );
    }

    #[test]
    fn bypass_hook_trust_allows_enabled_untrusted_handlers() {
        let mut handlers = Vec::new();
        let mut hook_entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut hook_entries,
            &mut warnings,
            &mut display_order,
            &mut unmanaged_hook_handler_source(
                &source_path,
                &hook_states,
                /*bypass_hook_trust*/ true,
            ),
            HookEventName::PreToolUse,
            vec![command_group(Some("Bash"))],
        );

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(handlers.len(), 1);
        assert_eq!(hook_entries.len(), 1);
        assert_eq!(hook_entries[0].trust_status, HookTrustStatus::Untrusted);
        assert_eq!(hook_entries[0].enabled, true);
    }

    #[test]
    fn bypass_hook_trust_respects_disabled_handlers() {
        let mut handlers = Vec::new();
        let mut hook_entries = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::from([(
            format!("{}:pre_tool_use:0:0", source_path.display()),
            HookStateToml {
                enabled: Some(false),
                trusted_hash: None,
                trusted_content_hash: None,
            },
        )]);

        append_matcher_groups(
            &mut handlers,
            &mut hook_entries,
            &mut warnings,
            &mut display_order,
            &mut unmanaged_hook_handler_source(
                &source_path,
                &hook_states,
                /*bypass_hook_trust*/ true,
            ),
            HookEventName::PreToolUse,
            vec![command_group(Some("Bash"))],
        );

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(handlers, Vec::<ConfiguredHandler>::new());
        assert_eq!(hook_entries.len(), 1);
        assert_eq!(hook_entries[0].trust_status, HookTrustStatus::Untrusted);
        assert_eq!(hook_entries[0].enabled, false);
    }

    #[test]
    fn pre_tool_use_treats_star_matcher_as_match_all() {
        let mut handlers = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut Vec::new(),
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::PreToolUse,
            vec![command_group(Some("*"))],
        );

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(handlers.len(), 1);
        assert_eq!(
            handlers[0].matcher.as_ref().map(HookMatcher::as_str),
            Some("*")
        );
    }

    #[test]
    fn post_tool_use_keeps_valid_matcher_during_discovery() {
        let mut handlers = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut Vec::new(),
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::PostToolUse,
            vec![command_group(Some("Edit|Write"))],
        );

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(handlers.len(), 1);
        assert_eq!(handlers[0].event_name, HookEventName::PostToolUse);
        assert_eq!(
            handlers[0].matcher.as_ref().map(HookMatcher::as_str),
            Some("Edit|Write")
        );
    }

    #[test]
    fn toml_hook_discovery_ignores_malformed_state_entries() {
        let layer = ConfigLayerEntry::new(
            ConfigLayerSource::User {
                file: test_path_buf("/tmp/config.toml").abs(),
                profile: None,
            },
            config_with_malformed_state_and_session_start_hook(),
        );
        let mut warnings = Vec::new();

        let (_, hooks) = super::load_toml_hooks_from_layer(&layer, &mut warnings)
            .expect("valid hook events should still load");

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            hooks,
            HookEventsToml {
                session_start: vec![MatcherGroup {
                    matcher: None,
                    hooks: vec![HookHandlerConfig::Command {
                        command: "echo hello".to_string(),
                        command_windows: None,
                        timeout_sec: None,
                        r#async: false,
                        status_message: None,
                        on_failure: None,
                        include_workspace_roots: false,
                        additional_context_limit: None,
                    }],
                }],
                ..Default::default()
            }
        );
    }

    #[test]
    fn pre_tool_use_ignores_windows_command_override_during_local_discovery() {
        let mut handlers = Vec::new();
        let mut warnings = Vec::new();
        let mut display_order = 0;
        let source_path = source_path();
        let hook_states = std::collections::HashMap::new();

        append_matcher_groups(
            &mut handlers,
            &mut Vec::new(),
            &mut warnings,
            &mut display_order,
            &mut hook_handler_source(&source_path, &hook_states),
            HookEventName::PreToolUse,
            vec![MatcherGroup {
                matcher: Some("^Bash$".to_string()),
                hooks: vec![HookHandlerConfig::Command {
                    command: "echo unix".to_string(),
                    command_windows: Some("echo windows".to_string()),
                    timeout_sec: None,
                    r#async: false,
                    status_message: None,
                    on_failure: None,
                    include_workspace_roots: false,
                    additional_context_limit: None,
                }],
            }],
        );

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(handlers.len(), 1);
        assert_eq!(
            handlers[0].kind,
            ConfiguredHandlerKind::Command {
                command: "echo unix".to_string(),
                env: std::collections::HashMap::new(),
                r#async: false,
                posix_sh: false,
            }
        );
    }

    fn config_with_malformed_state_and_session_start_hook() -> TomlValue {
        serde_json::from_value(serde_json::json!({
            "hooks": {
                "state": {
                    "some_key": {
                        "enabled": "not a bool",
                    },
                },
                "SessionStart": [{
                    "hooks": [{
                        "type": "command",
                        "command": "echo hello",
                    }],
                }],
            },
        }))
        .expect("config TOML should deserialize")
    }

    #[test]
    fn hook_metadata_for_config_layer_source_discards_source_details() {
        let config_file = test_path_buf("/tmp/.codex/config.toml").abs();
        let dot_codex_folder = test_path_buf("/tmp/worktree/.codex").abs();

        assert_eq!(
            super::hook_metadata_for_config_layer_source(&ConfigLayerSource::System {
                file: config_file.clone(),
            }),
            (HookSource::System, true),
        );
        assert_eq!(
            super::hook_metadata_for_config_layer_source(&ConfigLayerSource::User {
                file: config_file.clone(),
                profile: None,
            }),
            (HookSource::User, false),
        );
        assert_eq!(
            super::hook_metadata_for_config_layer_source(&ConfigLayerSource::Project {
                dot_codex_folder
            }),
            (HookSource::Project, false),
        );
        assert_eq!(
            super::hook_metadata_for_config_layer_source(&ConfigLayerSource::Mdm {
                domain: "com.openai.codex".to_string(),
                key: "config".to_string(),
            }),
            (HookSource::Mdm, true),
        );
        assert_eq!(
            super::hook_metadata_for_config_layer_source(&ConfigLayerSource::EnterpriseManaged {
                id: "cfg_123".to_string(),
                name: "Base policy".to_string(),
            }),
            (HookSource::CloudManagedConfig, true),
        );
        assert_eq!(
            super::hook_metadata_for_config_layer_source(&ConfigLayerSource::SessionFlags),
            (HookSource::SessionFlags, false),
        );
        assert_eq!(
            super::hook_metadata_for_config_layer_source(
                &ConfigLayerSource::LegacyManagedConfigTomlFromFile { file: config_file },
            ),
            (HookSource::LegacyManagedConfigFile, true),
        );
        assert_eq!(
            super::hook_metadata_for_config_layer_source(
                &ConfigLayerSource::LegacyManagedConfigTomlFromMdm,
            ),
            (HookSource::LegacyManagedConfigMdm, true),
        );
    }
}
