// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The language servers a Claude Code plugin declares: `.lsp.json` at the plugin's root,
//! then `lspServers` of its `plugin.json` (a path to such a file, a map of server name to
//! settings, or an array of either), a later declaration of a name replacing an earlier one.

use std::collections::BTreeMap;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Map;
use serde_json::Value;

use crate::mcp::expand_env_text;
use crate::plugin_vars::PluginVariables;
use crate::settings::read_settings;

const DEFAULT_FILE: &str = ".lsp.json";

/// The fields of a server's settings; any other makes the entry invalid, as in Claude Code.
const FIELDS: &[&str] = &[
    "command",
    "args",
    "extensionToLanguage",
    "transport",
    "env",
    "initializationOptions",
    "settings",
    "workspaceFolder",
    "startupTimeout",
    "shutdownTimeout",
    "requestTimeout",
    "restartOnCrash",
    "maxRestarts",
    "diagnostics",
];

/// How long a server may take to answer a request when its settings do not say (Claude
/// Code's default, newer versions).
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_millis(60_000);
/// How long a server may take to shut down when its settings do not say (Claude Code's
/// default, newer versions).
const DEFAULT_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(60_000);
/// How often a crashed server is started again when its settings do not say.
const DEFAULT_MAX_RESTARTS: u32 = 3;

/// One language server of a plugin, with the plugin's variables and the environment's
/// filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct LspServerConfig {
    /// `plugin:<plugin>:<server>`, Claude Code's name for a plugin's server.
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    /// The LSP language id of each file extension the server handles, the extension in
    /// lower case with its dot (`.rs`).
    pub extension_to_language: BTreeMap<String, String>,
    /// The variables added to the server's environment: `CLAUDE_PLUGIN_ROOT`,
    /// `CLAUDE_PLUGIN_DATA`, then the settings' own `env`, which wins.
    pub env: Vec<(String, String)>,
    pub initialization_options: Value,
    /// Sent with `workspace/didChangeConfiguration` once the server is initialized.
    pub settings: Option<Value>,
    /// The server's workspace folder and working directory, the session's when `None`.
    pub workspace_folder: Option<String>,
    pub startup_timeout: Option<Duration>,
    pub request_timeout: Duration,
    /// Whether a server that ended on its own is started again (Claude Code's default).
    pub restart_on_crash: bool,
    /// How often a server that ended on its own is started again before it is given up.
    pub max_restarts: u32,
    /// How long a server may take to shut down when asked before it is killed.
    pub shutdown_timeout: Duration,
    /// Whether the model is told what the server reports about a file after an edit.
    pub diagnostics: bool,
}

/// The language servers of the plugin installed at `root`, with a warning for each
/// declaration left out. `env` reads the environment `${VAR}` is expanded from.
pub fn plugin_lsp_servers(
    root: &Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> (Vec<LspServerConfig>, Vec<String>) {
    let mut warnings = Vec::new();
    let Some(variables) = PluginVariables::load(root) else {
        return (Vec::new(), warnings);
    };
    let servers = declared_servers(root, &variables.name, &mut warnings);
    let servers = servers
        .into_iter()
        .filter_map(
            |(name, settings)| match resolve(&name, &settings, &variables, env) {
                Ok(server) => Some(server),
                Err(reason) => {
                    warnings.push(invalid(&variables.name, &name, &reason));
                    None
                }
            },
        )
        .collect();
    (servers, warnings)
}

fn invalid(plugin: &str, what: &str, reason: &str) -> String {
    format!("Claude Code plugin {plugin}: LSP server configuration {what} skipped: {reason}")
}

/// The valid server entries of the plugin, by name, in the order of their names.
fn declared_servers(
    root: &Path,
    plugin: &str,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, Map<String, Value>> {
    let mut servers = BTreeMap::new();
    let default_file = root.join(DEFAULT_FILE);
    if default_file.is_file() {
        add_file(&default_file, DEFAULT_FILE, plugin, &mut servers, warnings);
    }
    let manifest = crate::plugin_manifest::read_claude_manifest(root);
    let declarations = match manifest
        .as_ref()
        .and_then(|manifest| manifest.get("lspServers"))
    {
        Some(Value::Array(declarations)) => declarations.iter().collect(),
        Some(declaration) => vec![declaration],
        None => Vec::new(),
    };
    for declaration in declarations {
        match declaration {
            Value::String(path) => match path_inside(root, path) {
                Some(file) => add_file(&file, path, plugin, &mut servers, warnings),
                None => warnings.push(invalid(
                    plugin,
                    path,
                    "the path must be relative and inside the plugin's directory",
                )),
            },
            Value::Object(entries) => {
                for (name, settings) in entries {
                    match validate(settings) {
                        Ok(settings) => {
                            servers.insert(name.clone(), settings);
                        }
                        Err(reason) => warnings.push(invalid(plugin, name, &reason)),
                    }
                }
            }
            _ => warnings.push(invalid(
                plugin,
                "in lspServers",
                "expected a path, or a map of server name to settings",
            )),
        }
    }
    servers
}

/// Adds the servers of a `.lsp.json` file. One invalid entry leaves the whole file out, as
/// in Claude Code, which validates a file as a whole.
fn add_file(
    file: &Path,
    shown: &str,
    plugin: &str,
    servers: &mut BTreeMap<String, Map<String, Value>>,
    warnings: &mut Vec<String>,
) {
    let entries = match read_settings(file) {
        Ok(Some(Value::Object(entries))) => entries,
        Ok(Some(_)) => {
            warnings.push(invalid(
                plugin,
                shown,
                "expected a map of server name to settings",
            ));
            return;
        }
        Ok(None) => {
            warnings.push(invalid(plugin, shown, "the file does not exist"));
            return;
        }
        Err(err) => {
            warnings.push(invalid(
                plugin,
                shown,
                &format!("failed to parse JSON: {err}"),
            ));
            return;
        }
    };
    let mut valid = Vec::new();
    for (name, settings) in &entries {
        match validate(settings) {
            Ok(settings) => valid.push((name.clone(), settings)),
            Err(reason) => {
                warnings.push(invalid(plugin, shown, &format!("server {name}: {reason}")));
                return;
            }
        }
    }
    servers.extend(valid);
}

/// `relative` below `root`, or `None` when it is absolute or leaves the plugin.
fn path_inside(root: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    let mut depth = 0usize;
    for component in path.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => depth = depth.checked_sub(1)?,
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (depth > 0).then(|| root.join(path))
}

/// Checks a server's settings as Claude Code's schema does; `Err` says what is wrong.
fn validate(settings: &Value) -> Result<Map<String, Value>, String> {
    let Value::Object(settings) = settings else {
        return Err("expected an object".to_string());
    };
    if let Some(unknown) = settings.keys().find(|key| !FIELDS.contains(&key.as_str())) {
        return Err(format!("unknown field \"{unknown}\""));
    }
    match settings.get("command") {
        Some(Value::String(command)) if command.is_empty() => {
            return Err("`command` is empty".to_string());
        }
        Some(Value::String(command)) if command.contains(' ') && !command.starts_with('/') => {
            return Err(
                "`command` should not contain spaces; use `args` for arguments".to_string(),
            );
        }
        Some(Value::String(_)) => {}
        _ => return Err("`command` is required, as a string".to_string()),
    }
    match settings.get("extensionToLanguage") {
        Some(Value::Object(extensions)) if !extensions.is_empty() => {
            for (extension, language) in extensions {
                if extension.chars().count() < 2 || !extension.starts_with('.') {
                    return Err(format!(
                        "file extension `{extension}` must start with a dot (\".ts\", not \"ts\")"
                    ));
                }
                if !language
                    .as_str()
                    .is_some_and(|language| !language.is_empty())
                {
                    return Err(format!(
                        "the language of `{extension}` must be a non-empty string"
                    ));
                }
            }
        }
        _ => {
            return Err("`extensionToLanguage` is required, with at least one mapping".to_string());
        }
    }
    if let Some(args) = settings.get("args") {
        let valid = args.as_array().is_some_and(|args| {
            args.iter()
                .all(|arg| arg.as_str().is_some_and(|arg| !arg.is_empty()))
        });
        if !valid {
            return Err("`args` must be an array of non-empty strings".to_string());
        }
    }
    if let Some(transport) = settings.get("transport")
        && !matches!(transport.as_str(), Some("stdio" | "socket"))
    {
        return Err("`transport` must be \"stdio\" or \"socket\"".to_string());
    }
    if let Some(env) = settings.get("env") {
        let valid = env
            .as_object()
            .is_some_and(|env| env.values().all(Value::is_string));
        if !valid {
            return Err("`env` must be a map of strings".to_string());
        }
    }
    if let Some(folder) = settings.get("workspaceFolder")
        && !folder.is_string()
    {
        return Err("`workspaceFolder` must be a string".to_string());
    }
    for field in ["startupTimeout", "shutdownTimeout", "requestTimeout"] {
        if let Some(value) = settings.get(field)
            && !value.as_u64().is_some_and(|value| value > 0)
        {
            return Err(format!("`{field}` must be a positive integer"));
        }
    }
    if let Some(value) = settings.get("maxRestarts")
        && value
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .is_none()
    {
        return Err("`maxRestarts` must be an integer not below 0".to_string());
    }
    for field in ["restartOnCrash", "diagnostics"] {
        if let Some(value) = settings.get(field)
            && !value.is_boolean()
        {
            return Err(format!("`{field}` must be true or false"));
        }
    }
    Ok(settings.clone())
}

/// A validated entry as the server it starts: the plugin's variables and the environment's
/// filled in in `command`, `args`, `env` and `workspaceFolder`. `Err` names an option of
/// the plugin that has no value.
fn resolve(
    name: &str,
    settings: &Map<String, Value>,
    variables: &PluginVariables,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<LspServerConfig, String> {
    let fill = |text: &str| -> Result<String, String> {
        variables
            .substitute(text)
            .map(|text| expand_env_text(&text, env))
            .map_err(|option| format!("the plugin's option `{option}` has no value"))
    };
    let text = |field: &str| settings.get(field).and_then(Value::as_str);
    let millis = |field: &str| {
        settings
            .get(field)
            .and_then(Value::as_u64)
            .map(Duration::from_millis)
    };
    let command = fill(text("command").unwrap_or_default())?;
    let args = settings
        .get("args")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(&fill)
        .collect::<Result<Vec<_>, _>>()?;
    let mut server_env = variables.server_env();
    for (key, value) in settings
        .get("env")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let value = fill(value.as_str().unwrap_or_default())?;
        server_env.retain(|(existing, _)| existing != key);
        server_env.push((key.clone(), value));
    }
    let extension_to_language = settings
        .get("extensionToLanguage")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(extension, language)| {
            Some((extension.to_lowercase(), language.as_str()?.to_string()))
        })
        .collect();
    Ok(LspServerConfig {
        name: format!("plugin:{}:{name}", variables.name),
        command,
        args,
        extension_to_language,
        env: server_env,
        initialization_options: settings
            .get("initializationOptions")
            .cloned()
            .unwrap_or_else(|| Value::Object(Map::new())),
        settings: settings.get("settings").cloned(),
        workspace_folder: text("workspaceFolder").map(fill).transpose()?,
        startup_timeout: millis("startupTimeout"),
        request_timeout: millis("requestTimeout").unwrap_or(DEFAULT_REQUEST_TIMEOUT),
        restart_on_crash: settings
            .get("restartOnCrash")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        shutdown_timeout: millis("shutdownTimeout").unwrap_or(DEFAULT_SHUTDOWN_TIMEOUT),
        max_restarts: settings
            .get("maxRestarts")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(DEFAULT_MAX_RESTARTS),
        diagnostics: settings
            .get("diagnostics")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    })
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
