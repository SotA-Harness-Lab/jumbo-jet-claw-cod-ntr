# Configuration

This page explains how to configure `jjcn`. It covers the settings that `jjcn` shares with Codex
(`config.toml`) and the settings that only `jjcn` has (`ccn-config.toml`). For a file you can copy
from, see [Sample configuration](./example-config.md).

Sections:

- [The files and which one wins](#the-files-and-which-one-wins)
- [Changing a setting for one run](#changing-a-setting-for-one-run)
- [Settings most people change](#settings-most-people-change)
  - [Model and reasoning](#model-and-reasoning)
  - [Approvals and sandbox](#approvals-and-sandbox)
  - [Model providers](#model-providers)
  - [Profiles](#profiles)
  - [MCP servers](#mcp-servers)
  - [Notifications](#notifications)
  - [The terminal interface](#the-terminal-interface)
  - [History](#history)
  - [Environment of the commands that are run](#environment-of-the-commands-that-are-run)
  - [Web search](#web-search)
  - [Features](#features)
  - [Project trust](#project-trust)
  - [AGENTS.md and project instructions](#agentsmd-and-project-instructions)
  - [Hooks](#hooks)
  - [Telemetry and feedback](#telemetry-and-feedback)
- [Reference: keys of `config.toml`](#reference-keys-of-configtoml)
- [The fork's own file: `ccn-config.toml`](#the-forks-own-file-ccn-configtoml)
- [Environment variables](#environment-variables)
- [What is read from Claude Code's files](#what-is-read-from-claude-codes-files)
- [Managed machines](#managed-machines)

## The files and which one wins

`jjcn` keeps its files in one directory, named `CODEX_HOME` in this page. It is `~/.codex` unless
the environment variable `CODEX_HOME` names another directory. `jjcn` uses the same directory and
the same `config.toml` as Codex, so the two programs share their settings.

| File | What it holds |
| --- | --- |
| `~/.codex/config.toml` | Your settings. All keys on this page except the `ccn-config.toml` ones go here. |
| `~/.codex/<PROFILE_NAME>.config.toml` | A profile: a second file of the same keys, used only when you pass `--profile <PROFILE_NAME>`. |
| `<PROJECT>/.codex/config.toml` | Settings for one project. Read only when the project is trusted. |
| `~/.codex/ccn-config.toml` | The settings that only `jjcn` has. See [below](#the-forks-own-file-ccn-configtoml). |
| `/etc/codex/config.toml` | Settings for every user of the machine. |

All files are TOML. A setting can appear in more than one place. The list below gives the order,
strongest first. A value higher in the list replaces the same key lower in the list. Tables are
merged key by key, so a project file that sets `tui.theme` does not remove your other `[tui]`
keys.

1. Legacy managed configuration set by an administrator: macOS managed preferences, then
   `/etc/codex/managed_config.toml`.
2. The command line: dedicated flags such as `--model`, and `-c key=value`. When `--model`,
   `--sandbox`, `--ask-for-approval` or `--search` sets the same setting as `-c`, the flag wins.
   `--model` also wins over a `model` set by the managed configuration of item 1.
3. Project files, `.codex/config.toml`. `jjcn` looks in every directory from the project root down
   to the working directory. The file closest to the working directory wins.
4. The profile file, `~/.codex/<PROFILE_NAME>.config.toml`, when `--profile` is given.
5. Your file, `~/.codex/config.toml`.
6. Configuration that an organization delivers to a signed-in workspace.
7. The system file, `/etc/codex/config.toml`.
8. macOS managed preferences that give defaults.
9. The defaults built into the program.

Separately from this order, an administrator can set limits in a `requirements.toml` file. Limits
do not give values. They restrict which values the files above may choose. See
[Managed machines](#managed-machines).

Notes on project files:

- The project root is the closest parent directory that contains `.git`. Change this with
  `project_root_markers`. An empty list makes the working directory the project root.
- A relative path in a project file is resolved against the `.codex` directory that holds the
  file.
- A project file comes from the repository, so it may not decide where your credentials go or
  which programs run on your machine. These keys are ignored in a project file, with a warning at
  startup: `openai_base_url`, `chatgpt_base_url`, `apps_mcp_product_sku`,
  `responses_api_metadata`, `model_provider`, `model_providers`, `notify`, `profile`, `profiles`,
  `experimental_realtime_webrtc_call_base_url`, `experimental_realtime_ws_base_url`, `otel`. Set
  them in your own `~/.codex/config.toml`. Some keys under `[features]` and
  `[shell_environment_policy]` are ignored in a project file in the same way.

A key that `jjcn` does not know is ignored with a warning. An unknown key under `[tui]` is ignored
without a warning. Pass `--strict-config` to make an unknown key an error instead.

## Changing a setting for one run

Use a dedicated flag when one exists:

| Flag | Same as |
| --- | --- |
| `-m <MODEL>`, `--model <MODEL>` | `model` |
| `-s <MODE>`, `--sandbox <MODE>` | `sandbox_mode` (`read-only`, `workspace-write`, `danger-full-access`) |
| `-a <POLICY>`, `--ask-for-approval <POLICY>` | `approval_policy` (`on-request`, `never`) |
| `-p <PROFILE_NAME>`, `--profile <PROFILE_NAME>` | Adds the profile file. See [Profiles](#profiles). |
| `--search` | `web_search = "live"` |
| `--oss`, `--local-provider <PROVIDER>` | Use a local provider. See [Model providers](#model-providers). |
| `--enable <FEATURE>`, `--disable <FEATURE>` | `features.<FEATURE> = true` or `false` |
| `--no-alt-screen` | `tui.alternate_screen = "never"` |
| `-C <DIR>`, `--cd <DIR>` | The working directory. |
| `--add-dir <DIR>` | One more directory that commands may write to. |

For every other key, use `-c key=value` (or `--config key=value`). You can repeat it.

```shell
jjcn -c model_reasoning_effort=high
jjcn -c sandbox_workspace_write.network_access=true
jjcn -c 'shell_environment_policy.include_only=["PATH","HOME"]'
jjcn exec -c 'model="<MODEL>"' "<PROMPT>"
```

- The key may use dots to reach a nested key, for example `mcp_servers.<SERVER_NAME>.enabled=false`.
- The value is read as TOML. If it is not valid TOML, it is taken as a plain string, so
  `-c model=<MODEL>` works without inner quotes.
- Put quotes around the whole argument when the value has spaces or brackets, so that your shell
  passes it as one word.

## Settings most people change

### Model and reasoning

```toml
model = "<MODEL>"
model_reasoning_effort = "medium"
```

| Key | Values | Notes |
| --- | --- | --- |
| `model` | A model name | The model for new sessions. In a session, `/model` changes it. |
| `model_reasoning_effort` | `none`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max`, `ultra`, `persistent`, or another value the model lists | How much the model reasons. A model accepts only some of these. |
| `plan_mode_reasoning_effort` | The same values | The effort used in plan mode. |
| `model_reasoning_summary` | `auto`, `concise`, `detailed`, `none` | How reasoning is summarized. `none` turns summaries off. |
| `model_verbosity` | `low`, `medium`, `high` | How long the answers are, for models that support it. |
| `review_model` | A model name | The model that `/review` uses. |
| `service_tier` | For example `default`, `priority`, `flex` | The service tier requested for new turns. |
| `model_context_window` | Tokens | The size of the model's context window, in place of the size the program knows. It cannot go above the model's maximum. |
| `model_auto_compact_token_limit` | Tokens | The conversation is compacted when it uses more than this. |

In `jjcn`: when `config.toml` sets no `model_reasoning_effort`, `jjcn` takes the default effort from
`effortLevel` in Claude Code's `settings.json`. See [Claude Code compatibility](./claude-compat.md).

### Approvals and sandbox

Two settings work together. `sandbox_mode` decides what a command can touch. `approval_policy`
decides when `jjcn` stops to ask you. [Sandbox and approvals](./sandbox.md) explains both in
detail.

```toml
approval_policy = "on-request"
sandbox_mode = "workspace-write"

[sandbox_workspace_write]
network_access = false
writable_roots = ["<EXTRA_WRITABLE_DIR>"]
```

`sandbox_mode`:

| Value | Meaning |
| --- | --- |
| `read-only` | Commands can read files. They cannot write files or use the network. |
| `workspace-write` | Commands can also write inside the working directory and the temporary directories. |
| `danger-full-access` | No sandbox. |

When nothing sets `sandbox_mode`, it is `workspace-write` in a directory you have answered the
trust question for, and `read-only` everywhere else.

`[sandbox_workspace_write]` applies only in `workspace-write` mode:

| Key | Default | Meaning |
| --- | --- | --- |
| `writable_roots` | `[]` | More directories that commands may write to. Absolute paths. |
| `network_access` | `false` | Allow commands to use the network. |
| `exclude_tmpdir_env_var` | `false` | Do not make the directory named by `TMPDIR` writable. |
| `exclude_slash_tmp` | `false` | Do not make `/tmp` writable. |

`approval_policy`:

| Value | Meaning |
| --- | --- |
| `on-request` | The default. The model decides when to ask you. |
| `never` | Never ask. A command that fails is reported to the model. |
| `{ granular = { ... } }` | Decide for each kind of request. See below. |

The old value `untrusted` is no longer accepted: `jjcn` stops with an error and asks you to remove
it. The old value `on-failure` is read as `on-request`.

A granular policy has one switch for each kind of request. `true` lets the request reach you;
`false` rejects it without asking.

```toml
approval_policy = { granular = { sandbox_approval = true, rules = true, mcp_elicitations = true, request_permissions = false, skill_approval = false } }
```

`sandbox_approval`, `rules` and `mcp_elicitations` are required. `request_permissions` and
`skill_approval` are `false` when left out.

Related keys:

- `approvals_reviewer`: who reviews an approval request. `user` (the default) asks you.
  `auto_review` sends the request to an automatic reviewer first. The flag `--approve-for-me`
  sets `approvals_reviewer = "auto_review"`, `approval_policy = "on-request"` and
  `sandbox_mode = "workspace-write"` for one run. `[auto_review]` holds the reviewer's options.
- `allow_login_shell`: `true` by default. Set it to `false` so that the model can never start a
  login shell.
- `default_permissions` and `[permissions.<PROFILE_NAME>]`: named permission profiles, a newer
  way to describe file and network access together. The built-in names are `:read-only`,
  `:workspace` and `:danger-full-access`. A configuration that has a `[permissions]` table and
  no `sandbox_mode` must also set `default_permissions`. Use either `sandbox_mode` or
  `default_permissions`, not both.
- Rules that allow, ask for or forbid single commands are in
  [Execution policy](./execpolicy.md).

In `jjcn`: the `permissions` rules of Claude Code's settings files are also applied, by the
tools themselves before each call. See [Claude Code compatibility](./claude-compat.md).

### Model providers

A provider tells `jjcn` where to send requests and how to sign them. These provider names are
built in: `openai` (the default), `ollama`, `lmstudio`, `amazon-bedrock`, `amazon-bedrock-runtime`
and `gcp`.

To send the built-in `openai` provider to another address, such as a proxy, one key is enough:

```toml
openai_base_url = "<BASE_URL>"
```

To add a provider of your own, give it a name that is not built in, then select it:

```toml
model = "<MODEL>"
model_provider = "<PROVIDER_ID>"

[model_providers.<PROVIDER_ID>]
name = "<DISPLAY_NAME>"
base_url = "<BASE_URL>"
env_key = "<API_KEY_ENV_VAR>"
```

`env_key` is the name of an environment variable that holds the API key. Keep the key itself out
of the file.

| Key in `[model_providers.<PROVIDER_ID>]` | Default | Meaning |
| --- | --- | --- |
| `name` | none | Display name. Required for a provider of your own. |
| `base_url` | none | Base address of the provider's API. |
| `wire_api` | `responses` | The protocol. `responses` is the only value. |
| `env_key` | none | Environment variable with the API key. |
| `env_key_instructions` | none | Text shown when that variable is missing. |
| `requires_openai_auth` | `false` | `true` makes the provider use your OpenAI or ChatGPT login. |
| `http_headers` | none | Extra headers, as name and value. |
| `env_http_headers` | none | Extra headers, as name and the environment variable that holds the value. A header is left out when its variable is empty. |
| `query_params` | none | Query parameters added to the address. |
| `request_max_retries` | `4` | How often a failed request is tried again. At most `100`. |
| `stream_max_retries` | `5` | How often a dropped stream is connected again. At most `100`. |
| `stream_idle_timeout_ms` | `300000` | A stream with no activity for this long counts as lost. |
| `websocket_connect_timeout_ms` | `15000` | How long a websocket connection attempt may take. |
| `supports_websockets` | `false` | The provider supports the websocket transport. |
| `[model_providers.<PROVIDER_ID>.auth]` | none | A command that prints a bearer token. Keys: `command`, `args`, `cwd`, `timeout_ms` (default `5000`), `refresh_interval_ms` (default `300000`; `0` runs the command again only after a rejected request). |

Rules for the built-in names:

- `openai`, `ollama` and `lmstudio` cannot be defined again. The one exception is
  `model_catalog_url` under `[model_providers.openai]`.
- `amazon-bedrock`, `amazon-bedrock-runtime` and `gcp` accept a table that changes single keys.
  `[model_providers.amazon-bedrock.aws]` takes `profile` and `region`. `[model_providers.gcp]`
  takes `project_id`, `location` and `credential_file` (an absolute path).

Local models: `jjcn --oss` uses a local provider. Choose it with `--local-provider <PROVIDER>` or
keep a default in the file. The values are `ollama` and `lmstudio`.

```toml
oss_provider = "ollama"
```

How to sign in, and where credentials are stored (`cli_auth_credentials_store`), is in
[Authentication](./authentication.md).

In `jjcn`: `jjcn` runs the models of the provider you configure here. A Claude model named in Claude
Code's files (by a hook, a subagent or a skill) is mapped to one of your models by
`[hooks.models]` in [`ccn-config.toml`](#the-forks-own-file-ccn-configtoml).

### Profiles

A profile is a second settings file with the same keys as `config.toml`. It is used only when you
ask for it, and it only needs the keys that differ from your main file.

```toml
# ~/.codex/<PROFILE_NAME>.config.toml
model = "<MODEL>"
model_reasoning_effort = "high"
approval_policy = "never"
```

```shell
jjcn --profile <PROFILE_NAME>
jjcn exec --profile <PROFILE_NAME> "<PROMPT>"
```

- A profile name may contain only ASCII letters, digits, `-` and `_`.
- Write the keys at the top level of the profile file. Do not put them under
  `[profiles.<PROFILE_NAME>]`.
- The profile is stronger than `config.toml` and weaker than project files and the command line.
- The older form is gone. `profile = "<PROFILE_NAME>"` in `config.toml` stops the program with an
  error, and so does `--profile <PROFILE_NAME>` while `config.toml` still has a
  `[profiles.<PROFILE_NAME>]` table. Move those keys into the profile file and delete the old
  lines.

### MCP servers

Each MCP server is one table, `[mcp_servers.<SERVER_NAME>]`. A server is either a program that
`jjcn` starts, or an address that `jjcn` connects to.

```toml
# A program started by jjcn
[mcp_servers.<SERVER_NAME>]
command = "<COMMAND>"
args = ["<ARGUMENT>"]
env = { "<VARIABLE>" = "<VALUE>" }

# A server reached over HTTP
[mcp_servers.<OTHER_SERVER_NAME>]
url = "<SERVER_URL>"
bearer_token_env_var = "<TOKEN_ENV_VAR>"
```

You can also manage servers from the command line. These commands edit `config.toml` for you:

```shell
jjcn mcp add <SERVER_NAME> --env <VARIABLE>=<VALUE> -- <COMMAND> <ARGUMENT>
jjcn mcp add <SERVER_NAME> --url <SERVER_URL> --bearer-token-env-var <TOKEN_ENV_VAR>
jjcn mcp list
jjcn mcp get <SERVER_NAME>
jjcn mcp remove <SERVER_NAME>
jjcn mcp login <SERVER_NAME>
jjcn mcp logout <SERVER_NAME>
```

| Key in `[mcp_servers.<SERVER_NAME>]` | Default | Meaning |
| --- | --- | --- |
| `command` | none | Program to start. Required for a started server. |
| `args` | `[]` | Its arguments. |
| `env` | none | Variables to set for the program. |
| `env_vars` | `[]` | Names of variables to pass on from `jjcn`'s own environment. |
| `cwd` | none | Working directory of the program. |
| `url` | none | Address. Required for an HTTP server. |
| `bearer_token_env_var` | none | Environment variable whose value is sent as `Authorization: Bearer`. |
| `http_headers` | none | Extra headers, as name and value. |
| `env_http_headers` | none | Extra headers, as name and the environment variable that holds the value. |
| `enabled` | `true` | `false` keeps the entry but does not start the server. |
| `required` | `false` | `true` makes `jjcn exec` stop with an error when the server does not start. |
| `startup_timeout_sec` | `30` | How long the server may take to start and list its tools. |
| `tool_timeout_sec` | `300` | How long one tool call may take. |
| `enabled_tools` | all | Only these tools are offered to the model. |
| `disabled_tools` | none | These tools are removed, after `enabled_tools` is applied. |
| `default_tools_approval_mode` | none | Approval for the server's tools: `auto`, `prompt`, `writes`, `approve`. |
| `[mcp_servers.<SERVER_NAME>.tools.<TOOL_NAME>]` | none | Settings for one tool: `approval_mode`, `output_token_limit`. |
| `scopes`, `oauth`, `oauth_resource`, `auth` | none | OAuth login options for an HTTP server. |

Top-level keys for all servers: `mcp_oauth_credentials_store` (`auto`, `file`, `keyring`; default
`auto`), `mcp_oauth_callback_port`, `mcp_oauth_callback_url`, and
`mcp_optional_startup_grace_ms` (default `1000`).

In `jjcn`: servers from Claude Code's `~/.claude.json` and approved servers of a project's
`.mcp.json` are started too, beside the ones in `config.toml`. See
[Claude Code compatibility](./claude-compat.md).

### Notifications

There are two separate mechanisms.

**`notify`** runs a program of yours each time a turn ends. `jjcn` adds one argument to the
command: a JSON object.

```toml
notify = ["<PROGRAM>", "<ARGUMENT>"]
```

The JSON object has these fields: `type` (always `agent-turn-complete`), `thread-id`, `turn-id`,
`cwd`, `client` (when known), `input-messages` (a list) and `last-assistant-message`.

**`tui.notifications`** are notifications that the terminal interface sends through your
terminal.

```toml
[tui]
notifications = true
notification_method = "auto"
notification_condition = "unfocused"
```

| Key | Default | Values |
| --- | --- | --- |
| `tui.notifications` | `true` | `true`, `false`, or a list of the kinds you want: `agent-turn-complete`, `approval-requested`, `plan-mode-prompt`, `async-question`. |
| `tui.notification_method` | `auto` | `auto`, `osc9`, `osc777`, `bel`. |
| `tui.notification_condition` | `unfocused` | `unfocused` notifies only while the terminal is not in focus. `always` notifies every time. |

### The terminal interface

The `[tui]` table holds the options of the interactive interface. The most used ones:

| Key | Default | Meaning |
| --- | --- | --- |
| `tui.theme` | not set | Name of the syntax highlighting theme. `/theme` in a session chooses one. |
| `tui.alternate_screen` | `auto` | `auto`, `always` or `never`. `never` keeps the output in your terminal's scrollback. |
| `tui.animations` | `true` | Animations: welcome screen, shimmer, spinners. `[tui.effects]` turns single effects off. |
| `tui.show_tooltips` | `true` | Tips on the welcome screen. |
| `tui.status_line` | not set | Ordered list of the items in the status line. When not set: `model-with-reasoning`, `current-dir`, `thread-name`. |
| `tui.terminal_title` | not set | Ordered list of the items in the terminal title. When not set: `activity`, `thread-name`, `project-name`. |
| `tui.vim_mode_default` | `false` | Start the input box in Vim mode. |
| `tui.mouse_scroll_speed` | `1.0` | Multiplier for the mouse wheel. |
| `tui.copy_on_select` | `auto` | `auto`, `always`, `never`: copy text when you release the mouse button. |
| `tui.raw_output_mode` | `false` | Start in a plain mode that is easy to copy from. |
| `tui.auto_recap` | `true` | Write a short recap while the terminal is not in focus. |
| `tui.resume_cwd` | not set | `current` or `session`: the working directory for a resumed session. When not set, `jjcn` asks if the two differ. |
| `[tui.keymap.<CONTEXT>]` | built-in keys | Key bindings. See below. |
| `[tui.rendering]` | all `true` | `lists`, `math`, `mermaid`, `tables`: rich rendering of these. |

Key bindings: each action takes one key (`"ctrl-t"`), a list of keys, or an empty list to remove
the binding. The contexts are `global`, `chat`, `composer`, `editor`, `list`, `pager`,
`approval`, `agents`, `vim_normal`, `vim_operator`, `vim_search` and `vim_text_object`. A binding
in a context is stronger than the same action in `global`.

```toml
[tui.keymap.global]
open_transcript = "ctrl-t"

[tui.keymap.composer]
submit = ["enter", "ctrl-m"]
```

The full list of `[tui]` keys and of the actions that can be bound is in the schema file,
`codex-rs/core/config.schema.json` in the repository (definitions `Tui` and `TuiKeymap`).

Other display keys are at the top level: `file_opener` (default `vscode`; also `vscode-insiders`,
`windsurf`, `cursor`, `none`) decides how file references in answers become links.
`hide_agent_reasoning` (default `false`) hides the model's reasoning.
`show_raw_agent_reasoning` (default `false`) shows raw reasoning when the model sends it.

In `jjcn`: the language of the interface is not a `[tui]` key. It is `ui.language` in
[`ccn-config.toml`](#the-forks-own-file-ccn-configtoml).

### History

`jjcn` saves the prompts you type to `~/.codex/history.jsonl`.

```toml
[history]
persistence = "save-all"
max_bytes = 104857600
```

| Key | Default | Meaning |
| --- | --- | --- |
| `history.persistence` | `save-all` | `save-all` writes every entry. `none` writes nothing. |
| `history.max_bytes` | no limit | Largest size of the file in bytes. The oldest entries are removed when it grows past this. |

### Environment of the commands that are run

`[shell_environment_policy]` decides which environment variables a command started by the model
receives.

```toml
[shell_environment_policy]
inherit = "core"
ignore_default_excludes = false
set = { "<VARIABLE>" = "<VALUE>" }

[shell_environment_policy.filters]
"AWS_*" = "exclude"
```

| Key | Default | Meaning |
| --- | --- | --- |
| `inherit` | `all` | Where to start: `all` (everything `jjcn` has), `core` (a small set such as `HOME`, `LOGNAME`, `PATH`, `SHELL`, `USER`), or `none`. |
| `ignore_default_excludes` | `true` | `false` removes every variable whose name contains `KEY`, `SECRET` or `TOKEN`. |
| `filters` | none | A table of patterns, each with `"exclude"` or `"include"`. |
| `set` | none | Variables to add, with their values. |
| `exclude`, `include_only` | none | The older form of `filters`: two lists of patterns. |

Patterns use `*` and `?`, and letter case does not matter. The steps run in this order:

1. Start from `inherit`.
2. If `ignore_default_excludes` is `false`, remove the names with `KEY`, `SECRET` or `TOKEN`.
3. Remove what matches an `exclude` pattern.
4. Add the `set` values.
5. If there is any `include` pattern, keep only what matches one.

Do not use `filters` together with `exclude` or `include_only` in the same file. That is an error.

In `jjcn`: variables in `env` of Claude Code's settings files are also added to the environment of
commands. See [Claude Code compatibility](./claude-compat.md).

### Web search

```toml
web_search = "cached"
```

| Value | Meaning |
| --- | --- |
| `cached` | The default. Results come from a search index kept by the provider. |
| `indexed` | Results are fetched from the web, but only from pages that are in the search index. |
| `live` | Results are fetched from the web. `--search` selects this for one run. |
| `disabled` | The model has no web search tool. |

When the sandbox is off (`danger-full-access`) and you have not chosen `disabled` or `indexed`,
live search is used if the provider allows it. `[tools.web_search]` narrows the search with
`allowed_domains`, `context_size` (`low`, `medium`, `high`) and `location`.

### Features

`[features]` turns optional parts of the program on and off. Leave a key out to keep its default.

```toml
[features]
memories = true
shell_snapshot = false
```

```shell
jjcn features list
jjcn features enable <FEATURE>
jjcn features disable <FEATURE>
jjcn --enable <FEATURE> --disable <OTHER_FEATURE>
```

`jjcn features list` prints every feature with its stage and its current state; it is the complete
list. `enable` and `disable` write to `config.toml`. The flags `--enable` and `--disable` apply to
one run. Features you are likely to meet:

| Key | Default | Stage | Meaning |
| --- | --- | --- | --- |
| `shell_tool` | `true` | stable | The model can run commands. |
| `unified_exec` | `true` | stable | Commands run in sessions that can be continued. |
| `shell_snapshot` | `true` | stable | Take a snapshot of your shell's environment to start commands faster. |
| `view_image` | `true` | stable | The model can look at image files. |
| `hooks` | `true` | stable | Run lifecycle hooks. See [Hooks](#hooks). |
| `plugins` | `true` | stable | Load plugins. |
| `apps` | `true` | stable | App (connector) integrations. |
| `goals` | `true` | stable | Goals that persist, with automatic continuation. |
| `fast_mode` | `true` | stable | Offer the fast service tier. |
| `memories` | `false` | stable | Memories kept between sessions. Options are in `[memories]`. |
| `multi_agent` | `true` | deprecated | Tools for starting subagents. |
| `multi_agent_v2` | `false` | stable | The newer subagent tools. |
| `network_proxy` | `false` | experimental | Send the network traffic of commands through a filtering proxy. |
| `web_search_request`, `web_search_cached` | `false` | deprecated | Old switches. Use the top-level `web_search` key. |

Features in the "under development" stage print a warning when you turn them on. Set
`suppress_unstable_features_warning = true` to silence it. The schema file,
`codex-rs/core/config.schema.json`, lists every accepted key under `features`.

In `jjcn`: Claude Code's tool set is not a feature flag. The model always has it. See
[Claude tool set](./claude-compat.md#claude-tool-set).

### Project trust

The first time you start `jjcn` in a project, it asks whether you trust the project. The answer is
saved in your `config.toml`:

```toml
[projects."<PROJECT_PATH>"]
trust_level = "trusted"
```

`trust_level` is `trusted` or `untrusted`.

- In a trusted project, `jjcn` reads the project's `.codex/` directory: its `config.toml`, its
  hooks and its command rules.
- In an untrusted project, none of the project's `.codex/` files are read, and commands need your
  approval unless a rule allows them. Your own files and the system files are still read.

In `jjcn`: trust also decides which of a project's Claude Code files are used. See
[Claude Code compatibility](./claude-compat.md).

### AGENTS.md and project instructions

How instruction files are found and combined is explained in [AGENTS.md](./agents_md.md). Three
keys in `config.toml` change it:

| Key | Default | Meaning |
| --- | --- | --- |
| `project_doc_max_bytes` | `32768` | The most bytes of project instructions that are read, all files together. |
| `project_doc_fallback_filenames` | `[]` | Other file names to look for in a directory that has no `AGENTS.md`. |
| `project_root_markers` | `[".git"]` | Files or directories that mark the project root. |

Related: `developer_instructions` adds a message of your own to every session. Skills have their
own page, [Skills](./skills.md), and their own table, `[skills]`.

In `jjcn`: `CLAUDE.md` files and Claude Code's rule files are read as well, after the `AGENTS.md`
files. See [Claude Code compatibility](./claude-compat.md).

### Hooks

A hook is a command that `jjcn` runs at a fixed point of a session, for example before a tool is
used. Hooks can be written in two places beside each settings file:

- a `hooks.json` file in the same directory as the `config.toml` (`~/.codex/hooks.json`,
  `<PROJECT>/.codex/hooks.json`);
- a `[hooks]` table inside the `config.toml` itself.

Use one of the two forms in a directory. If both are present, both are loaded and a warning is
printed. Hooks of a project are loaded only when the project is trusted.

```toml
[[hooks.PreToolUse]]
matcher = "<TOOL_NAME_PATTERN>"

[[hooks.PreToolUse.hooks]]
type = "command"
command = "<COMMAND>"
timeout = 30
statusMessage = "<TEXT_SHOWN_WHILE_IT_RUNS>"
```

The events are `SessionStart`, `SessionEnd`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`,
`PermissionRequest`, `PreModelRequest`, `PostModelRequest`, `PreCompact`, `PostCompact`, `Stop`,
`SubagentStart`, `SubagentStop` and `Interrupt`. Each event holds a list of groups. A group has an
optional `matcher` and a list `hooks` of handlers. A `command` handler has `command`, `timeout`
(seconds, default `600`; for `SessionEnd` and `Interrupt` the default is `1` and the most is `3`),
`async` (default `false`) and `statusMessage`.

`[hooks.state]` is written by the program. It records which hooks you turned off and which you
trusted. The feature flag `features.hooks` (default `true`) turns all hooks off when `false`.

Admins can set top-level `allow_managed_hooks_only = true` in `requirements.toml` to ignore user,
project, and session hook configs while still allowing managed hooks from requirements and managed
config layers. This setting is only supported in `requirements.toml`; putting it in `config.toml`
does not enable managed-hooks-only mode.

In `jjcn`: the `hooks` of Claude Code's settings files (`~/.claude/settings.json`, a project's
`.claude/settings.json` and `.claude/settings.local.json`) run beside the hooks above. Claude Code
has hook types and events that Codex does not; [Claude Code compatibility](./claude-compat.md)
says how each is treated.

### Telemetry and feedback

| Key | Default | Meaning |
| --- | --- | --- |
| `check_for_update_on_startup` | `true` | `false` stops the check for a new version at startup. |
| `[otel]` | no export | Export of logs, traces and metrics with OpenTelemetry. |

jjcn sends no usage data, metrics or feedback to OpenAI, and has no setting that turns such
sending on. `/feedback` writes an issue report for jjcn's repository into `$CODEX_HOME/feedback/` on
this computer and sends nothing; it has no setting. Logs, traces and metrics leave the machine only
through an exporter you configure under `[otel]`.

```toml
[otel]
environment = "<ENVIRONMENT_NAME>"
exporter = { otlp-http = { endpoint = "<COLLECTOR_URL>", protocol = "binary" } }
log_user_prompt = false
```

`otel.exporter`, `otel.trace_exporter` and `otel.metrics_exporter` each take `"none"`, an
`otlp-http` table (`endpoint` and `protocol` required; `headers` and `tls` optional) or an
`otlp-grpc` table (`endpoint` required); each is `"none"` when not set. `otel.environment` is `dev`
when not set. The remaining `[otel]` keys are in the reference below.

`config.toml` is shared with Codex, which has settings jjcn does not: an `[analytics]` table and a
`[feedback]` table, at the top level or in a profile, and `otel.metrics_exporter = "statsig"` are
accepted and have no effect.

## Reference: keys of `config.toml`

This reference lists every top-level key that `jjcn` accepts in `config.toml`. It follows the
code: the type definitions in `codex-rs/config/src/config_toml.rs` and the schema generated from
them, `codex-rs/core/config.schema.json`. For a table with many keys, the reference describes the
table and its main keys; the schema file has all of them.

"Not set" in the Default column means the key has no fixed default: the program decides from the
model, the provider or the platform.

### Model

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `model` | string | not set | Model for new sessions. |
| `review_model` | string | not set | Model used by `/review`. |
| `model_provider` | string | `openai` | Name of the provider, built in or from `model_providers`. |
| `model_providers` | table | `{}` | Providers of your own. See [Model providers](#model-providers). |
| `openai_base_url` | string | not set | Base address for the built-in `openai` provider. |
| `oss_provider` | string | not set | Local provider used with `--oss`: `ollama` or `lmstudio`. |
| `model_reasoning_effort` | string | not set | Reasoning effort. See [Model and reasoning](#model-and-reasoning). |
| `plan_mode_reasoning_effort` | string | not set | Reasoning effort in plan mode. |
| `model_reasoning_summary` | string | not set | `auto`, `concise`, `detailed`, `none`. |
| `model_verbosity` | string | not set | `low`, `medium`, `high`. |
| `service_tier` | string | not set | Service tier requested for new turns, for example `default`, `priority`, `flex`. The old value `fast` still works. |
| `model_context_window` | integer | not set | Size of the context window in tokens. |
| `model_auto_compact_token_limit` | integer | not set | Token use above which the conversation is compacted. |
| `model_auto_compact_token_limit_scope` | string | not set | What counts toward that limit: `total` (the whole context) or `body_after_prefix` (only what came after the part carried over). |
| `model_post_turn_compact_threshold_percent` | integer 0 to 100 | not set | Percent of the usable context window that triggers compaction after a final answer. `0` or not set turns this off. |
| `model_catalog_json` | absolute path | not set | A JSON model catalog, read at startup only. |
| `model_instructions_file` | absolute path | not set | A file that replaces the built-in instructions for the model. This usually makes the model work worse; to change a part of them, [replace a section](./prompt-sections.md). |
| `tool_output_token_limit` | integer | not set | Token budget for the output of one tool call kept in the conversation. |
| `compact_prompt` | string | not set | The prompt used to compact the conversation. |
| `experimental_compact_prompt_file` | absolute path | not set | The same prompt, read from a file. |
| `personality` | string | not set | `none` leaves out the personality part of the built-in instructions. `friendly` and `pragmatic` are deprecated and select nothing. |
| `daybreak` | boolean | not set | Default Daybreak preference for new sessions and `jjcn exec` turns. |
| `responses.process_mode` | string | `streaming` | When items of an answer are handled: `streaming` (as they arrive) or `after_complete_response`. |
| `responses_api_metadata` | table of strings | not set | Metadata attached to every request to the provider. |

### Approvals, sandbox and commands

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `approval_policy` | string or table | `on-request` | `on-request`, `never`, or `{ granular = { ... } }`. |
| `approvals_reviewer` | string | `user` | `user`, `auto_review`. `guardian_subagent` is also accepted. |
| `auto_review` | table | not set | Options of the automatic reviewer: `model` (the model that reviews; the provider's review model when left out), `policy` (extra instructions), `timeout_ms` (default `90000`; `0` waits without a limit), `circuit_break_action` (`default` or `strict`), `conversation_history_max_output_tokens` (default `4000`). |
| `sandbox_mode` | string | see [Approvals and sandbox](#approvals-and-sandbox) | `read-only`, `workspace-write`, `danger-full-access`. |
| `sandbox_workspace_write` | table | all defaults | `writable_roots`, `network_access`, `exclude_tmpdir_env_var`, `exclude_slash_tmp`. |
| `default_permissions` | string | not set | Name of the permission profile to use. A name that starts with `:` is built in (`:read-only`, `:workspace`, `:danger-full-access`); other names come from `[permissions]`. |
| `permissions` | table | not set | Permission profiles of your own, one table for each name, with `description`, `extends`, `filesystem`, `network` and `workspace_roots`. Schema definition: `PermissionProfileToml`. |
| `allow_login_shell` | boolean | `true` | Whether the model may ask for a login shell. With `false`, a request for one is rejected. |
| `allow_symlinked_codex_home` | boolean | `false` | macOS only. Lets writable sandbox directories inside `CODEX_HOME` follow symbolic links. Read from your own `config.toml` only. |
| `shell_environment_policy` | table | see [above](#environment-of-the-commands-that-are-run) | Environment of the commands that are run. |
| `background_terminal_max_timeout` | integer (ms) | `300000` | Longest time the model may wait for output of a background terminal in one step. |
| `web_search` | string | `cached` | `disabled`, `cached`, `indexed`, `live`. |
| `tools` | table | not set | `web_search` (`allowed_domains`, `context_size`, `location`), `update_plan.enabled`, `experimental_request_user_input.enabled`, `client_search_provider`. |
| `tool_suggest` | table | not set | Tools that may be suggested for installation: `discoverables`, `disabled_tools`. |
| `experimental_use_unified_exec_tool` | boolean | not set | Old switch for the feature `unified_exec`. Use `[features]`. |

### Instructions and project files

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `instructions` | string | not set | System instructions. |
| `developer_instructions` | string | not set | Text added to every session as a developer message. |
| `project_doc_max_bytes` | integer | `32768` | Most bytes of project instructions read, all files together. |
| `project_doc_fallback_filenames` | list of strings | `[]` | File names to try where `AGENTS.md` is missing. |
| `project_root_markers` | list of strings | `[".git"]` | Names that mark the project root. `[]` makes the working directory the root. |
| `projects` | table | not set | Trust for each project: `[projects."<PROJECT_PATH>"]` with `trust_level` = `trusted` or `untrusted`. |
| `include_permissions_instructions` | boolean | `true` | Tell the model about the current permissions. |
| `include_apps_instructions` | boolean | `true` | Tell the model about apps. |
| `include_collaboration_mode_instructions` | boolean | `true` | Tell the model about the collaboration mode. |
| `include_environment_context` | boolean | `true` | Tell the model about the environment (working directory, shell). |
| `include_environment_context_time` | boolean | `true` | Include the date and time zone in that. |
| `skills` | table | not set | `include_instructions`, `max_context_tokens`, `bundled.enabled` (default `true`), and `[[skills.config]]` entries that turn one skill on or off by `name` or `path`. See [Skills](./skills.md). |
| `hooks` | table | not set | Hooks written in the file. See [Hooks](#hooks). |

### MCP, plugins and agents

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `mcp_servers` | table | `{}` | MCP servers. See [MCP servers](#mcp-servers). |
| `mcp_oauth_credentials_store` | string | `auto` | Where MCP OAuth credentials are kept: `auto` (the keyring when there is one, else a file), `file` (`CODEX_HOME/.credentials.json`), `keyring`. |
| `mcp_oauth_callback_port` | integer | a free port | Fixed port for the local server that receives the OAuth callback. |
| `mcp_oauth_callback_url` | string | not set | Redirect address used in the OAuth request, in place of the local one. |
| `mcp_optional_startup_grace_ms` | integer | `1000` | How long startup waits for servers that are not `required`. `0` waits for each server's own `startup_timeout_sec`. |
| `mcp_enterprise_managed_auth` | table | not set | An organization's identity provider for MCP servers. |
| `plugins` | table | `{}` | `[plugins._default]` with `enabled` (default `true`), and `[plugins."<PLUGIN>@<MARKETPLACE>"]` for one plugin. |
| `marketplaces` | table | `{}` | Plugin marketplaces, one table for each name: `source`, `source_type`, `ref`, `sparse_paths`, `auto_update` (default `false`). The program writes `last_updated` and `last_revision`. |
| `apps` | table | not set | App (connector) settings: `[apps._default]` and one table for each app, with `enabled` and approval options. |
| `agents` | table | not set | Subagents: `enabled` (default `true`), `max_concurrent_threads_per_session` (also read as `max_threads`), `max_depth`, `default_subagent_model`, `default_subagent_reasoning_effort`, `interrupt_message` (default `true`). A role is `[agents.<ROLE_NAME>]` with `description`, `config_file` and `nickname_candidates`. |
| `goals` | table | not set | `max_goal_token_budget`: the largest token budget of a goal. |
| `memories` | table | not set | Options of the `memories` feature, such as `generate_memories`, `use_memories`, `max_rollout_age_days`, `extract_model`, `consolidation_model`. Schema definition: `MemoriesToml`. |
| `code_mode` | table | not set | `heartbeat_interval_s` (default `0`, off). |

### Interface and local files

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `tui` | table | see [The terminal interface](#the-terminal-interface) | Options of the terminal interface. |
| `notify` | list of strings | not set | Program run when a turn ends. See [Notifications](#notifications). |
| `file_opener` | string | `vscode` | `vscode`, `vscode-insiders`, `windsurf`, `cursor`, `none`. |
| `hide_agent_reasoning` | boolean | `false` | Hide the model's reasoning. |
| `show_raw_agent_reasoning` | boolean | `false` | Show raw reasoning when the model sends it. |
| `disable_paste_burst` | boolean | `false` | Old place of `tui.disable_paste_burst`. |
| `history` | table | `persistence = "save-all"` | See [History](#history). |
| `log_dir` | absolute path | `CODEX_HOME/log` | Directory for log files. Setting it also turns on the plain text log of the interface in that directory. |
| `sqlite_home` | absolute path | `CODEX_SQLITE_HOME`, else `CODEX_HOME` | Directory of the SQLite state database. |
| `rollout_trace` | table | not set | Size limits of a recorded trace: `max_payload_bytes` (default 64 MiB), `max_bytes` (default 256 MiB). |
| `thread_unload_delay_secs` | integer | `60` | How long the background server keeps an unused session loaded. `0` unloads at once. |
| `notice` | table | not set | Written by the program: which one-time notices you have seen. |
| `suppress_unstable_features_warning` | boolean | not set | Hide the warning about features under development. |
| `check_for_update_on_startup` | boolean | `true` | Check for a new version at startup. |
| `features` | table | see [Features](#features) | Feature flags. |
| `profile`, `profiles` | string, table | not set | The old profile form. `profile` is an error; see [Profiles](#profiles). |

### Sign-in and service addresses

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `cli_auth_credentials_store` | string | `file` | Where the login is kept: `file` (`CODEX_HOME/auth.json`), `keyring`, `auto` (the keyring when there is one, else the file), `ephemeral` (memory only). See [Authentication](./authentication.md). |
| `forced_login_method` | string | not set | Allow only one way to sign in: `chatgpt` or `api`. |
| `forced_chatgpt_workspace_id` | string or list of strings | not set | Allow ChatGPT login only for these workspaces. Several ids must be a list, not one string with commas. |
| `chatgpt_base_url` | string | `https://chatgpt.com/backend-api/` | Base address for requests to ChatGPT. |
| `apps_mcp_product_sku` | string | not set | Product identifier sent with app requests. |

### Telemetry

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `analytics` | table | not set | Accepted for a `config.toml` shared with Codex; has no effect. |
| `feedback` | table | not set | Accepted for a `config.toml` shared with Codex; has no effect. |
| `otel` | table | no export | `environment` (default `dev`), `exporter`, `trace_exporter`, `metrics_exporter` (default `none`), `log_user_prompt`, `log_agent_responses` (default `false`), `log_guardian_assessments` (default `false`), `log_sse_deltas` (default `true`), `tool_result.max_bytes` (default `2048`), `headers_helper`, `headers_helper_refresh_interval_ms` (default 29 minutes), `span_attributes`, `tracestate`. |

### Kept for other clients, experimental, or without effect

`jjcn` shares `config.toml` with other Codex clients, so it accepts keys that it does not use
itself. You normally leave these alone.

| Key | Meaning |
| --- | --- |
| `windows` | Windows sandbox options. `jjcn` is built for macOS and Linux only. |
| `desktop` | Settings of the desktop app, stored in the same file. |
| `browser_use`, `computer_use` | Browser and computer control settings of other clients. |
| `audio`, `realtime` | Devices and session type for realtime voice. |
| `experimental_realtime_ws_base_url`, `experimental_realtime_webrtc_call_base_url`, `experimental_realtime_ws_model`, `experimental_realtime_ws_backend_prompt`, `experimental_realtime_ws_startup_context`, `experimental_realtime_start_instructions` | Experimental realtime voice settings. Do not use. |
| `experimental_thread_store` | Experimental choice of where sessions are stored. Do not use. |
| `orchestrator`, `cloud` | Switches for cloud features (`skills.enabled`, `mcp.enabled`). |
| `ghost_snapshot` | Old settings. Read so that old files still load; they do nothing. |

## The fork's own file: `ccn-config.toml`

Settings that only `jjcn` has are in `CODEX_HOME/ccn-config.toml` (`~/.codex/ccn-config.toml` by
default), never in `config.toml`. This keeps `config.toml` a file that Codex can read too.

How the file is read:

- It is read each time the configuration is loaded, at the start of a session.
- Every key is optional. A missing file means the defaults.
- A file that is not valid TOML, or gives a key a value of the wrong type, causes one warning at
  startup. The defaults are then used for the whole file, and `jjcn` still starts.
- A key or section that `jjcn` does not know is left alone and only noted in the log.
- This file is not layered. There is no project version of it, and `-c` does not set its keys.

```toml
[claude.plugins]
enable = []

[hooks.models]
# default = "<CODEX_MODEL>"
# haiku = "<CODEX_MODEL>"

[ui]
# language = "zh-CN"

[harness]
# output_limit_continuations = 3
# continue_unfinished = 3
# unfinished_judge = true
# background_on_timeout = true
# spill_long_output = true
# background_tools = true
# file_checkpoints = true
# unsandboxed_commands = ["sudo", "su", "doas"]
# context_folding = true
# git_head_notes = true

[version]
# override = "<CODEX_VERSION>"
```

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `claude.plugins.enable` | list of strings | `[]` | Claude Code plugins to use even when `jjcn` finds them incompatible. Each entry is `<PLUGIN>@<MARKETPLACE>`. |
| `hooks.models` | table of strings | empty | Maps a Claude model name to one of your models. |
| `ui.language` | string | the system's language | Language of the terminal interface, as a tag such as `en` or `zh-CN`. |
| `harness.output_limit_continuations` | integer | `3` | How many responses in a row that were cut off at the output token limit are continued before the turn fails. `0` never continues. |
| `harness.continue_unfinished` | integer | `3` | How many times in a row a turn that is about to end with its work unfinished is sent back to work. `0` turns it off. |
| `harness.unfinished_judge` | boolean | `true` | Whether a model reads the last answer of a turn to tell whether work was left. Nothing is judged while `continue_unfinished` is `0`. |
| `harness.background_on_timeout` | boolean | `true` | A `Bash` command that runs into its timeout keeps running in the background, in place of being stopped. |
| `harness.spill_long_output` | boolean | `true` | Command output too long to show the model whole is kept in a file the model is told about. |
| `harness.background_tools` | boolean | `true` | Offer the model `Monitor`, `CronCreate`, `CronList` and `CronDelete`. |
| `harness.file_checkpoints` | boolean | `true` | Keep what the agent's edits replace, so that rewinding the conversation can put the files back. |
| `harness.unsandboxed_commands` | list of strings | `["sudo", "su", "doas"]` | Commands that ask to leave the sandbox from the start. `[]` turns it off. |
| `harness.context_folding` | boolean | `true` | Offer the model `fold_history`, `search_history` and `read_history`, to fold stretches of the session's history into summaries, find items of it and read them back by id. |
| `harness.git_head_notes` | boolean | `true` | Tell the model, before its next request, when the branch or HEAD of the checkout it works in changed and no Git command of its own did it. |
| `version.override` | string | not set | The Codex version that `jjcn` reports to the service. |
| `version.upstream` | string | not set | The latest official Codex release. `jjcn` writes this key itself. |

### `[claude]`

`[claude.plugins]` `enable` is for a Claude Code plugin that `jjcn` turned off at startup because
it relies on something of Claude Code's that `jjcn` does not have, for example because it looks
like it configures Claude Code's own interface. The startup warning names the plugin and
the id to add. `enable` does not help when the plugin's install path is gone or the plugin has no
readable manifest.

### `[hooks.models]`

Claude Code's files can name Claude models: the `model` of a `prompt` or `agent` hook, of a
subagent, or of an `Agent` tool call. `jjcn` cannot run those models. Each entry of this table
names a Claude model on the left and the model to use in its place on the right.

```toml
[hooks.models]
default = "<CODEX_MODEL>"
haiku = "<CODEX_MODEL>"
"claude-sonnet-4-6" = "<OTHER_CODEX_MODEL>"
```

- An entry whose name is exactly the model's name is used first.
- Otherwise the longest entry whose name is part of the model's name is used, so `haiku` covers
  `claude-haiku-4-5`. Letter case does not matter.
- `default` is for a hook handler that names no model.
- When no entry fits, the name is ignored. A hook is then judged by the session's own model, and
  a subagent runs on its parent's model. The one exception is the `model` of an `Agent` tool
  call: it is passed on as it is.

### `[harness]`

How the agent itself works. Each key is described where the feature is:
`output_limit_continuations`, `continue_unfinished` and `unfinished_judge` in
[Turns that finish their work](./turns.md); `background_on_timeout`, `spill_long_output` and
`background_tools` in [Long-running commands and background work](./long-running-work.md);
`file_checkpoints` in [Rewinding](./rewind.md); `unsandboxed_commands` in
[The sandbox and approvals](./sandbox.md#when-the-sandbox-stops-a-command); and
`context_folding` in [Folding the history](./context-folding.md). `git_head_notes` is described in
the table above.

### `[ui]`

`language` chooses the language of the terminal interface. The interface has English and
Simplified Chinese (`zh-CN`). When the key is left out, the system's language is used. A language
without a translation gives English. The value is read once, when the interface starts. The
environment variable `CCN_LANGUAGE` is stronger than this key.

### `[version]`

`jjcn` tells the service a Codex version with every request, and the service decides from it which
models may be used. A build from source has the version `0.0.0`, which the service refuses for a
ChatGPT account. So the version that is reported comes from this section:

- `override`, when set, is reported exactly as written. Nothing is looked up.
- Otherwise `upstream` is reported. `jjcn` looks up the latest official Codex release in the
  background when it starts from a terminal, and writes it to `upstream` for the next start.
- With neither set, the build's own version is reported. If that is `0.0.0`, `jjcn` asks whether
  to wait for the lookup.

Set `override` only when you need one fixed version. Do not edit `upstream`.
[Claude Code compatibility](./claude-compat.md#the-forks-own-settings-ccn-configtoml) has the full
rules, and more on each section of this file.

## Things that are easy to miss

- A `config.toml` that is not valid TOML stops `jjcn`, for your own file and for a trusted
  project's. Only `ccn-config.toml` falls back to its defaults.
- `--enable` and `--disable` lose to a `-c features.<FEATURE>=...` written after a subcommand
  such as `exec`.
- `--profile` is an error with some subcommands, for example `jjcn features list`.
- `default_permissions = ":workspace"`, set by you, ignores `[sandbox_workspace_write]`. Those
  keys apply only while the sandbox is chosen by `sandbox_mode` or left to the default.
- A relative path given with `-c` is taken from the working directory, not from `CODEX_HOME`.
- In a project marked `untrusted`, `jjcn` asks about every command that no rule allows and about
  every file edit, whatever the default approval policy is elsewhere.
- Typing mistakes in the names under `[agents]`, `[apps]` and `[plugins]` are probably not
  reported as unknown keys, because those tables take names of your own.

## Environment variables

| Variable | Meaning |
| --- | --- |
| `CODEX_HOME` | The directory of `jjcn`'s files. Default `~/.codex`. When set, the directory must already exist. |
| `CODEX_SQLITE_HOME` | Directory of the SQLite state database, when `sqlite_home` is not set. |
| `CODEX_CA_CERTIFICATE` | A file of CA certificates for HTTPS connections. Stronger than `SSL_CERT_FILE`, which is read when this one is not set. |
| `CCN_LANGUAGE` | Language of the terminal interface. Stronger than `ui.language`. |
| `CLAUDE_CONFIG_DIR` | Where Claude Code's own directory is, in place of `~/.claude`. |

The name given in a provider's `env_key`, and the names in `env_http_headers`,
`bearer_token_env_var` and `env_vars`, are environment variables that you choose. Variables used
to sign in are in [Authentication](./authentication.md).

## What is read from Claude Code's files

Besides the files above, `jjcn` reads Claude Code's configuration in place: `CLAUDE.md` and rule
files, skills, subagents, MCP servers, plugins, and some keys of Claude Code's `settings.json`.
From `settings.json` it takes `hooks`, `env`, `effortLevel`, `language`, `permissions`, and a few
more keys. It does not take the model or the interface settings from there.

Where one of these touches a setting on this page, the section above says so. The complete list,
with what each file and key does in `jjcn` and when a change takes effect, is in
[Claude Code compatibility](./claude-compat.md).

## Managed machines

An administrator can control `jjcn` on a machine in two ways.

- **Defaults**: `/etc/codex/config.toml` has the same keys as your `config.toml` and is weaker
  than it. You can change these values in your own file.
- **Limits**: `/etc/codex/requirements.toml` restricts what any settings file may choose. For
  example, `allowed_approval_policies`, `allowed_sandbox_modes` and `allowed_web_search_modes`
  list the values that are permitted, and `allow_managed_hooks_only` is described under
  [Hooks](#hooks). A value that breaks a limit is refused. The older file
  `/etc/codex/managed_config.toml` is still read. On macOS, both kinds can also come from managed
  preferences set by device management.

`jjcn doctor` checks the installation and the configuration and reports problems.
