// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;
use std::time::Duration;

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

fn plugin(manifest: serde_json::Value, lsp_json: Option<serde_json::Value>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join(".claude-plugin")).expect("manifest dir");
    std::fs::write(
        dir.path().join(".claude-plugin/plugin.json"),
        serde_json::to_string(&manifest).expect("manifest"),
    )
    .expect("write manifest");
    if let Some(lsp_json) = lsp_json {
        std::fs::write(
            dir.path().join(DEFAULT_FILE),
            serde_json::to_string(&lsp_json).expect("lsp json"),
        )
        .expect("write .lsp.json");
    }
    dir
}

fn load(root: &Path) -> (Vec<LspServerConfig>, Vec<String>) {
    let variables = PluginVariables::load_with_home(root, None).expect("plugin");
    let mut warnings = Vec::new();
    let servers = declared_servers(root, &variables.name, &mut warnings)
        .into_iter()
        .filter_map(|(name, settings)| {
            resolve(&name, &settings, &variables, &|name| {
                (name == "TOOLS").then(|| "/opt/tools".to_string())
            })
            .ok()
        })
        .collect();
    (servers, warnings)
}

#[test]
fn reads_the_default_file_with_claude_codes_defaults() {
    let dir = plugin(
        json!({"name": "gopls-lsp"}),
        Some(json!({"go": {
            "command": "gopls",
            "args": ["serve"],
            "extensionToLanguage": {".GO": "go"},
        }})),
    );
    let (servers, warnings) = load(dir.path());
    assert_eq!(warnings, Vec::<String>::new());
    assert_eq!(servers.len(), 1);
    let server = &servers[0];
    assert_eq!(server.name, "plugin:gopls-lsp:go");
    assert_eq!(server.command, "gopls");
    assert_eq!(server.args, vec!["serve".to_string()]);
    assert_eq!(
        server.extension_to_language.get(".go").map(String::as_str),
        Some("go")
    );
    assert_eq!(server.initialization_options, json!({}));
    assert_eq!(server.request_timeout, Duration::from_millis(60_000));
    assert_eq!(server.max_restarts, 3);
    assert!(server.diagnostics);
    assert!(server.restart_on_crash);
    assert_eq!(server.startup_timeout, None);
    assert_eq!(server.shutdown_timeout, Duration::from_millis(60_000));
    assert_eq!(
        server.env,
        vec![(
            "CLAUDE_PLUGIN_ROOT".to_string(),
            dir.path().to_string_lossy().into_owned()
        )]
    );
}

#[test]
fn a_later_declaration_replaces_an_earlier_one_of_the_same_name() {
    let dir = plugin(
        json!({"name": "p", "lspServers": [
            "./extra.json",
            {"a": {"command": "third", "extensionToLanguage": {".a": "a"}}},
        ]}),
        Some(json!({
            "a": {"command": "first", "extensionToLanguage": {".a": "a"}},
            "b": {"command": "kept", "extensionToLanguage": {".b": "b"}},
        })),
    );
    std::fs::write(
        dir.path().join("extra.json"),
        r#"{"a": {"command": "second", "extensionToLanguage": {".a": "a"}}}"#,
    )
    .expect("write extra");
    let (servers, warnings) = load(dir.path());
    assert_eq!(warnings, Vec::<String>::new());
    let commands: Vec<_> = servers
        .iter()
        .map(|server| (server.name.as_str(), server.command.as_str()))
        .collect();
    assert_eq!(
        commands,
        vec![("plugin:p:a", "third"), ("plugin:p:b", "kept")]
    );
}

#[test]
fn fills_in_the_plugin_root_and_the_environment() {
    let dir = plugin(
        json!({"name": "p", "lspServers": {"s": {
            "command": "${CLAUDE_PLUGIN_ROOT}/bin/server",
            "args": ["--tools", "${TOOLS}", "${MISSING:-fallback}"],
            "env": {"SERVER_HOME": "${TOOLS}/home"},
            "workspaceFolder": "${TOOLS}/ws",
            "extensionToLanguage": {".x": "x"},
            "startupTimeout": 1500,
            "requestTimeout": 20,
            "maxRestarts": 0,
            "diagnostics": false,
            "restartOnCrash": false,
            "shutdownTimeout": 250,
        }}}),
        None,
    );
    let (servers, warnings) = load(dir.path());
    assert_eq!(warnings, Vec::<String>::new());
    let server = &servers[0];
    assert_eq!(
        server.command,
        format!("{}/bin/server", dir.path().to_string_lossy())
    );
    assert_eq!(server.args, vec!["--tools", "/opt/tools", "fallback"]);
    assert_eq!(
        server.env.last(),
        Some(&("SERVER_HOME".to_string(), "/opt/tools/home".to_string()))
    );
    assert_eq!(server.workspace_folder.as_deref(), Some("/opt/tools/ws"));
    assert_eq!(server.startup_timeout, Some(Duration::from_millis(1500)));
    assert_eq!(server.request_timeout, Duration::from_millis(20));
    assert_eq!(server.max_restarts, 0);
    assert!(!server.diagnostics);
    assert!(!server.restart_on_crash);
    assert_eq!(server.shutdown_timeout, Duration::from_millis(250));
}

#[test]
fn refuses_what_claude_codes_schema_refuses() {
    let base = json!({"command": "srv", "extensionToLanguage": {".x": "x"}});
    let with = |field: &str, value: serde_json::Value| {
        let mut settings = base.clone();
        settings[field] = value;
        settings
    };
    assert!(validate(&base).is_ok());
    assert!(validate(&with("transport", json!("socket"))).is_ok());
    assert!(validate(&with("diagnostics", json!(false))).is_ok());
    assert!(validate(&with("command", json!("/opt/my tools/srv"))).is_ok());
    for invalid in [
        with("command", json!("srv --stdio")),
        with("command", json!("")),
        with("extensionToLanguage", json!({})),
        with("extensionToLanguage", json!({"x": "x"})),
        with("extensionToLanguage", json!({".x": ""})),
        with("args", json!([""])),
        with("transport", json!("pipe")),
        with("startupTimeout", json!(0)),
        with("requestTimeout", json!(1.5)),
        with("maxRestarts", json!(-1)),
        with("restartOnCrash", json!("yes")),
        with("loggingConfig", json!({})),
        json!({"extensionToLanguage": {".x": "x"}}),
    ] {
        assert!(validate(&invalid).is_err(), "{invalid} should be refused");
    }
}

#[test]
fn an_invalid_entry_leaves_its_file_out_and_a_path_outside_the_plugin_is_refused() {
    let dir = plugin(
        json!({"name": "p", "lspServers": ["../outside.json", {
            "good": {"command": "srv", "extensionToLanguage": {".x": "x"}},
            "bad": {"command": "srv"},
        }]}),
        Some(json!({
            "fine": {"command": "srv", "extensionToLanguage": {".y": "y"}},
            "broken": {"command": "srv", "extensionToLanguage": {".z": "z"}, "bogus": 1},
        })),
    );
    let (servers, warnings) = load(dir.path());
    let names: Vec<_> = servers.iter().map(|server| server.name.as_str()).collect();
    assert_eq!(names, vec!["plugin:p:good"]);
    assert_eq!(warnings.len(), 3, "{warnings:?}");
}
