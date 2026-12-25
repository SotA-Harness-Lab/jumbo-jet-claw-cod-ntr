// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: fill in a Claude Code plugin's variables and give its
// local servers its paths, and read Claude Code's `headers` and `timeout`
// Claude Code's `headers`, `timeout`, `headersHelper`, `oauth.scopes` and `alwaysLoad`; no Windows
// code; `headersHelper` and `alwaysLoad` come before Codex's keys of the same purpose

use codex_config::McpServerAuth;
use codex_config::McpServerConfig;
use codex_config::McpServerEnvVar;
use codex_config::McpServerTransportConfig;
use codex_utils_path_uri::LegacyAppPathString;
use codex_utils_path_uri::PathUri;
use serde::Deserialize;
use serde_json::Map as JsonMap;
use serde_json::Value as JsonValue;
use std::collections::BTreeMap;
use std::path::Path;
use tracing::warn;

#[path = "agent_plugin_config.rs"]
mod agent_plugin_config;

pub use agent_plugin_config::parse_agent_plugin_mcp_config;

#[derive(Clone, Copy, Debug)]
enum PluginMcpSource<'a> {
    Host {
        root: &'a Path,
    },
    Environment {
        root: &'a PathUri,
        environment_id: &'a str,
    },
}

/// One plugin MCP server that could not be normalized into runtime configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginMcpServerParseError {
    pub name: String,
    pub message: String,
}

/// Valid servers and per-server errors parsed from one plugin MCP file.
#[derive(Debug, Default, PartialEq)]
pub struct PluginMcpConfigParseOutcome {
    pub servers: BTreeMap<String, McpServerConfig>,
    pub errors: Vec<PluginMcpServerParseError>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginMcpServersFile {
    mcp_servers: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum PluginMcpFile {
    McpServersObject(PluginMcpServersFile),
    ServerMap(BTreeMap<String, JsonValue>),
}

impl PluginMcpFile {
    fn into_mcp_servers(self) -> BTreeMap<String, JsonValue> {
        match self {
            Self::McpServersObject(file) => file.mcp_servers,
            Self::ServerMap(mcp_servers) => mcp_servers,
        }
    }
}

/// Parses wrapped or plain plugin MCP declarations without runtime normalization.
pub fn parse_plugin_mcp_declarations(
    contents: &str,
) -> Result<BTreeMap<String, JsonValue>, serde_json::Error> {
    serde_json::from_str::<PluginMcpFile>(contents).map(PluginMcpFile::into_mcp_servers)
}

/// Parses the two supported plugin MCP file shapes and normalizes each server.
///
/// Native plugin HTTP servers share the regular MCP transport configuration;
/// relative helper commands therefore use the session's local process cwd.
///
/// Invalid individual servers are returned as errors without discarding valid
/// siblings. A malformed top-level document fails the whole parse.
pub fn parse_plugin_mcp_config(
    plugin_root: &Path,
    contents: &str,
) -> Result<PluginMcpConfigParseOutcome, serde_json::Error> {
    parse_plugin_mcp_config_from(contents, PluginMcpSource::Host { root: plugin_root })
}

/// Parses executor-owned plugin MCP config without interpreting the plugin root
/// as a path on the orchestrator host.
pub fn parse_executor_plugin_mcp_config(
    plugin_root: &PathUri,
    contents: &str,
    environment_id: &str,
) -> Result<PluginMcpConfigParseOutcome, serde_json::Error> {
    parse_plugin_mcp_config_from(
        contents,
        PluginMcpSource::Environment {
            root: plugin_root,
            environment_id,
        },
    )
}

/// Normalizes already-parsed declarations for one executor installation.
pub fn normalize_executor_plugin_mcp_declarations(
    plugin_root: &PathUri,
    declarations: BTreeMap<String, JsonValue>,
    environment_id: &str,
) -> PluginMcpConfigParseOutcome {
    normalize_plugin_mcp_declarations(
        declarations,
        PluginMcpSource::Environment {
            root: plugin_root,
            environment_id,
        },
    )
}

impl PluginMcpSource<'_> {
    fn display(self) -> String {
        match self {
            Self::Host { root } => root.display().to_string(),
            Self::Environment { root, .. } => root.to_string(),
        }
    }
}

fn parse_plugin_mcp_config_from(
    contents: &str,
    source: PluginMcpSource<'_>,
) -> Result<PluginMcpConfigParseOutcome, serde_json::Error> {
    let declarations = parse_plugin_mcp_declarations(contents)?;
    Ok(normalize_plugin_mcp_declarations(declarations, source))
}

fn normalize_plugin_mcp_declarations(
    declarations: BTreeMap<String, JsonValue>,
    source: PluginMcpSource<'_>,
) -> PluginMcpConfigParseOutcome {
    let mut outcome = PluginMcpConfigParseOutcome::default();

    for (name, config_value) in declarations {
        match normalize_plugin_mcp_server(&name, config_value, source) {
            Ok(config) => {
                outcome.servers.insert(name, config);
            }
            Err(message) => outcome
                .errors
                .push(PluginMcpServerParseError { name, message }),
        }
    }

    outcome
}

fn normalize_plugin_mcp_server(
    name: &str,
    value: JsonValue,
    source: PluginMcpSource<'_>,
) -> Result<McpServerConfig, String> {
    // As in Claude Code, a `headersHelper` runs in a shell, so the plugin's options cannot be
    // put into it; the declaration is refused rather than run with them left out.
    if value
        .get(codex_claude_compat::HEADERS_HELPER)
        .and_then(JsonValue::as_str)
        .is_some_and(|command| command.contains("${user_config."))
    {
        return Err(
            "`headersHelper` cannot reference ${user_config.*}; put the option in `headers`"
                .to_string(),
        );
    }
    let mut object = normalize_plugin_mcp_server_value(name, value, source);
    // Only host config layers can declare helper environment grants.
    object.remove("http_headers_helper_env_vars");
    if let PluginMcpSource::Environment {
        root,
        environment_id,
    } = source
    {
        object.insert(
            "environment_id".to_string(),
            JsonValue::String(environment_id.to_string()),
        );
        if object.contains_key("command") {
            match object.remove("cwd") {
                Some(JsonValue::String(cwd)) => object.insert(
                    "cwd".to_string(),
                    JsonValue::String(environment_cwd(root, Some(&cwd))?.into_string()),
                ),
                Some(JsonValue::Null) | None => object.insert(
                    "cwd".to_string(),
                    JsonValue::String(
                        environment_cwd(root, /*configured_cwd*/ None)?.into_string(),
                    ),
                ),
                Some(value) => object.insert("cwd".to_string(), value),
            };
        }
    }

    let mut config = serde_json::from_value::<McpServerConfig>(JsonValue::Object(object))
        .map_err(|err| err.to_string())?;
    if matches!(config.auth, McpServerAuth::EmaAuth) {
        return Err(
            "plugin MCP declarations cannot select ema_auth; configure enterprise authentication in host policy"
                .to_string(),
        );
    }
    if matches!(source, PluginMcpSource::Environment { .. }) {
        bind_environment_env_vars(&mut config)?;
    }
    Ok(config)
}

fn environment_cwd(
    root: &PathUri,
    configured_cwd: Option<&str>,
) -> Result<LegacyAppPathString, String> {
    let Some(configured_cwd) = configured_cwd else {
        return Ok(root.clone().into());
    };
    let cwd = PathUri::parse(configured_cwd)
        .or_else(|_| root.join(configured_cwd))
        .map_err(|err| format!("invalid cwd `{configured_cwd}`: {err}"))?;
    if !cwd.starts_with(root) {
        return Err(format!(
            "cwd `{configured_cwd}` must remain within plugin root `{root}`"
        ));
    }
    Ok(cwd.into())
}

fn bind_environment_env_vars(config: &mut McpServerConfig) -> Result<(), String> {
    let is_local_environment = config.is_local_environment();
    let env_vars = match &mut config.transport {
        McpServerTransportConfig::Stdio { env_vars, .. } => env_vars,
        // Bearer credentials resolve on the executor; other header variables do not yet.
        McpServerTransportConfig::StreamableHttp {
            env_http_headers, ..
        } => {
            if is_local_environment {
                return Ok(());
            }
            if env_http_headers
                .as_ref()
                .is_some_and(|headers| !headers.is_empty())
            {
                return Err(
                    "`env_http_headers` requires executor-side environment resolution for an executor-owned HTTP MCP"
                        .to_string(),
                );
            }
            return Ok(());
        }
    };
    for env_var in env_vars {
        match env_var {
            McpServerEnvVar::Name(name) if !is_local_environment => {
                *env_var = McpServerEnvVar::Config {
                    name: std::mem::take(name),
                    source: Some("remote".to_string()),
                };
            }
            McpServerEnvVar::Name(_) => {}
            McpServerEnvVar::Config { name, source } => {
                match (is_local_environment, source.as_deref()) {
                    (true, None | Some("local")) | (false, Some("remote")) => {}
                    (true, Some("remote")) => {
                        return Err(format!(
                            "env_vars entry `{name}` cannot use source `remote` in a local environment"
                        ));
                    }
                    (false, None) => *source = Some("remote".to_string()),
                    (false, Some("local")) => {
                        return Err(format!(
                            "env_vars entry `{name}` cannot use source `local` in an executor-owned plugin"
                        ));
                    }
                    (_, Some(source)) => unreachable!("validated env_vars source `{source}`"),
                }
            }
        }
    }
    Ok(())
}

fn normalize_plugin_mcp_server_value(
    name: &str,
    value: JsonValue,
    source: PluginMcpSource<'_>,
) -> JsonMap<String, JsonValue> {
    let mut value = value;
    // A Claude Code plugin's server may refer to the plugin's install path, its data
    // directory and the options the user set for it (`${CLAUDE_PLUGIN_ROOT}`,
    // `${CLAUDE_PLUGIN_DATA}`, `${user_config.KEY}`).
    let plugin = match source {
        PluginMcpSource::Host { root } => codex_claude_compat::PluginVariables::load(root),
        PluginMcpSource::Environment { .. } => None,
    };
    let mut claude_plugin_root = None;
    if let Some(plugin) = &plugin {
        substitute_plugin_variables(&mut value, plugin, &source.display());
        if let PluginMcpSource::Host { root } = source {
            claude_plugin_root = Some(root);
        }
    }
    let mut object = match value {
        JsonValue::Object(object) => object,
        _ => return JsonMap::new(),
    };

    // As in Claude Code, the plugin's local server also finds the two paths in its
    // environment, unless its own `env` sets them.
    if let Some(plugin) = &plugin
        && object.contains_key("command")
    {
        let env = object
            .entry("env".to_string())
            .or_insert_with(|| JsonValue::Object(JsonMap::new()));
        if let JsonValue::Object(env) = env {
            for (name, path) in plugin.server_env() {
                env.entry(name).or_insert(JsonValue::String(path));
            }
        }
    }

    if let Some(JsonValue::String(transport_type)) = object.remove("type") {
        match transport_type.as_str() {
            "http" | "streamable_http" | "streamable-http" | "stdio" => {}
            // Claude Code's deprecated `sse` transport. Codex has no client for it, so the
            // url is tried over streamable HTTP, which a server that speaks both answers.
            "sse" => warn!(
                server = name,
                "MCP server uses the deprecated `sse` transport, which this client does not \
                 speak; trying streamable HTTP at its url"
            ),
            other => {
                let plugin_display = source.display();
                warn!(
                    plugin = %plugin_display,
                    transport = other,
                    "plugin MCP server uses an unknown transport type"
                );
            }
        }
    }

    if let Some(JsonValue::Object(mut oauth)) = object.remove("oauth") {
        if let Some(callback_url) = oauth.remove("callbackUrl") {
            oauth
                .entry("callback_url".to_string())
                .or_insert(callback_url);
        }

        if let Some(callback_port) = oauth.remove("callbackPort") {
            oauth
                .entry("callback_port".to_string())
                .or_insert(callback_port);
        }

        if let Some(client_id) = oauth.remove("clientId") {
            oauth.entry("client_id".to_string()).or_insert(client_id);
        }

        if let Some(client_secret) = oauth.remove("clientSecret") {
            oauth
                .entry("client_secret".to_string())
                .or_insert(client_secret);
        }

        // Claude Code's `oauth.scopes` is one space-separated string; Codex requests the
        // server's `scopes`. Its `authServerMetadataUrl` has no counterpart and is dropped.
        if let Some(JsonValue::String(scopes)) = oauth.remove("scopes")
            && !object.contains_key("scopes")
        {
            let scopes = scopes
                .split_whitespace()
                .map(|scope| JsonValue::String(scope.to_string()))
                .collect::<Vec<_>>();
            if !scopes.is_empty() {
                object.insert("scopes".to_string(), JsonValue::Array(scopes));
            }
        }
        if oauth.remove("authServerMetadataUrl").is_some() {
            warn!(
                server = name,
                "MCP server's oauth.authServerMetadataUrl is not supported; discovery is used"
            );
        }

        if !oauth.is_empty() {
            object.insert("oauth".to_string(), JsonValue::Object(oauth));
        }
    }

    // Claude Code names a remote server's headers `headers`.
    if object.contains_key("url")
        && !object.contains_key("http_headers")
        && let Some(headers) = object.remove("headers")
    {
        object.insert("http_headers".to_string(), headers);
    }

    // Claude Code's `headersHelper` prints headers to send, as Codex's `http_headers_helper`
    // does; it is run with the variables Claude Code gives it, a plugin's from the plugin's
    // root. It takes the place of an `http_headers_helper` the same declaration gives.
    if let Some(helper) = object.remove(codex_claude_compat::HEADERS_HELPER)
        && let JsonValue::String(command) = helper
        && let Some(JsonValue::String(url)) = object.get("url")
    {
        let command =
            codex_claude_compat::headers_helper_script(&command, name, url, claude_plugin_root);
        object.insert(
            "http_headers_helper".to_string(),
            JsonValue::String(command),
        );
    }

    // Claude Code's per-server tool timeout is `timeout`, in milliseconds; as in Claude
    // Code, a value below a second is ignored.
    if let Some(timeout) = object.remove("timeout")
        && !object.contains_key("tool_timeout_sec")
        && let Some(millis) = timeout.as_f64().filter(|millis| *millis >= 1000.0)
    {
        object.insert(
            "tool_timeout_sec".to_string(),
            JsonValue::from(millis / 1000.0),
        );
    }

    // Claude Code's `alwaysLoad`: `true` offers the server's tools upfront rather than
    // through tool search; `false` keeps all of them deferred, those whose own
    // `anthropic/alwaysLoad` asks to load upfront included. It decides tool search over an
    // `omit_tools_from` the same declaration gives, whose other surfaces stay.
    if let Some(always_load) = object.remove("alwaysLoad")
        && let Some(always_load) = always_load.as_bool()
    {
        let mut omitted = match object.remove("omit_tools_from") {
            Some(JsonValue::Array(surfaces)) => surfaces,
            _ => Vec::new(),
        };
        omitted.retain(|surface| surface.as_str() != Some("deferred"));
        if always_load {
            omitted.push(JsonValue::from("deferred"));
        }
        object.insert("omit_tools_from".to_string(), JsonValue::Array(omitted));
    }

    if let PluginMcpSource::Host { root } = source
        && let Some(JsonValue::String(cwd)) = object.get("cwd")
        && !Path::new(cwd).is_absolute()
    {
        object.insert(
            "cwd".to_string(),
            JsonValue::String(root.join(cwd).display().to_string()),
        );
    }

    object
}

/// Fills in a Claude Code plugin's variables in every string of a server's declaration. A
/// string that names a required or undeclared option without a value is left as written.
fn substitute_plugin_variables(
    value: &mut JsonValue,
    plugin: &codex_claude_compat::PluginVariables,
    plugin_display: &str,
) {
    match value {
        JsonValue::String(text) => match plugin.substitute(text) {
            Ok(substituted) => *text = substituted,
            Err(option) => warn!(
                plugin = %plugin_display,
                option = %option,
                "plugin MCP server names an option that has no value; set it in Claude Code"
            ),
        },
        JsonValue::Array(items) => {
            for item in items {
                substitute_plugin_variables(item, plugin, plugin_display);
            }
        }
        JsonValue::Object(fields) => {
            for field in fields.values_mut() {
                substitute_plugin_variables(field, plugin, plugin_display);
            }
        }
        JsonValue::Null | JsonValue::Bool(_) | JsonValue::Number(_) => {}
    }
}

#[cfg(test)]
#[path = "plugin_config_tests.rs"]
mod tests;
