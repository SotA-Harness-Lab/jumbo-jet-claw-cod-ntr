// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Tests of upstream's features with Claude Code's tool set on. Such a test lives in a
//! `claude_tools` module beside the upstream tests it repeats, so that one run can pick
//! them all (`-E 'test(/::claude_tools::/)'`). Claude Code's tools are offered only while
//! `CCN_CLAUDE_COMPAT` is not `0`, so these tests skip themselves in a run that sets it.

/// Whether Claude Code compatibility is on in this process: `CCN_CLAUDE_COMPAT` is not `0`.
pub fn claude_compat_on() -> bool {
    std::env::var_os("CCN_CLAUDE_COMPAT").is_none_or(|value| value != "0")
}

/// Returns from a test of Claude Code's tool set when `CCN_CLAUDE_COMPAT=0`, where the tool
/// set cannot be turned on.
#[macro_export]
macro_rules! skip_if_claude_compat_off {
    () => {{
        if !$crate::claude_tools::claude_compat_on() {
            eprintln!("CCN_CLAUDE_COMPAT=0, skipping a test of Claude Code's tool set.");
            return;
        }
    }};
    ($return_value:expr $(,)?) => {{
        if !$crate::claude_tools::claude_compat_on() {
            eprintln!("CCN_CLAUDE_COMPAT=0, skipping a test of Claude Code's tool set.");
            return $return_value;
        }
    }};
}

/// Offers the model Claude Code's tool set: `[claude] tools = true`, for
/// `TestCodexBuilder::with_config`.
pub fn claude_tools_on(config: &mut codex_core::config::Config) {
    config.mod_config.claude.tools = true;
}

/// A `Bash` call that runs `command`.
pub fn ev_bash_call(call_id: &str, command: &str) -> serde_json::Value {
    ev_bash_call_with_args(call_id, &serde_json::json!({ "command": command }))
}

/// A `Bash` call with the arguments given (`command`, `timeout`, `description`,
/// `run_in_background`, `dangerouslyDisableSandbox`).
pub fn ev_bash_call_with_args(call_id: &str, args: &serde_json::Value) -> serde_json::Value {
    ev_claude_tool_call(call_id, "Bash", args)
}

/// A `Write` call that creates or replaces the file at `file_path`, an absolute path.
pub fn ev_write_call(call_id: &str, file_path: &str, content: &str) -> serde_json::Value {
    let args = serde_json::json!({ "file_path": file_path, "content": content });
    ev_claude_tool_call(call_id, "Write", &args)
}

/// A call of the Claude Code tool `name` with `args`.
pub fn ev_claude_tool_call(
    call_id: &str,
    name: &str,
    args: &serde_json::Value,
) -> serde_json::Value {
    let arguments = serde_json::to_string(args).expect("serialize tool arguments");
    crate::responses::ev_function_call(call_id, name, &arguments)
}

/// Offers the model Claude Code's tool set in a `ccn exec` run on `codex_home`: writes
/// `[claude] tools = true` to its `ccn-config.toml` (`codex_claude_compat::MOD_CONFIG_FILE`),
/// which must not exist yet.
pub fn write_claude_tools_on(codex_home: &std::path::Path) -> std::io::Result<()> {
    std::fs::write(
        codex_home.join("ccn-config.toml"),
        "[claude]\ntools = true\n",
    )
}
