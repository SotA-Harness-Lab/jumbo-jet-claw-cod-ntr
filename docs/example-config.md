# Sample configuration

This page has two files you can copy from: a `config.toml` and a `ccn-config.toml`. Both go in
`~/.codex/` (or in the directory that `CODEX_HOME` names). [Configuration](./config.md) explains
every key.

How to read the samples:

- A line without `#` in front shows a default value or a common choice. You can delete any line:
  every key is optional.
- A line that starts with `#` followed by a key is an option you can turn on by removing the `#`.
- Text in angle brackets, such as `<MODEL>`, is a placeholder. Replace it, brackets included, with
  your own value. The samples will not load while a placeholder is still there on an active line.
- Never write an API key or a token into these files. The files only name the environment
  variable that holds the secret.

## `config.toml`

Save as `~/.codex/config.toml`. The same keys work in a profile file
(`~/.codex/<PROFILE_NAME>.config.toml`) and, with a few exceptions, in a project's
`.codex/config.toml`.

```toml
# ---------------------------------------------------------------------------
# Model
# ---------------------------------------------------------------------------

# The model for new sessions. /model changes it inside a session.
# model = "<MODEL>"

# How much the model reasons: none, minimal, low, medium, high, xhigh, max,
# ultra, persistent. A model accepts only some of these.
# model_reasoning_effort = "medium"

# Reasoning effort while in plan mode.
# plan_mode_reasoning_effort = "high"

# Summaries of the reasoning: auto, concise, detailed, none.
# model_reasoning_summary = "auto"

# Length of the answers: low, medium, high.
# model_verbosity = "medium"

# The model that /review uses.
# review_model = "<MODEL>"

# ---------------------------------------------------------------------------
# Approvals and sandbox (see sandbox.md)
# ---------------------------------------------------------------------------

# When jjcn asks before it acts: "on-request" or "never".
approval_policy = "on-request"

# Or decide for each kind of request. true = ask you, false = reject. Put this
# value in place of "on-request" in the line above:
#   { granular = { sandbox_approval = true, rules = true, mcp_elicitations = true, request_permissions = false, skill_approval = false } }

# Who reviews an approval request: "user" or "auto_review".
# approvals_reviewer = "user"
# The model that reviews under "auto_review". Left out: the provider's review model.
# auto_review.model = "<MODEL>"

# What commands can touch: "read-only", "workspace-write", "danger-full-access".
sandbox_mode = "workspace-write"

# false: the model can never start a login shell.
# allow_login_shell = true

# Web search: "cached", "indexed", "live", "disabled".
web_search = "cached"

# ---------------------------------------------------------------------------
# Providers
# ---------------------------------------------------------------------------

# Send the built-in "openai" provider to another address.
# openai_base_url = "<BASE_URL>"

# Use a provider of your own. Define it under [model_providers] below.
# model_provider = "<PROVIDER_ID>"

# The local provider that --oss uses: "ollama" or "lmstudio".
# oss_provider = "ollama"

# Where the login is stored: "file", "keyring", "auto", "ephemeral".
# cli_auth_credentials_store = "file"

# ---------------------------------------------------------------------------
# Instructions and project files (see agents_md.md)
# ---------------------------------------------------------------------------

# Text added to every session.
# developer_instructions = "<YOUR_INSTRUCTIONS>"

# Most bytes of project instructions that are read, all files together.
project_doc_max_bytes = 32768

# Other file names to try in a directory that has no AGENTS.md.
project_doc_fallback_filenames = []

# What marks the root of a project.
project_root_markers = [".git"]

# ---------------------------------------------------------------------------
# Interface and local files
# ---------------------------------------------------------------------------

# A program to run when a turn ends. jjcn adds one JSON argument.
# notify = ["<PROGRAM>", "<ARGUMENT>"]

# How file references become links: vscode, vscode-insiders, windsurf,
# cursor, none.
file_opener = "vscode"

# Hide the model's reasoning.
hide_agent_reasoning = false

# Show raw reasoning when the model sends it.
# show_raw_agent_reasoning = false

# Check for a new version at startup.
# check_for_update_on_startup = true

# Directory for log files.
# log_dir = "<ABSOLUTE_LOG_DIR>"

# ---------------------------------------------------------------------------
# Tables. In TOML, every table must come after the plain keys above.
# ---------------------------------------------------------------------------

# Options for sandbox_mode = "workspace-write".
[sandbox_workspace_write]
network_access = false
writable_roots = []
exclude_tmpdir_env_var = false
exclude_slash_tmp = false

# Environment variables that commands receive.
[shell_environment_policy]
# Start from "all", "core" or "none".
inherit = "all"
# false removes names that contain KEY, SECRET or TOKEN.
ignore_default_excludes = true
# Variables to add.
# set = { "<VARIABLE>" = "<VALUE>" }

# Patterns to remove or to keep. With any "include", only matches are kept.
# [shell_environment_policy.filters]
# "AWS_*" = "exclude"
# "PATH" = "include"

# Prompt history, saved in ~/.codex/history.jsonl.
[history]
# "save-all" or "none".
persistence = "save-all"
# Largest size of the file in bytes.
# max_bytes = 104857600

# The terminal interface.
[tui]
# true, false, or a list: "agent-turn-complete", "approval-requested",
# "plan-mode-prompt", "async-question".
notifications = true
# "auto", "osc9", "osc777", "bel".
notification_method = "auto"
# "unfocused" or "always".
notification_condition = "unfocused"
# "auto", "always", "never". "never" keeps output in the terminal's scrollback.
alternate_screen = "auto"
animations = true
show_tooltips = true
# theme = "<THEME_NAME>"
# vim_mode_default = false
# status_line = ["model-with-reasoning", "current-dir", "thread-name"]
# terminal_title = ["activity", "thread-name", "project-name"]

# Key bindings. One key, a list of keys, or [] to remove a binding.
# [tui.keymap.global]
# open_transcript = "ctrl-t"
#
# [tui.keymap.composer]
# submit = ["enter", "ctrl-m"]

# Feature flags. `jjcn features list` prints all of them.
[features]
# memories = true
# shell_snapshot = false

# A provider of your own. Select it with model_provider above.
# [model_providers.<PROVIDER_ID>]
# name = "<DISPLAY_NAME>"
# base_url = "<BASE_URL>"
# env_key = "<API_KEY_ENV_VAR>"
# request_max_retries = 4
# stream_max_retries = 5
# stream_idle_timeout_ms = 300000

# An MCP server that jjcn starts as a program.
# [mcp_servers.<SERVER_NAME>]
# command = "<COMMAND>"
# args = ["<ARGUMENT>"]
# env = { "<VARIABLE>" = "<VALUE>" }
# startup_timeout_sec = 30
# tool_timeout_sec = 300

# An MCP server reached over HTTP.
# [mcp_servers.<OTHER_SERVER_NAME>]
# url = "<SERVER_URL>"
# bearer_token_env_var = "<TOKEN_ENV_VAR>"
# enabled = true

# A hook: a command run before a tool is used.
# [[hooks.PreToolUse]]
# matcher = "<TOOL_NAME_PATTERN>"
#
# [[hooks.PreToolUse.hooks]]
# type = "command"
# command = "<COMMAND>"
# timeout = 30

# Subagents.
# [agents]
# max_concurrent_threads_per_session = 4
# default_subagent_model = "<MODEL>"

# Usage data sent to OpenAI.
# [analytics]
# enabled = false

# Feedback uploads from /feedback.
# [feedback]
# enabled = false

# OpenTelemetry export.
# [otel]
# environment = "<ENVIRONMENT_NAME>"
# exporter = { otlp-http = { endpoint = "<COLLECTOR_URL>", protocol = "binary" } }
# log_user_prompt = false

# Trust for one project. jjcn writes these tables itself when you answer the
# trust question. "trusted" or "untrusted".
# [projects."<PROJECT_PATH>"]
# trust_level = "trusted"
```

In the sample, `max_concurrent_threads_per_session = 4`, `timeout = 30` and `max_bytes =
104857600` are only examples, not defaults.

## `ccn-config.toml`

Save as `~/.codex/ccn-config.toml`. This file holds the settings that only `jjcn` has. It is a
single file: there is no project or profile version of it.

```toml
[claude]
# true: offer the model Claude Code's tool set in place of Codex's tools.
tools = false

[claude.plugins]
# Claude Code plugins to use even when jjcn finds them incompatible.
# Each entry is "<PLUGIN>@<MARKETPLACE>".
enable = []

# Claude Code's files can name Claude models, which jjcn cannot run. Each line
# here names a Claude model, or part of its name, and the model to use in its
# place.
[hooks.models]
# For a hook handler that names no model:
# default = "<CODEX_MODEL>"
# For every model whose name contains "haiku":
# haiku = "<CODEX_MODEL>"
# For one exact model name:
# "claude-sonnet-4-6" = "<OTHER_CODEX_MODEL>"

[harness]
# How often a response cut off at the output token limit is continued. 0: never.
# output_limit_continuations = 3
# How often a turn that stops with work left is sent back to finish it. 0: never.
# continue_unfinished = 3
# A model reads the last answer to tell whether work was left.
# unfinished_judge = true
# A Bash command past its timeout keeps running in the background.
# background_on_timeout = true
# Command output too long for the model is kept in a file it can read.
# spill_long_output = true
# The Monitor, CronCreate, CronList and CronDelete tools.
# background_tools = true
# Keep what edits replace, so that a rewind can put files back.
# file_checkpoints = true
# Commands that ask to leave the sandbox from the start. []: none.
# unsandboxed_commands = ["sudo", "su", "doas"]

[ui]
# Language of the terminal interface: "en" or "zh-CN".
# Left out: the system's language.
# language = "zh-CN"

[version]
# The Codex version that jjcn reports to the service. Set it only when you
# need one fixed version; jjcn then looks nothing up.
# override = "<CODEX_VERSION>"
# jjcn writes "upstream" itself (the latest official Codex release).
# Do not edit it.
```

Two environment variables are stronger than this file: `CCN_CLAUDE_COMPAT=0` turns off the
`[claude]` keys together with the rest of the Claude Code compatibility, and `CCN_LANGUAGE` is
used in place of `ui.language`. See [Configuration](./config.md#the-forks-own-file-ccn-configtoml)
and [Claude Code compatibility](./claude-compat.md#the-forks-own-settings-ccn-configtoml).
