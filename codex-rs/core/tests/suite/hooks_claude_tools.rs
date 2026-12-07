// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::skip_if_no_network;
use pretty_assertions::assert_eq;
use serde_json::json;

#[tokio::test]
async fn agent_plugin_hook_requires_approval_and_writes_to_isolated_data() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mut turns = Vec::new();
    for id in ["before", "after"] {
        turns.push(sse(vec![
            ev_response_created(&format!("call-{id}")),
            ev_function_call(id, "Bash", r#"{"command":"echo ok"}"#),
            ev_completed(&format!("call-{id}")),
        ]));
        turns.push(sse(vec![
            ev_response_created(&format!("done-{id}")),
            ev_assistant_message(&format!("msg-{id}"), "done"),
            ev_completed(&format!("done-{id}")),
        ]));
    }
    let _responses = mount_sse_sequence(&server, turns).await;
    let home = Arc::new(TempDir::new()?);
    let root = home.path().join("plugins/cache/test/sample/local");
    fs::create_dir_all(root.join(".codex-plugin"))?;
    fs::write(
        root.join("plugin.json"),
        serde_json::to_vec(&json!({
            "$schema": codex_utils_plugins::AGENT_PLUGIN_SCHEMA_URI,
            "name": "sample",
            "extensions": {"com.openai": {"hooks": "./.codex-plugin/hooks.json"}},
        }))?,
    )?;
    let python = if cfg!(windows) { "python" } else { "python3" };
    fs::write(
        root.join(".codex-plugin/hooks.json"),
        serde_json::to_vec(&json!({
            "hooks": {"PreToolUse": [{"matcher": "^Bash$", "hooks": [{
                "type": "command",
                "command": format!(r#"{python} -I -S "${{PLUGIN_ROOT}}/record.py""#),
            }]}]},
        }))?,
    )?;
    fs::write(
        root.join("record.py"),
        r#"import json, os, sys
from pathlib import Path
with (Path(os.environ["PLUGIN_DATA"]) / "calls").open("a", encoding="utf-8") as log:
    print(json.load(sys.stdin)["tool_use_id"], file=log)
print("{}")
"#,
    )?;
    fs::write(
        home.path().join("config.toml"),
        "[features]\nplugins = true\nhooks = true\n[plugins.\"sample@test\"]\nenabled = true\n",
    )?;
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_home(Arc::clone(&home))
        .build(&server)
        .await?;
    let hooks = test.codex.list_hooks().hooks;
    assert_eq!(hooks.len(), 1);
    assert_eq!(hooks[0].trust_status, HookTrustStatus::Untrusted);
    let data_root = fs::read_dir(home.path().join("plugins/data/agent-plugins"))?
        .next()
        .context("isolated data directory for hooks-only plugin")??
        .path();
    let log = data_root.join("calls");
    test.submit_turn_with_permission_profile("before approval", PermissionProfile::Disabled)
        .await?;
    assert!(!log.exists(), "the unapproved hook must not run");

    let current = test.codex.config().await;
    let mut approved = (*current).clone();
    trust_hooks(&mut approved, hooks);
    assert_eq!(
        test.codex.refresh_runtime_config(current, approved).await,
        ConfigRefreshOutcome::Published
    );
    test.submit_turn_with_permission_profile("after approval", PermissionProfile::Disabled)
        .await?;
    assert_eq!(
        fs::read_to_string(log)?.lines().collect::<Vec<_>>(),
        vec!["after"]
    );
    Ok(())
}
