# Configuration

`jjcn` reads Claude Code's settings files in place, the settings it shares with Codex from
`config.toml`, and its own from [`ccn-config.toml`](#the-forks-own-file-ccn-configtoml). A file to
copy from is in [Sample configuration](./example-config.md).

## The files and which one wins

`CODEX_HOME` on this page is the directory of `jjcn`'s files: `~/.codex`, or the directory the
environment variable `CODEX_HOME` names. Codex's files and `ccn-config.toml` are TOML, Claude
Code's are JSON.

| File | What it holds |
| --- | --- |
| `~/.codex/config.toml` | Your settings. Every key on this page except the `ccn-config.toml` ones. |
| `~/.codex/<PROFILE_NAME>.config.toml` | A [profile](#profiles): the same keys, read only with `--profile <PROFILE_NAME>`. |
| `<PROJECT>/.codex/config.toml` | Settings for one project. Read only when the project is [trusted](#project-trust). |
| `~/.codex/ccn-config.toml` | The settings that only `jjcn` has. Not layered. ccn reads the same file and ignores what it lacks. |
| `~/.codex/rules/*.rules` | [Command rules](./execpolicy.md): which commands run, ask first or are refused. |
| `~/.claude/settings.json` | Claude Code's settings. `jjcn` reads the keys listed in [What is read from Claude Code's files](#what-is-read-from-claude-codes-files). |
| `<PROJECT>/.claude/settings.json`, `<PROJECT>/.claude/settings.local.json` | The same for one project. `env` and MCP approvals count only in a trusted project. |
| `~/.claude.json`, `<PROJECT>/.mcp.json` | Claude Code's MCP servers. |
| `/etc/codex/config.toml` | Defaults for every user of the machine. |
| `/etc/codex/requirements.toml` | Limits set by an administrator. See [Managed machines](#managed-machines). |

A value higher in this list replaces the same key lower in it. Tables are merged key by key.

1. Managed configuration set by an administrator: macOS managed preferences, then
   `/etc/codex/managed_config.toml`.
2. The command line: flags such as `--model`, and `-c key=value`. A flag wins over `-c` for the
   same setting, and `--model` also wins over a `model` from item 1.
3. Project files. `jjcn` reads `.codex/config.toml` in every directory from the project root down
   to the working directory; the closest one wins.
4. The profile file, with `--profile`.
5. `~/.codex/config.toml`.
6. Configuration an organization delivers to a signed-in workspace.
7. `/etc/codex/config.toml`.
8. macOS managed preferences that give defaults.
9. The built-in defaults.

In a project file:

- A relative path is resolved against the `.codex` directory that holds the file.
- These keys are ignored, with a warning at startup: `openai_base_url`, `chatgpt_base_url`,
  `apps_mcp_product_sku`, `responses_api_metadata`, `model_provider`, `model_providers`, `notify`,
  `profile`, `profiles`, `experimental_realtime_webrtc_call_base_url`,
  `experimental_realtime_ws_base_url`, `otel`, and some keys under `[features]` and
  `[shell_environment_policy]`. Set them in `~/.codex/config.toml`.

A `config.toml` that is not valid TOML stops `jjcn`. An unknown key is ignored with a warning (under
`[tui]`, without one); `--strict-config` makes it an error.

### A setting both Claude Code's files and Codex's can set

| Claude Code | Codex | Which is used |
| --- | --- | --- |
| `effortLevel` | `model_reasoning_effort` | Claude Code's, over every Codex file and profile. `-c model_reasoning_effort=<LEVEL>` wins for one run, and so does managed configuration. |
| `env` | `shell_environment_policy.set` | Claude Code's, for a variable both set. |
| `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`, in `env` or the environment | `agents.max_concurrent_threads_per_session` | Claude Code's, over every Codex file and profile. `-c` wins for one run, and so does managed configuration. |
| `language` | `developer_instructions` | Both. The model gets `developer_instructions`, then the instruction to reply in `language`. |
| `hooks` | `[hooks]`, `hooks.json` | Both run. |
| `skillOverrides` | `[[skills.config]]` | A skill turned off in either is off. |
| `permissions.allow`, `ask`, `deny` | `~/.codex/rules/*.rules` | Claude Code's. A command a Claude Code `allow` rule covers runs, in the sandbox, although a `forbidden` or `prompt` rule of a `.rules` file covers it too; a Claude Code `deny` refuses a command a Codex rule allows. [Managed rules](./execpolicy.md#managed-rules) are not outranked. |
| An MCP server | One of the same name in `[mcp_servers]` | Claude Code's. The `[mcp_servers]` entry of that name is not used, unless an administrator's requirements disabled it: then the name stays disabled. |
| A subagent | An agent role of the same name | Claude Code's. |
| A plugin | One of the same id (`<plugin>@<marketplace>`) or name | Claude Code's. `enabled = false` for that id under `[plugins]` still turns it off. |

## Changing a setting for one run

| Flag | Same as |
| --- | --- |
| `-m <MODEL>`, `--model <MODEL>` | `model` |
| `-s <MODE>`, `--sandbox <MODE>` | `sandbox_mode` |
| `-a <POLICY>`, `--ask-for-approval <POLICY>` | `approval_policy`: `on-request` or `never` |
| `--approve-for-me` | `approvals_reviewer = "auto_review"`, `approval_policy = "on-request"`, `sandbox_mode = "workspace-write"` |
| `--dangerously-bypass-approvals-and-sandbox` | `approval_policy = "never"`, `sandbox_mode = "danger-full-access"` |
| `-p <PROFILE_NAME>`, `--profile <PROFILE_NAME>` | Adds the [profile](#profiles) file. |
| `--search` | `web_search = "live"` |
| `--oss`, `--local-provider <PROVIDER>` | A local [provider](#model-providers). |
| `--enable <FEATURE>`, `--disable <FEATURE>` | `features.<FEATURE> = true` or `false` |
| `--no-alt-screen` | `tui.alternate_screen = "never"` |
| `-C <DIR>`, `--cd <DIR>` | The working directory. |
| `--add-dir <DIR>` | One more directory that commands may write to. |
| `-c <KEY>=<VALUE>`, `--config <KEY>=<VALUE>` | Any key. Repeatable. |

```shell
jjcn -c model_reasoning_effort=high
jjcn -c mcp_servers.<SERVER_NAME>.enabled=false
jjcn -c 'shell_environment_policy.include_only=["PATH","HOME"]'
```

The value of `-c` is read as TOML, and as a plain string when it is not valid TOML, so
`-c model=<MODEL>` needs no inner quotes. A relative path given with `-c` is taken from the working
directory.

`--enable` and `--disable` lose to a `-c features.<FEATURE>=...` written after a subcommand such as
`exec`.

## Model

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `model` | string | not set | Model for new sessions. `/model` changes it in a session. |
| `review_model` | string | not set | Model that `/review` uses. |
| `model_reasoning_effort` | string | the model's | `none`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max`, `ultra`, `persistent`, or another value the model lists. A model accepts only some. In a file, `effortLevel` of Claude Code's `settings.json` [wins over it](#a-setting-both-claude-codes-files-and-codexs-can-set). |
| `plan_mode_reasoning_effort` | string | not set | The effort in plan mode. Same values. |
| `model_reasoning_summary` | string | not set | `auto`, `concise`, `detailed`, `none`. |
| `model_verbosity` | string | not set | Length of the answers: `low`, `medium`, `high`. |
| `service_tier` | string | not set | Service tier for new turns, for example `default`, `priority`, `flex`; `fast` is accepted too. |
| `model_context_window` | integer | not set | Size of the context window in tokens. It cannot go above the model's maximum. |
| `model_auto_compact_token_limit` | integer | not set | Token use above which the conversation is compacted. |
| `model_auto_compact_token_limit_scope` | string | `total` | What counts toward that limit: `total` (the whole context) or `body_after_prefix` (what came after the part carried over). |
| `model_post_turn_compact_threshold_percent` | integer 0 to 100 | not set | Percent of the usable context window that triggers compaction after a final answer. `0` or not set: off. |
| `tool_output_token_limit` | integer | not set | Token budget for the output of one tool call kept in the conversation. |
| `compact_prompt` | string | not set | The prompt for compacting the conversation. |
| `experimental_compact_prompt_file` | absolute path | not set | The same prompt, read from a file. |
| `model_instructions_file` | absolute path | not set | A file that replaces the built-in instructions for the model. To change one part of them, [replace a section](./prompt-sections.md). |
| `model_catalog_json` | absolute path | not set | A JSON model catalog, read at startup only. |
| `personality` | string | not set | `none` leaves out the personality part of the built-in instructions. `friendly` and `pragmatic` are accepted and select nothing. |
| `daybreak` | boolean | not set | Default Daybreak preference for new sessions and `jjcn exec` turns. |
| `responses.process_mode` | string | `streaming` | When items of an answer are handled: `streaming` (as they arrive) or `after_complete_response`. |
| `responses_api_metadata` | table of strings | not set | Metadata attached to every request to the provider. |

"Not set" means the program decides from the model, the provider or the platform.

## Approvals and sandbox

`sandbox_mode` decides what a command can touch, `approval_policy` when `jjcn` stops to ask you.
[Sandbox and approvals](./sandbox.md) explains both; rules for single commands are in
[Execution policy](./execpolicy.md). The `permissions` rules of Claude Code's settings files are
applied too ([Claude Code compatibility](./claude-compat.md)).

```toml
approval_policy = "on-request"
sandbox_mode = "workspace-write"

[sandbox_workspace_write]
network_access = false
writable_roots = ["<EXTRA_WRITABLE_DIR>"]
```

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `sandbox_mode` | string | `workspace-write` in a directory you answered the trust question for, else `read-only` | `read-only` (no writes, no network), `workspace-write` (writes inside the working directory and the temporary directories), `danger-full-access` (no sandbox). |
| `sandbox_workspace_write.writable_roots` | list of absolute paths | `[]` | More directories that commands may write to. |
| `sandbox_workspace_write.network_access` | boolean | `false` | Allow commands to use the network. |
| `sandbox_workspace_write.exclude_tmpdir_env_var` | boolean | `false` | Do not make the directory named by `TMPDIR` writable. |
| `sandbox_workspace_write.exclude_slash_tmp` | boolean | `false` | Do not make `/tmp` writable. |
| `approval_policy` | string or table | `on-request` | `on-request` (the model decides when to ask), `never` (a command that fails is reported to the model), or `{ granular = { ... } }`. `on-failure` is read as `on-request`; `untrusted` is an error. |
| `approvals_reviewer` | string | `user` | `user` asks you. `auto_review` (also written `guardian_subagent`) sends the request to an automatic reviewer first. |
| `auto_review.model` | string | the provider's review model | The model that reviews. |
| `auto_review.policy` | string | not set | Instructions for the reviewer, in place of the built-in policy. |
| `auto_review.timeout_ms` | integer | `90000` | Time allowed for one review. `0`: no limit. |
| `auto_review.circuit_break_action` | string | `default` | `default` or `strict` (an interruption carries a structured error). |
| `auto_review.conversation_history_max_output_tokens` | integer | `4000` | Most tokens of one answer of the reviewer's history tools. |
| `auto_review.experimental_conversation_history_prompt` | string | not set | Replaces the instructions for those tools. |
| `default_permissions` | string | not set | Name of a permission profile: `:read-only`, `:workspace`, `:danger-full-access`, or one from `[permissions]`. Use it or `sandbox_mode`, not both. `:workspace` ignores `[sandbox_workspace_write]`. |
| `permissions.<NAME>` | table | not set | A permission profile of your own: `description`, `extends`, `filesystem`, `network`, `workspace_roots`, `credentials`. With a `[permissions]` table and no `sandbox_mode`, `default_permissions` is required. |
| `allow_login_shell` | boolean | `true` | `false`: the model can never start a login shell. |
| `allow_symlinked_codex_home` | boolean | `false` | macOS only. Writable sandbox directories inside `CODEX_HOME` may follow symbolic links. Read from `~/.codex/config.toml` only. |
| `background_terminal_max_timeout` | integer (ms) | `300000` | Longest time the model may wait for output of a background terminal in one step. |

A granular policy has one switch for each kind of request: `true` lets the request reach you,
`false` rejects it without asking. `sandbox_approval`, `rules` and `mcp_elicitations` are required;
`request_permissions` and `skill_approval` are `false` when left out.

```toml
approval_policy = { granular = { sandbox_approval = true, rules = true, mcp_elicitations = true, request_permissions = false, skill_approval = false } }
```

## Model providers

These provider names are built in: `openai` (the default), `ollama`, `lmstudio`, `amazon-bedrock`,
`amazon-bedrock-runtime` and `gcp`. How to sign in is in [Authentication](./authentication.md).

```toml
model = "<MODEL>"
model_provider = "<PROVIDER_ID>"

[model_providers.<PROVIDER_ID>]
name = "<DISPLAY_NAME>"
base_url = "<BASE_URL>"
env_key = "<API_KEY_ENV_VAR>"
```

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `model_provider` | string | `openai` | The provider to use, built in or from `model_providers`. |
| `openai_base_url` | string | not set | Another address, such as a proxy, for the built-in `openai` provider. |
| `oss_provider` | string | not set | Local provider that `--oss` uses: `ollama` or `lmstudio`. |
| `chatgpt_base_url` | string | `https://chatgpt.com/backend-api/` | Base address for requests to ChatGPT. |

| Key in `[model_providers.<PROVIDER_ID>]` | Default | Meaning |
| --- | --- | --- |
| `name` | none | Display name. Required. |
| `base_url` | none | Base address of the provider's API. |
| `wire_api` | `responses` | The protocol. `responses` is the only value. |
| `env_key` | none | Environment variable that holds the API key. |
| `env_key_instructions` | none | Text shown when that variable is missing. |
| `experimental_bearer_token` | none | The token itself. Prefer `env_key`. |
| `requires_openai_auth` | `false` | `true`: the provider uses your OpenAI or ChatGPT login. |
| `http_headers` | none | Extra headers, as name and value. |
| `env_http_headers` | none | Extra headers, as name and the environment variable that holds the value. A header is left out when its variable is empty. |
| `query_params` | none | Query parameters added to the address. |
| `request_max_retries` | `4` | How often a failed request is tried again. At most `100`. |
| `stream_max_retries` | `5` | How often a dropped stream is connected again. At most `100`. |
| `stream_idle_timeout_ms` | `300000` | A stream with no activity for this long counts as lost. |
| `websocket_connect_timeout_ms` | `15000` | How long a websocket connection attempt may take. |
| `supports_websockets` | `false` | The provider supports the websocket transport. |
| `supports_standalone_web_search` | `false` | The provider has the standalone web search endpoint. |
| `model_catalog_url` | none | Full HTTPS address of a model catalog in Codex's format. Requests to it carry the provider's credentials. |
| `usage_url` | none | Full address of the provider's spend endpoint. Requests to it carry the provider's credentials. |
| `auth` | none | A command that prints a bearer token: `command`, `args`, `cwd`, `timeout_ms` (default `5000`), `refresh_interval_ms` (default `300000`; `0` runs the command again only after a rejected request). |
| `gateway_oauth` | none | OAuth login of an inference gateway, or a command that prints its access token. |
| `capabilities` | none | Optional API features: `cyber_access_programs`, `external_web_access`, `remote_compaction` (`unsupported` or `v2`). |

`openai`, `ollama` and `lmstudio` cannot be defined again, except for `model_catalog_url` under
`[model_providers.openai]`. `amazon-bedrock`, `amazon-bedrock-runtime` and `gcp` accept a table
that changes single keys: `[model_providers.amazon-bedrock.aws]` takes `profile`, `region`,
`auth_refresh` and `credential_export`, `[model_providers.gcp]` takes `project_id`, `location` and
`credential_file` (an absolute path).

A Claude model named in Claude Code's files is mapped to one of your models by
[`[hooks.models]`](#hooksmodels).

## Profiles

A profile is a second file with the same keys as `config.toml`, at their top level. It only needs
the keys that differ.

```toml
# ~/.codex/<PROFILE_NAME>.config.toml
model = "<MODEL>"
approval_policy = "never"
```

```shell
jjcn --profile <PROFILE_NAME>
```

- The name may contain only ASCII letters, digits, `-` and `_`.
- `--profile` works with `jjcn`, `exec`, `review`, `resume`, `queue`, `archive`, `delete`,
  `unarchive`, `fork`, `agents`, `mcp`, `migrate-nfs-db`, `sandbox` and `debug prompt-input`, and is
  an error with other subcommands.
- `profile = "<PROFILE_NAME>"` in `config.toml` is an error, and so is `--profile <PROFILE_NAME>`
  while `config.toml` has a `[profiles.<PROFILE_NAME>]` table. Write those keys into the profile
  file.

## MCP servers

A server is either a program that `jjcn` starts or an address it connects to. Servers from Claude
Code's `~/.claude.json` and approved servers of a project's `.mcp.json` are started as well
([Claude Code compatibility](./claude-compat.md)); one of them takes the place of a server
that has the same name here.

```toml
[mcp_servers.<SERVER_NAME>]
command = "<COMMAND>"
args = ["<ARGUMENT>"]
env = { "<VARIABLE>" = "<VALUE>" }

[mcp_servers.<OTHER_SERVER_NAME>]
url = "<SERVER_URL>"
bearer_token_env_var = "<TOKEN_ENV_VAR>"
```

These commands edit `config.toml` for you:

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
| `http_headers_helper` | none | A command that prints the headers. `http_headers_helper_env_vars` names the variables passed to it. |
| `enabled` | `true` | `false` keeps the entry and does not start the server. |
| `required` | `false` | `true`: `jjcn exec` stops with an error when the server does not start. |
| `startup_timeout_sec` | `30` | How long the server may take to start and list its tools. `startup_timeout_ms` is the same in milliseconds. |
| `startup_readiness` | `connection` | `connection` waits for the live server, `catalog` starts with its cached list of tools. |
| `tool_timeout_sec` | `300` | How long one tool call may take. |
| `enabled_tools` | all | Only these tools are offered to the model. |
| `disabled_tools` | none | These tools are removed, after `enabled_tools` is applied. |
| `omit_tools_from` | none | Keep the tools out of `direct` (the first list the model gets), `deferred` (tool search) or `code_mode`. |
| `default_tools_approval_mode` | none | Approval for the server's tools: `auto`, `prompt`, `writes`, `approve`. |
| `tools.<TOOL_NAME>` | none | For one tool: `approval_mode`, `output_token_limit`. |
| `supports_parallel_tool_calls` | `false` | The server's tools may be called in parallel. |
| `tool_input_schema_max_bytes` | `5000` | Size above which a tool's input schema is compacted. |
| `scopes`, `oauth`, `oauth_resource`, `auth` | none | OAuth login options for an HTTP server. |
| `environment_id` | none | The environment the server runs in. |

A tool's result over `MAX_MCP_OUTPUT_TOKENS` (25,000 tokens, four characters each) or over 50,000
characters of text is saved under `<TMPDIR>/ccn-tool-output/<SESSION_ID>/`, and the model is told
to read the file; a result with images is cut to the limit instead. A tool can raise the character
limit, up to 500,000, with `_meta["anthropic/maxResultSizeChars"]`. A Claude Code server with
`"alwaysLoad": true` offers its tools without tool search, and `false` keeps them all behind it.

A started server gets `CLAUDE_CODE_SESSION_ID` in its environment, and every server that asks for
`roots/list` gets the working directory and the writable roots. A Claude Code plugin's server is
named `plugin:<PLUGIN>:<SERVER>`, its tools `mcp__plugin_<PLUGIN>_<SERVER>__<TOOL>`.

| Top-level key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `mcp_oauth_credentials_store` | string | `auto` | Where MCP OAuth credentials are kept: `auto` (the keyring when there is one, else a file), `file` (`CODEX_HOME/.credentials.json`), `keyring`, `disabled` (none are kept and OAuth login is off). A build from source uses `file` in place of `auto` and `keyring`. |
| `mcp_oauth_callback_port` | integer | a free port | Fixed port for the local server that receives the OAuth callback. |
| `mcp_oauth_callback_url` | string | not set | Redirect address in the OAuth request, in place of the local one. |
| `mcp_optional_startup_grace_ms` | integer | `1000` | How long startup waits for servers that are not `required`. `0` waits for each server's own `startup_timeout_sec`. |
| `mcp_enterprise_managed_auth` | table | not set | An organization's identity provider for MCP servers. |

## Notifications

`notify` runs a program of yours each time a turn ends, with one more argument: a JSON object with
the fields `type` (always `agent-turn-complete`), `thread-id`, `turn-id`, `cwd`, `client` (when
known), `input-messages` (a list) and `last-assistant-message`.

```toml
notify = ["<PROGRAM>", "<ARGUMENT>"]
```

The terminal interface sends its own notifications through your terminal:

| Key | Default | Values |
| --- | --- | --- |
| `tui.notifications` | `true` | `true`, `false`, or a list of kinds: `agent-turn-complete`, `approval-requested`, `plan-mode-prompt`, `async-question`. |
| `tui.notification_method` | `auto` | `auto`, `osc9`, `osc777`, `bel`. |
| `tui.notification_condition` | `unfocused` | `unfocused` (only while the terminal is not in focus) or `always`. |

## The terminal interface

The language of the interface is [`ui.language`](#ui) in `ccn-config.toml`.

| Key | Default | Meaning |
| --- | --- | --- |
| `tui.theme` | by the terminal's background | Syntax highlighting theme. `/theme` chooses one; your own are in `CODEX_HOME/themes`. |
| `tui.alternate_screen` | `auto` | `auto`, `always`, `never`. `never` keeps the output in your terminal's scrollback. |
| `tui.fullscreen_transcript` | `true` | The interface scrolls, selects and searches the transcript itself. |
| `tui.collapse_turn_details` | `true` | Summarize tool calls and collapse finished turns in the full-screen transcript. |
| `tui.raw_output_mode` | `false` | Start in a plain mode that is easy to copy from. |
| `tui.max_conversation_width` | the terminal's width | Most columns of the conversation and the input box. At least `20`. |
| `tui.sidebar_width_percent` | one third | Width of the docked sidebar, `1` to `99`. |
| `tui.animations` | `true` | Animations: welcome screen, shimmer, spinners. |
| `tui.effects.<NAME>` | `true` | One effect: `starfield`, `shimmer`, `welcome`, `effort`, `progress`, `title`. Needs `tui.animations`. |
| `tui.rendering.<NAME>` | `true` | Rich rendering of `lists`, `math`, `mermaid`, `tables`. |
| `tui.show_tooltips` | `true` | Tips on the welcome screen. |
| `tui.show_server_version_notice` | `true` | Notices about a background server of another version. |
| `tui.auto_recap` | `true` | Write a short recap while the terminal is not in focus. `/recap` works either way. |
| `tui.status_line` | `model-with-reasoning`, `current-dir`, `thread-name` | Ordered list of the items in the status line. |
| `tui.status_line_provider` | `default` | `default`, or `{ server = "<SERVER_NAME>", tool = "<TOOL_NAME>" }`: an MCP tool that supplies the status line. |
| `tui.status_line_use_colors` | `true` | Color the status line items from the theme. |
| `tui.terminal_title` | `activity`, `thread-name`, `project-name` | Ordered list of the items in the terminal title. |
| `tui.vim_mode_default` | `false` | Start the input box in Vim mode. |
| `tui.question_esc_back` | `true` | Esc returns from a question to the input box and keeps the answer's draft. |
| `tui.disable_paste_burst` | `false` | Insert fast keypresses as typed, without detecting a paste. |
| `tui.mouse_scroll_speed` | `1.0` | Multiplier for the mouse wheel. |
| `tui.copy_on_select` | `auto` | `auto`, `always`, `never`: copy text when you release the mouse button. |
| `tui.copy_on_select_clear_selection` | `false` | Remove the selection once it is copied. |
| `tui.right_click_paste` | `auto` | `auto` (Linux, WSL), `on` (macOS too), `off`: paste with the right mouse button. |
| `tui.resume_cwd` | asks if they differ | `current` or `session`: the working directory for a resumed session. |
| `tui.session_picker_view` | not set | `comfortable` or `dense`: layout of the session picker. |
| `tui.pet` | not set | The pet selected in the pet picker. Your own are in `CODEX_HOME/pets/<PET_ID>/pet.json`. |
| `tui.pet_anchor` | `composer` | `composer` or `screen-bottom`: where the pet sits. |
| `tui.presets.<DIGIT>` | none | A saved input for the digit `0` to `9`: `input` (at most 8,000 bytes), `label`. |
| `tui.terminal_resize_reflow_max_rows` | by the terminal | Most rows redrawn after a resize. `0` keeps all. |
| `tui.keymap.<CONTEXT>` | built-in keys | Key bindings. See below. |

The program writes `tui.default_hosts`, `tui.default_cloud_environments`,
`tui.screen_reader_detection_done`, `tui.agents_overview_grouping` and
`tui.model_availability_nux` itself.

Each key binding takes one key (`"ctrl-t"`), a list of keys, or `[]` to remove the binding. The
contexts are `global`, `chat`, `composer`, `editor`, `list`, `pager`, `approval`, `agents`,
`vim_normal`, `vim_operator`, `vim_search` and `vim_text_object`; a binding in a context wins
over the same action in `global`.

The actions are listed in `codex-rs/core/config.schema.json` (definition `TuiKeymap`).

```toml
[tui.keymap.global]
open_transcript = "ctrl-t"

[tui.keymap.composer]
submit = ["enter", "ctrl-m"]
```

| Top-level key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `file_opener` | string | `vscode` | How file references in answers become links: `vscode`, `vscode-insiders`, `windsurf`, `cursor`, `none`. |
| `hide_agent_reasoning` | boolean | `false` | Hide the model's reasoning. |
| `show_raw_agent_reasoning` | boolean | `false` | Show raw reasoning when the model sends it. |
| `disable_paste_burst` | boolean | `false` | Same as `tui.disable_paste_burst`, which wins. |
| `check_for_update_on_startup` | boolean | `true` | Check for a new version at startup. A build from source never does. |
| `notice` | table | not set | Written by the program: which one-time notices you have seen. |

## History and local files

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `history.persistence` | string | `save-all` | `save-all` writes every prompt you type to `CODEX_HOME/history.jsonl`. `none` writes nothing. |
| `history.max_bytes` | integer | no limit | Largest size of that file. The oldest entries are removed when it grows past this. |
| `log_dir` | absolute path | `CODEX_HOME/log` | Directory for log files. Setting it also turns on the plain text log of the interface there. |
| `sqlite_home` | absolute path | `CODEX_SQLITE_HOME`, else `CODEX_HOME` | Directory of the SQLite state database. |
| `rollout_trace.max_payload_bytes` | integer | 64 MiB | Largest single payload of a recorded trace. |
| `rollout_trace.max_bytes` | integer | 256 MiB | Largest size of a recorded trace. |
| `thread_unload_delay_secs` | integer | `60` | How long the background server keeps an unused session loaded. `0` unloads at once. |

## Environment of the commands that are run

`[shell_environment_policy]` decides which environment variables a command started by the model
receives. Variables in `env` of Claude Code's settings files are added too, and win over `set` for
a variable both give ([Claude Code compatibility](./claude-compat.md)).

```toml
[shell_environment_policy]
inherit = "core"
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
| `exclude`, `include_only` | none | Two lists of patterns, in place of `filters`. Using them together with `filters` is an error. |

Patterns use `*` and `?`, and letter case does not matter. The steps run in this order:

1. Start from `inherit`.
2. If `ignore_default_excludes` is `false`, remove the names with `KEY`, `SECRET` or `TOKEN`.
3. Remove what matches an `exclude` pattern.
4. Add the `set` values, then those of `env` in Claude Code's settings files.
5. If there is any `include` pattern, keep only what matches one.

## Web search

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `web_search` | string | `cached` | `cached` (results from a search index kept by the provider), `indexed` (fetched from the web, only pages in the index), `live` (fetched from the web), `disabled` (no web search tool). |
| `tools.web_search` | table | not set | Narrows the search: `allowed_domains`, `context_size` (`low`, `medium`, `high`), `location` (`country`, `region`, `city`, `timezone`). |

With the sandbox off (`danger-full-access`), `cached`, `live` and a default `indexed` become
`live` if the provider allows it.

## Features

`[features]` turns optional parts of the program on and off.

```shell
jjcn features list
jjcn features enable <FEATURE>
jjcn features disable <FEATURE>
```

`jjcn features list` prints every feature with its stage and state. `enable` and `disable` write to
`config.toml`. Some of them:

| Key | Default | Stage | Meaning |
| --- | --- | --- | --- |
| `shell_tool` | `true` | stable | The model can run commands. |
| `unified_exec` | `true` | stable | Commands run in sessions that can be continued. |
| `shell_snapshot` | `true` | stable | Take a snapshot of your shell's environment to start commands faster. |
| `view_image` | `true` | stable | The model can look at image files. |
| `hooks` | `true` | stable | Run [hooks](#hooks). `false` turns all of them off. |
| `plugins` | `true` | stable | Load plugins. |
| `apps` | `true` | stable | App (connector) integrations. |
| `goals` | `true` | stable | Goals that persist, with automatic continuation. |
| `fast_mode` | `true` | stable | Offer the fast service tier. |
| `memories` | `false` | stable | Memories kept between sessions. Options are in [`[memories]`](#plugins-apps-and-agents). |
| `multi_agent` | `true` | deprecated | Tools for starting subagents. |
| `multi_agent_v2` | `false` | stable | The second set of subagent tools. |
| `network_proxy` | `false` | experimental | Send the network traffic of commands through a filtering proxy. |
| `web_search_request`, `web_search_cached` | `false` | deprecated | Use the top-level `web_search` key. |

Turning on a feature in the "under development" stage prints a warning;
`suppress_unstable_features_warning = true` silences it. `experimental_use_unified_exec_tool` is the
same switch as `features.unified_exec`.

## Project trust

The first time you start `jjcn` in a project, it asks whether you trust it, and saves the answer:

```toml
[projects."<PROJECT_PATH>"]
trust_level = "trusted"
```

- `trusted`: `jjcn` reads the project's `.codex/` directory (its `config.toml`, hooks and command
  rules).
- `untrusted`: none of it is read. Unless you set an `approval_policy`, every command that no rule
  allows and every file edit needs your approval.

Trust also decides which of a project's Claude Code files are used
([Claude Code compatibility](./claude-compat.md)).

## Instructions and project files

[AGENTS.md](./agents_md.md) explains how instruction files are found; `CLAUDE.md` and Claude Code's
rule files are read after the `AGENTS.md` files.

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `project_doc_max_bytes` | integer | `32768` | Most bytes of project instructions read, all files together. |
| `project_doc_fallback_filenames` | list of strings | `[]` | File names to try in a directory that has no `AGENTS.md`. |
| `project_root_markers` | list of strings | `[".git"]` | Names that mark the project root. `[]` makes the working directory the root. |
| `instructions` | string | not set | System instructions. |
| `developer_instructions` | string | not set | Text added to every session as a developer message. |
| `include_permissions_instructions` | boolean | `true` | Tell the model about the current permissions. |
| `include_apps_instructions` | boolean | `true` | Tell the model about apps. |
| `include_collaboration_mode_instructions` | boolean | `true` | Tell the model about the collaboration mode. |
| `include_environment_context` | boolean | `true` | Tell the model about the environment (working directory, shell). |
| `include_environment_context_time` | boolean | `true` | Include the date and time zone in that. |
| `skills.include_instructions` | boolean | `true` | Give turns the list of skills. See [Skills](./skills.md). |
| `skills.max_context_tokens` | integer | 5% of the context window | Most tokens of the list of skills. At most 100,000. |
| `skills.bundled.enabled` | boolean | `true` | Use the skills that come with the program. |
| `[[skills.config]]` | list of tables | none | Turns one skill on or off: `name` or `path`, and `enabled`. |

## Hooks

A hook is a command that `jjcn` runs at a fixed point of a session. Write hooks in a `hooks.json`
beside a `config.toml` (`~/.codex/hooks.json`, `<PROJECT>/.codex/hooks.json`) or in a `[hooks]`
table inside it; with both in one directory, both are loaded and a warning is printed.

A project's hooks are loaded only when the project is trusted.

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
`SubagentStart`, `SubagentStop` and `Interrupt`. Each holds a list of groups; a group has an
optional `matcher` and a list `hooks` of handlers.

| Key of a `command` handler | Default | Meaning |
| --- | --- | --- |
| `command` | none | The command. Required. |
| `timeout` | `600`; for `SessionEnd` and `Interrupt` `1`, at most `3` | Seconds the command may run. |
| `async` | `false` | Do not wait for the command. |
| `statusMessage` | none | Text shown while it runs. |
| `onFailure` | `continue` | `block`: a hook that fails blocks what it was called for, where the event can block. |
| `additionalContextLimit` | `2500` | Tokens of `additionalContext` above which it is kept in a file. `0`: never. |

A handler of type `mcp_tool` calls a tool of an MCP server instead: `server`, `tool` and `input`, with
the same keys except `command` and `async`. Its `additionalContextLimit` is `1` to `10000`, and
`SessionEnd` does not run it.

`[hooks.state]` is written by the program: which hooks you turned off and which you trusted.

The `hooks` of Claude Code's settings files (`~/.claude/settings.json`, a project's
`.claude/settings.json` and `.claude/settings.local.json`) run beside these;
[Claude Code compatibility](./claude-compat.md) says how each of their types and events is treated.

## Plugins, apps and agents

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `plugins._default.enabled` | boolean | `true` | Whether a plugin without a setting of its own is used. |
| `plugins."<PLUGIN>@<MARKETPLACE>"` | table | none | One plugin: `enabled`, and `mcp_servers` and `apps` tables for what it brings. `remote_plugin_id`, `release_id` and `auto_provision` are for plugins hosted by ChatGPT. |
| `marketplaces.<NAME>` | table | none | A plugin marketplace: `source`, `source_type` (`git` or `local`), `ref`, `sparse_paths`, `auto_update` (default `false`). The program writes `last_updated` and `last_revision`. |
| `apps._default` | table | not set | For all apps: `enabled` (default `true`), `destructive_enabled`, `open_world_enabled`, `default_tools_approval_mode`, `approvals_reviewer`. |
| `apps.<APP_ID>` | table | not set | One app: the same keys, and `default_tools_enabled`, `omit_tools_from`, `tools`, `links`. |
| `tool_suggest` | table | not set | Tools that may be suggested for installation: `discoverables` and `disabled_tools`, lists of `{ type = "connector" or "plugin", id = "<ID>" }`. |
| `tools.update_plan.enabled` | boolean | `false` | Offer the model the `update_plan` tool. |
| `tools.experimental_request_user_input.enabled` | boolean | `true` | Offer the model the tool that asks you a question. |
| `agents.enabled` | boolean | `true` | Offer the subagent tools. `features.multi_agent_v2`, when on, wins. |
| `agents.max_concurrent_threads_per_session` | integer, at least 1 | `6`; `3` with `multi_agent_v2` | Most subagents open at once in a session. Also read as `max_threads`. |
| `agents.max_depth` | integer | `1` | How deep subagents may start subagents. `multi_agent_v2` ignores it. |
| `agents.default_subagent_model` | string | not set | Model of a subagent whose start names none. |
| `agents.default_subagent_reasoning_effort` | string | not set | Reasoning effort of a subagent whose start names none. |
| `agents.interrupt_message` | boolean | `true` | Record a message the model sees when a subagent's turn is interrupted. |
| `agents.<ROLE_NAME>` | table | none | A role: `description`, `config_file`, `nickname_candidates`. |
| `goals.max_goal_token_budget` | integer | not set | Largest token budget of a goal, and the budget of a new one. |
| `code_mode.heartbeat_interval_s` | integer | `0` (off) | Idle seconds between heartbeats of the code mode host. |

`[memories]` holds the options of the `memories` feature:

| Key | Default | Meaning |
| --- | --- | --- |
| `generate_memories` | `true` | Make memories from new sessions. |
| `use_memories` | `true` | Tell the model how to use the memories. |
| `disable_on_external_context` | `false` | Make no memories from a session that used MCP tools or web search. |
| `dedicated_tools` | `false` | Offer the model memory tools. |
| `max_rollout_age_days` | `10` | Oldest session memories are made from. |
| `min_rollout_idle_hours` | `6` | How long a session must be idle before memories are made from it. |
| `max_rollouts_per_startup` | `2` | Most sessions handled in one pass, `1` to `128`. |
| `max_raw_memories_for_consolidation` | `256` | Most recent raw memories kept for consolidation, `1` to `4096`. |
| `max_unused_days` | `30` | Days without use after which a memory is left out. |
| `min_rate_limit_remaining_percent` | `25` | Percent of the rate limit that must be left before memories are made. |
| `extract_model` | not set | Model that summarizes a session. |
| `consolidation_model` | not set | Model that consolidates memories. |
| `consolidation_service_tier` | `default` | Service tier for consolidation. |
| `version`, `dual_write` | not set | Which memory pipeline runs. |

## Sign-in

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `cli_auth_credentials_store` | string | `file` | Where the login is kept: `file` (`CODEX_HOME/auth.json`), `keyring`, `auto` (the keyring when there is one, else the file), `ephemeral` (memory only). See [Authentication](./authentication.md). |
| `forced_login_method` | string | not set | Allow only one way to sign in: `chatgpt` or `api`. |
| `forced_chatgpt_workspace_id` | string or list of strings | not set | Allow ChatGPT login only for these workspaces. Several ids must be a list, not one string with commas. |
| `apps_mcp_product_sku` | string | not set | Product identifier sent with app requests. |

## Telemetry

`jjcn` sends no usage data, metrics or feedback to OpenAI and has no setting for it. `/feedback`
writes an issue report into `CODEX_HOME/feedback/` and sends nothing. Logs, traces and metrics
leave the machine only through an exporter you configure under `[otel]`.

```toml
[otel]
environment = "<ENVIRONMENT_NAME>"
exporter = { otlp-http = { endpoint = "<COLLECTOR_URL>", protocol = "binary" } }
```

| Key in `[otel]` | Default | Meaning |
| --- | --- | --- |
| `exporter`, `trace_exporter`, `metrics_exporter` | `none` | Where logs, traces and metrics go: `"none"`, `"gateway"` (the managed inference gateway, with its saved login), `{ otlp-http = { ... } }` or `{ otlp-grpc = { ... } }`. |
| `environment` | `dev` | The environment traces are marked with. |
| `log_user_prompt` | `false` | Include your prompts. |
| `log_agent_responses` | `false` | Include final answers, up to 64 KiB each. Needs an `exporter`. |
| `log_guardian_assessments` | `false` | Include the automatic reviewer's assessments. Needs an `exporter`. |
| `log_sse_deltas` | `true` | Log stream events whose kind ends in `.delta`. |
| `tool_result.max_bytes` | `2048` | Most bytes of a tool result in a log. |
| `headers_helper` | not set | A command, run from `CODEX_HOME`, that prints a JSON object of headers for the `otlp-http` exporters. |
| `headers_helper_refresh_interval_ms` | 29 minutes | How often that command runs. |
| `span_attributes` | none | Attributes added to every trace span. |
| `tracestate` | none | Fields added to the W3C `tracestate` of traces. |

`otlp-http` takes `endpoint` and `protocol` (`binary` or `json`), both required, and `headers` and
`tls`; `otlp-grpc` takes `endpoint` (required), `headers` and `tls`. `tls` takes `ca-certificate`,
`client-certificate` and `client-private-key`, absolute paths.

## Accepted without effect, or for other clients

`config.toml` is shared with other Codex clients, so `jjcn` accepts these keys and does not use
them, or only for a part it shares.

| Key | Meaning |
| --- | --- |
| `ghost_snapshot`, `js_repl_node_path`, `js_repl_node_module_dirs`, `agents.job_max_runtime_seconds`, `orchestrator.skills`, `shell_environment_policy.experimental_use_profile` | No effect. `otel.metrics_exporter = "statsig"` is read as `"none"`. |
| `windows` | Windows sandbox options. `jjcn` is built for macOS and Linux only. |
| `desktop` | Settings of the desktop app. |
| `browser_use`, `computer_use` | Browser and computer control settings. |
| `audio`, `realtime`, `experimental_realtime_ws_base_url`, `experimental_realtime_webrtc_call_base_url`, `experimental_realtime_ws_model`, `experimental_realtime_ws_backend_prompt`, `experimental_realtime_ws_startup_context`, `experimental_realtime_start_instructions` | Realtime voice. Experimental. |
| `experimental_thread_store` | Experimental choice of where sessions are stored. `experimental_thread_store_endpoint` is an error. |
| `orchestrator`, `cloud` | Switches for cloud features: `orchestrator.mcp.enabled`, `cloud.skills.enabled`. |

## The fork's own file: `ccn-config.toml`

Settings that only `jjcn` has are in `CODEX_HOME/ccn-config.toml`, never in `config.toml`.

- Every key is optional, and a missing file means the defaults.
- The file is read at the start of a session. There is no project or profile version of it, and
  `-c` does not set its keys.
- A file that is not valid TOML, or gives a key a value of the wrong type, causes one startup
  warning, and the defaults are used for the whole file.
- A key that `jjcn` does not know is only noted in the log.

```toml
[claude.plugins]
enable = ["<PLUGIN>@<MARKETPLACE>"]

[hooks.models]
default = "<CODEX_MODEL>"
haiku = "<CODEX_MODEL>"

[ui]
language = "zh-CN"

[harness]
continue_unfinished = 3
unsandboxed_commands = ["sudo", "su", "doas"]

[version]
override = "<CODEX_VERSION>"
```

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `claude.plugins.enable` | list of strings | `[]` | Claude Code plugins to use even when `jjcn` finds them incompatible, each as `<PLUGIN>@<MARKETPLACE>`. |
| `hooks.models` | table of strings | empty | Maps a Claude model name to one of your models. |
| `ui.language` | string | the system's language | Language of the terminal interface: `en` or `zh-CN`. |
| `harness.output_limit_continuations` | integer | `3` | How many responses in a row that were cut off at the output token limit are continued before the turn fails. `0` never continues. See [Turns that finish their work](./turns.md). |
| `harness.continue_unfinished` | integer | `3` | How many times in a row a turn that is about to end with its work unfinished is sent back to work. `0` turns it off. See [Turns that finish their work](./turns.md). |
| `harness.unfinished_judge` | boolean | `true` | A model reads the last answer of a turn to tell whether work was left. Nothing is judged while `continue_unfinished` is `0`. |
| `harness.background_on_timeout` | boolean | `true` | A `Bash` command that runs into its timeout keeps running in the background. See [Long-running commands and background work](./long-running-work.md). |
| `harness.spill_long_output` | boolean | `true` | Command output too long to show the model whole is kept in a file the model is told about. |
| `harness.background_tools` | boolean | `true` | Offer the model `Monitor`, `CronCreate`, `CronList` and `CronDelete`. |
| `harness.file_checkpoints` | boolean | `true` | Keep what the agent's edits replace, so that [rewinding](./rewind.md) can put the files back. |
| `harness.unsandboxed_commands` | list of strings | `["sudo", "su", "doas"]` | Commands that ask to [leave the sandbox](./sandbox.md#when-the-sandbox-stops-a-command) from the start. `[]` turns it off. |
| `harness.context_folding` | boolean | `true` | Offer the model `fold_history`, `search_history` and `read_history`. See [Folding the history](./context-folding.md). |
| `harness.git_head_notes` | boolean | `true` | Tell the model, before its next request, when the branch or HEAD of its checkout changed and no Git command of its own did it. |
| `version.override` | string | not set | The Codex version that `jjcn` reports to the service. |
| `version.upstream` | string | not set | The latest official Codex release. `jjcn` writes this key itself. |

[Claude Code compatibility](./claude-compat.md#the-forks-own-settings-ccn-configtoml) has more on
each section.

### `[claude.plugins]`

`jjcn` turns a Claude Code plugin off at startup when it relies on something of Claude Code's that
`jjcn` does not have. The startup warning names the plugin and the id to add to `enable`.

`enable` does not help when the plugin's install path is gone or its manifest cannot be read.

### `[hooks.models]`

Claude Code's files can name Claude models, which `jjcn` cannot run: the `model` of a `prompt` or
`agent` hook, of a subagent, or of an `Agent` tool call.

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
- When no entry fits, a hook is judged by the session's own model and a subagent runs on its
  parent's model.
- The `model` of an `Agent` tool call that no entry fits is passed on as it is.

### `[ui]`

A `language` without a translation gives English. The value is read when the interface starts, and
the environment variable `CCN_LANGUAGE` wins over it.

### `[version]`

The service decides from the Codex version `jjcn` reports which models may be used, and refuses
`0.0.0`, the version of a build from source, for a ChatGPT account.

- `override`, when set, is reported as written. Nothing is looked up.
- Otherwise `upstream` is reported. When `jjcn` starts from a terminal, it looks up the latest
  official Codex release in the background and writes it to `upstream` for the next start.
- With neither set, the build's own version is reported. If that is `0.0.0`, `jjcn` asks whether
  to wait for the lookup.

## Environment variables

| Variable | Meaning |
| --- | --- |
| `CODEX_HOME` | The directory of `jjcn`'s files. Default `~/.codex`. When set, the directory must exist. |
| `CODEX_SQLITE_HOME` | Directory of the SQLite state database, when `sqlite_home` is not set. |
| `CODEX_CA_CERTIFICATE` | A PEM file of CA certificates for HTTPS connections. Wins over `SSL_CERT_FILE`. |
| `CCN_LANGUAGE` | Language of the terminal interface. Wins over `ui.language`. |
| `CCN_BACKGROUND_WAKE` | `0`: a session is not woken by background commands and agents, unless `features.wake_on_agent_messages` is set. See [Long-running commands and background work](./long-running-work.md). |
| `CCN_SANDBOX_GPU` | `0`: the GPU's devices are left out of the Linux sandbox. See [Sandbox and approvals](./sandbox.md). |
| `CLAUDE_CONFIG_DIR` | Claude Code's own directory, in place of `~/.claude`. |

Variables for signing in are in [Authentication](./authentication.md).

## What is read from Claude Code's files

`jjcn` reads Claude Code's configuration in place: `CLAUDE.md` and rule files, skills, subagents,
MCP servers, plugins, and from `settings.json` the keys `hooks`, `env`, `effortLevel`, `language`,
`permissions` and a few more, but not the model or the interface settings.
[Claude Code compatibility](./claude-compat.md) lists every file and key.

## Managed machines

- **Defaults**: `/etc/codex/config.toml` has the same keys as your `config.toml` and is weaker
  than it.
- **Limits**: `/etc/codex/requirements.toml` restricts what any settings file may choose, and a
  value that breaks a limit is refused. `allowed_approval_policies`, `allowed_sandbox_modes` and
  `allowed_web_search_modes` list the permitted values.
- `allow_managed_hooks_only = true` in `requirements.toml` ignores your hooks, a project's and a
  session's.

On macOS, both can also come from managed preferences set by device management.

`jjcn doctor` checks the installation and the configuration and reports problems.
