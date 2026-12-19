# Using jjcn from an editor: the Agent Client Protocol

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/acp.md">中文</a>
</p>

`jjcn acp` runs jjcn as an agent of the [Agent Client Protocol](https://agentclientprotocol.com) (ACP). An
ACP client such as Zed or ZapNG starts it as a child process and shows jjcn's replies, tool calls, diffs and
approval requests in its own interface.

The session is an ordinary jjcn session: it reads the same configuration as the terminal interface and can be
continued with `jjcn resume <SESSION_ID>`.

## Starting it

```shell
jjcn acp
```

The client runs this command. The process speaks ACP version 1 as JSON-RPC 2.0 on its standard input and
output, one JSON message per line, until the client closes its standard input. Log lines go to standard error:
errors only, or what `RUST_LOG` asks for.

| Option | What it does |
| --- | --- |
| `--strict-config` | Fail at startup on a setting the configuration does not know. |
| `-c`, `--config <KEY>=<VALUE>` | Set one `config.toml` key for this process. May be repeated. |

## Signing in

Sign in once in a terminal before connecting a client:

```shell
jjcn login
```

The environment variable `CODEX_API_KEY`, set for the process, is used in place of a saved sign-in.

A client cannot sign in for you. With OpenAI's own endpoint and no sign-in, creating or opening a session and
sending a prompt fail with the ACP error `auth_required` (code `-32000`).

## Connecting a client

### Zed

Add jjcn as a custom agent server in Zed's `settings.json`:

```json
{
  "agent_servers": {
    "jjcn": {
      "type": "custom",
      "command": "<PATH_TO_JJCN>",
      "args": ["acp"],
      "env": {}
    }
  }
}
```

`<PATH_TO_JJCN>` is the full path of the `jjcn` program (`which jjcn` prints it). The key `jjcn` is the label
Zed shows in its agent panel.

### ZapNG

ZapNG starts the agents it knows by name. To make it start jjcn as its Codex agent, use either of these:

- A harness manifest. Put a file `warp-harness.json` in the directory `WARP_HARNESS_SIDECAR` names, and the
  `jjcn` program at `usr/local/bin/jjcn` under that directory:

  ```json
  {
    "schema_version": 1,
    "harness": "codex",
    "acp": { "program": "jjcn", "args": ["acp"] }
  }
  ```

- A program named `codex-acp` on ZapNG's `PATH` that runs `jjcn acp`, for example this script:

  ```shell
  #!/bin/sh
  exec <PATH_TO_JJCN> acp "$@"
  ```

ZapNG sets `CODEX_HOME` and `INITIAL_AGENT_MODE` for the process, and jjcn follows both.

### Any other client

Configure the client to run `jjcn acp` as a stdio agent.

## What a client can do

### Methods

| Method | Support |
| --- | --- |
| `initialize` | Answers with protocol version 1 and the capabilities below. |
| `session/new` | Starts a session in the given `cwd`, with the client's `mcpServers` and `additionalDirectories`. Returns `modes` and `configOptions`. |
| `session/load` | Opens a stored session and replays its history as `session/update` notifications before answering. |
| `session/resume` | Opens a stored session without replaying it. |
| `session/list` | Lists stored sessions, newest first, for one `cwd` when given; paged with `cursor`. |
| `session/close` | Stops the session's turn and releases the session. |
| `session/prompt` | Runs one turn. Answered with `end_turn` when the turn completes and `cancelled` when it was cancelled. |
| `session/cancel` | Interrupts the running turn. Prompts still waiting in line are answered `cancelled`. |
| `session/set_mode` | Selects a permission mode. |
| `session/set_config_option` | Selects a value of a configuration option and returns all options. |
| `session/request_permission` | Sent by jjcn to the client when an action needs approval. |
| `_session/steering` | Extension: adds a message to the running turn. Announced as `_meta.steering.supported` in the `initialize` response. |

The session id is the id of the jjcn session, the one `jjcn resume <SESSION_ID>` takes.

A prompt that arrives while a turn is running waits and runs after it. `_session/steering` answers
`{"outcome": "injected"}` when the message joined the running turn, and `{"outcome": "promptRequired"}` when
no turn could take it; the client then sends the message as a prompt.

### Prompt content

Text, images, resource links and embedded text resources are accepted. A resource link reaches the model as
a Markdown link; an embedded text resource as a link followed by its text. Audio and embedded binary
resources are refused with `invalid_params`.

A system prompt passed with a session is accepted in `append` mode and added to jjcn's own instructions;
`override` mode is refused.

### Session updates

| Update | When |
| --- | --- |
| `agent_message_chunk` | The reply, streamed. |
| `agent_thought_chunk` | Reasoning summaries, streamed. |
| `tool_call`, `tool_call_update` | Every tool the agent uses: its title, kind, status, input (`rawInput`), locations and result. |
| `plan` | The agent's to-do list, each time it changes. |
| `usage_update` | Tokens in the context window, and the window's size. |
| `session_info_update` | The session's title, once jjcn has named it. |
| `current_mode_update`, `config_option_update` | The mode or an option changed. |
| `user_message_chunk` | The user's earlier messages, while `session/load` replays history. |

Tool calls carry the tool's name and input as the model wrote them. Their kind follows the tool:

| Tool | Kind | Title |
| --- | --- | --- |
| `Bash` | `execute` | the command |
| `Read` | `read` | `Read <FILE>`, with the file and line as location |
| `Edit`, `Write`, `NotebookEdit` | `edit` | the file, with one `diff` per changed hunk |
| `Grep`, `Glob`, `WebSearch` | `search` | the pattern or query |
| `WebFetch` | `fetch` | the address |
| MCP tools | `other` | `<SERVER>: <TOOL>`; the name is `mcp__<SERVER>__<TOOL>` and `rawInput` is `{server, tool, arguments}` |
| everything else | `other` | the tool's name; a subagent's description, a skill's name |

A shell command's output arrives as text content when the command ends. A client that declares
`terminal_output` in the `_meta` of its capabilities gets it live instead. It comes in the `_meta` of
`tool_call_update` (`terminal_info`, `terminal_output`, `terminal_exit`), with a `terminal` content block
naming the display.

`TodoWrite` is not shown as a tool call: its list is the `plan` update. A subagent appears as the one tool
call that started it; its own tool calls are not shown, but its approval requests are.

### Approvals

When a tool call needs approval, jjcn sends `session/request_permission` with the tool call and those of
these options the request offers:

| Option id | Kind | Meaning |
| --- | --- | --- |
| `allow_once` | `allow_once` | Yes, this time. |
| `allow_session` | `allow_always` | Yes, for the rest of the session. |
| `allow_rule` | `allow_always` | Yes, and always allow commands that start this way. |
| `allow_always` | `allow_always` | Yes, always (MCP tools). |
| `reject` | `reject_once` | No; the turn goes on and the agent is told. |
| `reject_and_stop` | `reject_once` | No, and stop the turn. |

The outcome `cancelled` stops the turn. Any answer that is not one of the offered option ids counts as `reject`.

### Questions from the agent

A question from the agent (`AskUserQuestion`) appears as agent text with its options numbered, and the
prompt ends. Your next message is the answer: an option's number or label, or any other text; a question
that takes several choices takes a list separated by commas. Answer several questions one per line, in order.

### Permission modes

Modes are offered both as ACP `modes` and as the configuration option `mode`.

| Mode id | What the agent may do |
| --- | --- |
| `read-only` | Read files. It asks before editing or running commands. |
| `workspace-write` | Edit and run commands inside the workspace. It asks you before going beyond it. |
| `agent` | As `workspace-write`, with requests beyond the workspace reviewed automatically instead of shown to you. |
| `agent-full-access` | Edit and run commands anywhere, with network access, without asking. |

A new session starts in the mode your jjcn settings give. Set the environment variable `INITIAL_AGENT_MODE`
to one of the ids above to start new sessions in that mode instead.

### Configuration options

| Option id | Category | Values |
| --- | --- | --- |
| `model` | `model` | The models jjcn offers for your account. |
| `reasoning_effort` | `thought_level` | The reasoning efforts the selected model supports. |
| `mode` | `mode` | The permission modes above. |
| `collaboration_mode` | `collaboration_mode` | `default` carries the work out; `plan` proposes a plan and changes nothing. |

Select a value between turns.

### MCP servers

MCP servers the client passes with a session are added to the ones jjcn has configured, for that session.
Stdio servers and HTTP servers are supported; SSE servers are refused. A server's name may contain letters,
digits, `_` and `-`.

## What is not supported

- ACP versions other than 1.
- Signing in or out through the client (`authenticate`, `logout`): use `jjcn login` and `jjcn logout`.
- The client's file system and terminal methods (`fs/*`, `terminal/*`): jjcn reads, writes and runs commands
  itself, so it does not see unsaved text in an editor buffer.
- Slash commands (`available_commands_update`).
- Forms and links an MCP server asks the user to fill in or open (MCP elicitation): they are declined.
- Audio in prompts.
- Deleting or forking sessions through the client.
