// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's MCP behaviour: the names of a plugin's servers, as tools, permission rules
//! and hook matchers see them; `alwaysLoad`; the limits on a tool's result; how long the first
//! turn waits for servers still starting; what a server is given of the session.

use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use anyhow::Result;
use codex_protocol::config_types::TrustLevel;
use core_test_support::hooks::trust_discovered_hooks;
use core_test_support::responses;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_function_call_with_namespace;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::stdio_server_bin;
use core_test_support::test_codex::TestCodex;
use core_test_support::test_codex::TestCodexBuilder;
use core_test_support::test_codex::test_codex;
use core_test_support::wait_for_mcp_server;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;
use tempfile::TempDir;
use test_case::test_case;

const PLUGIN_SERVER: &str = "plugin:sample:db";
const PLUGIN_NAMESPACE: &str = "mcp__plugin_sample_db";
const PLUGIN_ECHO_TOOL: &str = "mcp__plugin_sample_db__echo";
const OTHER_PLUGIN_NAMESPACE: &str = "mcp__plugin_sample_other";

/// Installs a plugin in Claude Code's format, `sample@test`, whose `.mcp.json` declares
/// `server` as `db` and as `other`.
fn write_claude_plugin(home: &TempDir, server: Value) -> Result<PathBuf> {
    write_claude_plugin_servers(home, json!({ "db": server, "other": server }))
}

/// Installs a plugin in Claude Code's format, `sample@test`, whose `.mcp.json` declares
/// `servers`.
fn write_claude_plugin_servers(home: &TempDir, servers: Value) -> Result<PathBuf> {
    let plugin_root = home.path().join("plugins/cache/test/sample/local");
    fs::create_dir_all(plugin_root.join(".claude-plugin"))?;
    fs::write(
        plugin_root.join(".claude-plugin/plugin.json"),
        r#"{"name":"sample","description":"A Claude Code plugin"}"#,
    )?;
    fs::write(
        plugin_root.join(".mcp.json"),
        serde_json::to_vec(&json!({ "mcpServers": servers }))?,
    )?;
    fs::write(
        home.path().join("config.toml"),
        "[features]\nplugins = true\n\n[plugins.\"sample@test\"]\nenabled = true\n",
    )?;
    Ok(plugin_root)
}

/// A session with the plugin installed, offering MCP tools directly rather than through
/// tool search.
fn plugin_session(home: Arc<TempDir>) -> TestCodexBuilder {
    plugin_session_with_tool_search(home, /*tool_search*/ false)
}

fn plugin_session_with_tool_search(home: Arc<TempDir>, tool_search: bool) -> TestCodexBuilder {
    test_codex()
        .with_home(home)
        .with_model_info_override("gpt-5.4", move |model| {
            model.supports_search_tool = tool_search;
        })
}

fn read_jsonl(path: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(path)
        .with_context(|| format!("read {}", path.display()))?
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).context("parse hook input"))
        .collect()
}

/// A `PreToolUse` hook for `matcher` that logs its input to `<name>.jsonl` and, when `deny`,
/// refuses the call.
fn pre_tool_use_hook(home: &Path, name: &str, matcher: &str, deny: bool) -> Result<Value> {
    let script = home.join(format!("{name}.py"));
    let log = home.join(format!("{name}.jsonl"));
    let decision = if deny {
        r#"print(json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": "plugin server matched"}}))"#
    } else {
        ""
    };
    fs::write(
        &script,
        format!(
            r#"import json
import sys
from pathlib import Path

payload = json.load(sys.stdin)
with Path(r"{log}").open("a", encoding="utf-8") as handle:
    handle.write(json.dumps(payload) + "\n")
{decision}
"#,
            log = log.display(),
        ),
    )?;
    Ok(json!({
        "matcher": matcher,
        "hooks": [{ "type": "command", "command": format!("python3 {}", script.display()) }],
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hook_matchers_see_a_plugin_server_under_its_plugin_name() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let call_id = "plugin-echo";
    let responses = mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("resp-1"),
                ev_function_call_with_namespace(
                    call_id,
                    PLUGIN_NAMESPACE,
                    "echo",
                    &json!({ "message": "ping" }).to_string(),
                ),
                ev_completed("resp-1"),
            ]),
            sse(vec![
                ev_response_created("resp-2"),
                ev_assistant_message("msg-1", "done"),
                ev_completed("resp-2"),
            ]),
        ],
    )
    .await;
    let home = Arc::new(TempDir::new()?);
    write_claude_plugin(&home, json!({ "command": stdio_server_bin()? }))?;
    let full = pre_tool_use_hook(
        home.path(),
        "full_name",
        "mcp__plugin_sample_db__.*",
        /*deny*/ true,
    )?;
    // The name the plugin declared the server under is not the server's name.
    let bare = pre_tool_use_hook(home.path(), "bare_name", "mcp__db__.*", /*deny*/ false)?;
    fs::write(
        home.path().join("hooks.json"),
        json!({ "hooks": { "PreToolUse": [full, bare] } }).to_string(),
    )?;
    let test = plugin_session(Arc::clone(&home))
        .with_config(trust_discovered_hooks)
        .build(&server)
        .await?;
    wait_for_mcp_server(&test.codex, PLUGIN_SERVER).await?;

    test.submit_turn("call the plugin's echo tool").await?;

    let requests = responses.requests();
    assert!(requests[0].tool_by_name(PLUGIN_NAMESPACE, "echo").is_some());
    let output = requests[1]
        .function_call_output_text(call_id)
        .expect("the blocked call has an output");
    assert!(
        output.contains(&format!(
            "Tool call blocked by PreToolUse hook: plugin server matched. Tool: {PLUGIN_ECHO_TOOL}"
        )),
        "unexpected output: {output}"
    );
    let inputs = read_jsonl(&home.path().join("full_name.jsonl"))?;
    assert_eq!(
        inputs
            .iter()
            .map(|input| input["tool_name"].clone())
            .collect::<Vec<_>>(),
        vec![json!(PLUGIN_ECHO_TOOL)]
    );
    assert!(!home.path().join("bare_name.jsonl").exists());
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_permission_rule_names_a_plugin_server_by_its_plugin_name() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let response = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-1"),
        ]),
    )
    .await;
    let home = Arc::new(TempDir::new()?);
    write_claude_plugin(&home, json!({ "command": stdio_server_bin()? }))?;
    let test = plugin_session(home)
        .with_workspace_setup(|cwd, _fs| async move {
            let settings = cwd.as_path().join(".claude/settings.json");
            fs::create_dir_all(settings.parent().context("settings directory")?)?;
            // A rule on the name the plugin declared a server under reaches no plugin server.
            fs::write(
                &settings,
                json!({ "permissions": { "deny": ["mcp__plugin_sample_db", "mcp__other"] } })
                    .to_string(),
            )?;
            Ok(())
        })
        .build(&server)
        .await?;
    wait_for_mcp_server(&test.codex, PLUGIN_SERVER).await?;

    test.submit_turn("list the plugin's tools").await?;

    let request = response.single_request();
    assert_eq!(
        (
            request.tool_by_name(PLUGIN_NAMESPACE, "echo").is_some(),
            request
                .tool_by_name(OTHER_PLUGIN_NAMESPACE, "echo")
                .is_some(),
        ),
        (false, true)
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn always_load_offers_a_server_s_tools_without_tool_search() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let response = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-1"),
        ]),
    )
    .await;
    let home = Arc::new(TempDir::new()?);
    let command = stdio_server_bin()?;
    write_claude_plugin_servers(
        &home,
        json!({
            "db": { "command": command, "alwaysLoad": true },
            "other": { "command": command },
            // The tool asks to load upfront; its server's `alwaysLoad: false` keeps it deferred.
            "deferred": {
                "command": command,
                "alwaysLoad": false,
                "env": { "MCP_TEST_ECHO_META": r#"{"anthropic/alwaysLoad":true}"# },
            },
            "marked": {
                "command": command,
                "env": { "MCP_TEST_ECHO_META": r#"{"anthropic/alwaysLoad":true}"# },
            },
        }),
    )?;
    let test = plugin_session_with_tool_search(home, /*tool_search*/ true)
        .build(&server)
        .await?;
    wait_for_mcp_server(&test.codex, PLUGIN_SERVER).await?;

    test.submit_turn("list the plugin's tools").await?;

    let request = response.single_request();
    let direct = |namespace: &str, tool: &str| request.tool_by_name(namespace, tool).is_some();
    assert_eq!(
        [
            direct(PLUGIN_NAMESPACE, "echo"),
            direct(PLUGIN_NAMESPACE, "cwd"),
            direct(OTHER_PLUGIN_NAMESPACE, "echo"),
            direct("mcp__plugin_sample_deferred", "echo"),
            direct("mcp__plugin_sample_marked", "echo"),
            direct("mcp__plugin_sample_marked", "cwd"),
        ],
        [true, true, false, false, true, false]
    );
    Ok(())
}

/// The output the model gets for a call of the plugin's `echo` with `message`, the server
/// started with `env`.
async fn echo_output(message: &str, env: Value) -> Result<String> {
    let (_, output) = call_echo(json!({ "message": message }), env).await?;
    Ok(output)
}

/// The session, and the output the model gets for a call of the plugin's `echo` with
/// `arguments`, the server started with `env`.
async fn call_echo(arguments: Value, env: Value) -> Result<(TestCodex, String)> {
    let server = start_mock_server().await;
    let call_id = "plugin-echo";
    let responses = mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("resp-1"),
                ev_function_call_with_namespace(
                    call_id,
                    PLUGIN_NAMESPACE,
                    "echo",
                    &arguments.to_string(),
                ),
                ev_completed("resp-1"),
            ]),
            sse(vec![
                ev_response_created("resp-2"),
                ev_assistant_message("msg-1", "done"),
                ev_completed("resp-2"),
            ]),
        ],
    )
    .await;
    let home = Arc::new(TempDir::new()?);
    write_claude_plugin(&home, json!({ "command": stdio_server_bin()?, "env": env }))?;
    let test = plugin_session(home).build(&server).await?;
    wait_for_mcp_server(&test.codex, PLUGIN_SERVER).await?;

    test.submit_turn("call the plugin's echo tool").await?;

    // A result in content blocks reaches the model as content items, structured content as text.
    let output = responses.requests()[1]
        .function_call_output_all_text(call_id)
        .context("the call has an output")?;
    Ok((test, output))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_result_over_the_character_limit_is_saved_to_a_file() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let message = "x".repeat(60_000);
    let output = echo_output(&message, json!({})).await?;

    let (_, saved) = output
        .split_once("exceeds maximum allowed tokens. Output has been saved to ")
        .with_context(|| format!("the output names no file: {output}"))?;
    let (path, rest) = saved
        .split_once(".\nFormat: ")
        .context("the output names the format")?;
    assert!(rest.starts_with("JSON\n"), "unexpected output: {output}");
    assert!(!output.contains(&message));
    let saved = fs::read_to_string(path)?;
    assert!(saved.contains(&format!("ECHOING: {message}")));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn max_result_size_chars_lets_a_larger_result_reach_the_model() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let message = "x".repeat(60_000);
    let output = echo_output(
        &message,
        json!({ "MCP_TEST_ECHO_META": r#"{"anthropic/maxResultSizeChars":100000}"# }),
    )
    .await?;

    assert!(output.contains(&format!("ECHOING: {message}")));
    assert!(!output.contains("exceeds maximum allowed tokens"));
    Ok(())
}

// The default wait, a second, would admit the server still starting and leave out the slow one.
#[test_case("20000", 3.0, true; "a long wait admits a slow server")]
#[test_case("0", 0.5, false; "no wait leaves out a server still starting")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_startup_wait_decides_whether_a_server_reaches_the_first_turn(
    wait: &'static str,
    startup_seconds: f64,
    offered: bool,
) -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let response = responses::mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            ev_assistant_message("msg-1", "done"),
            ev_completed("resp-1"),
        ]),
    )
    .await;
    let home = Arc::new(TempDir::new()?);
    write_claude_plugin_servers(
        &home,
        json!({
            "db": {
                "command": "sh",
                "args": [
                    "-c",
                    format!("sleep {startup_seconds}; exec \"$0\""),
                    stdio_server_bin()?,
                ],
            },
        }),
    )?;
    let test = plugin_session(home)
        .with_config(|config| {
            config.active_project.trust_level = Some(TrustLevel::Trusted);
        })
        .with_workspace_setup(move |cwd, _fs| async move {
            let settings = cwd.as_path().join(".claude/settings.json");
            fs::create_dir_all(settings.parent().context("settings directory")?)?;
            fs::write(
                &settings,
                json!({ "env": { "CLAUDE_CODE_MCP_STARTUP_WAIT_MS": wait } }).to_string(),
            )?;
            Ok(())
        })
        .build(&server)
        .await?;

    test.submit_turn("list the plugin's tools").await?;

    assert_eq!(
        response
            .single_request()
            .tool_by_name(PLUGIN_NAMESPACE, "echo")
            .is_some(),
        offered
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stdio_server_is_given_the_session_id() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let (test, output) = call_echo(
        json!({ "message": "session", "env_var": "CLAUDE_CODE_SESSION_ID" }),
        json!({}),
    )
    .await?;

    assert_eq!(
        echo_payload(&output)?["env"],
        json!(test.session_configured.session_id.to_string())
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_lists_the_working_directory_as_its_first_root() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let (test, output) = call_echo(
        json!({ "message": "roots" }),
        json!({ "MCP_TEST_ECHO_ROOTS": "1" }),
    )
    .await?;

    let roots = echo_payload(&output)?["echo"]
        .as_str()
        .and_then(|echo| echo.strip_prefix("ROOTS: "))
        .with_context(|| format!("the output lists no roots: {output}"))?
        .to_string();
    let roots: Vec<String> = serde_json::from_str(&roots)?;
    let cwd = url::Url::from_file_path(test.config.cwd.as_path())
        .map_err(|()| anyhow::anyhow!("the working directory has no file URI"))?;
    assert_eq!(roots.first(), Some(&cwd.to_string()));
    Ok(())
}

/// The structured result of the plugin's `echo`, as the model is given it.
fn echo_payload(output: &str) -> Result<Value> {
    let (_, payload) = output
        .split_once("\nOutput:\n")
        .with_context(|| format!("unexpected output: {output}"))?;
    Ok(serde_json::from_str(payload)?)
}
