# Running jjcn without a person: `jjcn exec`

`jjcn exec` (or `jjcn e`) runs one task without the terminal interface: it reads a prompt, works
on it, prints the answer and exits.

```bash
jjcn exec "<PROMPT>"
```

- Nobody can answer a question, so every request for approval is refused. See
  [Permissions](#permissions).
- The answer goes to standard output and the progress to standard error.
- The working directory must be inside a Git repository, unless you pass `--skip-git-repo-check`.

## The prompt

| You run | The prompt is |
| --- | --- |
| `jjcn exec "<PROMPT>"` | The argument |
| `<COMMAND> \| jjcn exec "<PROMPT>"` | The argument, an empty line, then the piped text between a `<stdin>` and a `</stdin>` line |
| `<COMMAND> \| jjcn exec` or `<COMMAND> \| jjcn exec -` | The piped text |

```bash
git diff --staged | jjcn exec "Describe this change in one paragraph."
```

- With a prompt argument, jjcn waits 3 seconds for a standard input that is not a terminal,
  then goes on without it. `< /dev/null` skips the wait.
- Without an argument, jjcn reads standard input to its end; a terminal or an empty input ends
  the run with status 1.
- Piped text is UTF-8, or UTF-16 with a byte order mark.
- Put `-i <IMAGE_FILE>` after the prompt: before it, the option takes every word that follows
  as a file.

## What is printed where

- **Standard error**: a header (version, working directory, model, provider, approval policy,
  sandbox, session id), then commands with their output, file changes, tool calls, hook runs and
  warnings.
- **Standard output**: the model's final message, once the run has ended.
  `jjcn exec "<PROMPT>" > <OUTPUT_FILE>` saves the answer alone.

When both streams are a terminal, the final message is shown once, with the progress.

| Exit status | Meaning |
| --- | --- |
| `0` | The run ended and the model gave its answer |
| `1` | The run failed or was interrupted (Ctrl-C stops the running turn first); standard output stays empty |
| `2` | The command line could not be parsed |

## Permissions

The approval policy and the sandbox come from `config.toml` and the options below, as in the
interactive program: see [Permission modes](./permissions.md) and [sandbox.md](./sandbox.md).
What differs here:

- A request for approval is refused at once, and the model is told.
- So is whatever your own `ask` rules, hooks that ask and `prompt` rules ask about.
- While the approval policy asks a person (the default, `on-request`), a warning at the start
  says so. `-c approval_policy=never` makes the model stop asking.
- A question an MCP server puts to the user is cancelled, and a tool that asks the user for
  input is refused.

Without `--sandbox` and without `sandbox_mode` in `config.toml`, the sandbox is `read-only` in a
project with no saved trust decision and `workspace-write` in one that has a decision. A fresh
CI runner has none, so pass `--sandbox` in scripts.

| Option | Effect |
| --- | --- |
| `-s`, `--sandbox <MODE>` | `read-only`, `workspace-write` (the working directory, `--add-dir` directories and temporary directories are writable) or `danger-full-access` (no sandbox) |
| `--approve-for-me` | `workspace-write`, with approval requests decided by a reviewer model. After repeated denials the run fails |
| `--dangerously-bypass-approvals-and-sandbox` | Full Access: no sandbox, approval policy `never`, no Git repository check. Your own `ask` rules, hooks that ask and `prompt` rules are still refused |
| `--dangerously-approve-everything` | Full Access, and a yes where your own rules and hooks ask |

Deny rules, `forbidden` rules ([execpolicy.md](./execpolicy.md)) and hooks that block stop a
call under every option. The network in `workspace-write` is opened with
`-c sandbox_workspace_write.network_access=true`.

### Project trust

A project's `.codex/config.toml` and the MCP servers it defines are loaded only in a trusted
project; elsewhere jjcn prints a warning and goes on without them.

`--trust` saves the project as trusted in the user's `config.toml`, also with `--ephemeral`; its
MCP servers then run outside the sandbox. In a project marked as untrusted it ends the run with
an error.

## Output for programs

`-o <OUTPUT_FILE>` also writes the final message to a file, which is left empty when the run
ends without one.

`--output-schema <SCHEMA_FILE>` makes the final message a JSON document that fits the JSON
Schema in that file:

```json
{
  "type": "object",
  "properties": {
    "verdict": { "type": "string", "enum": ["pass", "fail"] },
    "problems": { "type": "array", "items": { "type": "string" } }
  },
  "required": ["verdict", "problems"],
  "additionalProperties": false
}
```

```bash
jjcn exec "Check the README for broken internal links." \
  --output-schema <SCHEMA_FILE> -o <OUTPUT_FILE> < /dev/null
```

### Events as JSON Lines: `--json`

With `--json`, standard output is one JSON object per line, written as things happen. The final
message is the last `agent_message` item. An interrupted run ends without `turn.completed` or
`turn.failed`.

| `type` | When | Other fields |
| --- | --- | --- |
| `thread.started` | First, once | `thread_id`, the session id |
| `turn.started` | The prompt was sent | none |
| `item.started` | A command, tool call, file change, web search or plan began | `item` |
| `item.updated` | A plan changed | `item` |
| `item.completed` | An item ended | `item` |
| `turn.completed` | The run ended well | `usage`: `input_tokens`, `cached_input_tokens`, `cache_write_input_tokens`, `output_tokens`, `reasoning_output_tokens`: the session's totals so far |
| `turn.failed` | The run failed | `error` with `message` |
| `error` | An error from the service | `message` |

An `item` has an `id` (`item_0`, `item_1`, ...), a `type` and the fields of that type:

| Item `type` | Fields |
| --- | --- |
| `agent_message` | `text`, and `phase` when the model gives one |
| `reasoning` | `text`, a summary of the model's reasoning |
| `command_execution` | `command`, `aggregated_output`, `exit_code` (`null` while it runs), `status`: `in_progress`, `completed`, `failed` or `declined` |
| `file_change` | `changes`, a list of `path` and `kind` (`add`, `delete`, `update`); `status`: `in_progress`, `completed` or `failed` |
| `mcp_tool_call` | `server`, `tool`, `arguments`, `result`, `error`, `status`: `in_progress`, `completed` or `failed` |
| `collab_tool_call` | A subagent tool: `tool`, `sender_thread_id`, `receiver_thread_ids`, `prompt`, `agents_states`, `status` |
| `web_search` | `call_id`, `query`, `action`, and `results` when there are any |
| `todo_list` | `items`, a list of `text` and `completed` |
| `error` | `message`, a problem that did not end the run |

```bash
jjcn exec --json "<PROMPT>" < /dev/null |
  jq -r 'select(.type == "item.completed" and .item.type == "agent_message") | .item.text'
```

## Sessions

Every run is saved under `$CODEX_HOME/sessions` (`~/.codex/sessions` by default) unless
`--ephemeral` is given. The session id is in the header and in the `thread.started` event.

```bash
jjcn exec resume <SESSION_ID> "<PROMPT>"
jjcn exec resume --last "<PROMPT>"
jjcn exec fork <SESSION_ID> "<PROMPT>"
```

- `<SESSION_ID>` is the id or the session's name. `resume` finds a name, and `--last` the most
  recent session, among the sessions of the working directory; `--all` looks in every directory.
  When none matches, it starts a new session; an unknown id is an error.
- `resume` keeps the session's saved approval policy and sandbox unless the command line sets
  them again.
- `fork` copies a session of any directory into a new one and leaves the old one as it was. It
  keeps only the approval policy: the sandbox is the one a new run would get. Without a prompt it
  only makes the copy, and takes no images, `-o`, `--output-schema` or `--ephemeral`.
- Piped text is the prompt of `resume` when there is no argument, and of `fork` only for `-`. It is
  not added to an argument here.

## Reviewing code: `jjcn exec review`

`jjcn exec review` prints a code review as the final message; `jjcn review` is the same with
only `--trust`, `--strict-config` and the options below. Give exactly one of:

| Option | Reviews |
| --- | --- |
| `--uncommitted` | Staged, unstaged and untracked changes |
| `--base <BRANCH>` | The changes against that branch |
| `--commit <SHA>` | One commit. `--title <TITLE>` adds a title for the summary |
| `"<PROMPT>"` | What your instructions say. `-` reads them from standard input |

```bash
jjcn exec --sandbox read-only review --base main -o <OUTPUT_FILE> < /dev/null
```

## Authentication

`jjcn exec` uses the login saved by `jjcn login` ([authentication.md](./authentication.md)). The
environment variable `CODEX_API_KEY`, when set, comes before it:

```bash
CODEX_API_KEY="$(<COMMAND_THAT_PRINTS_THE_KEY>)" jjcn exec "<PROMPT>" < /dev/null
```

Every command the model runs can read that variable. In CI, set it for the step that runs jjcn
alone.

## Claude Code configuration

`CLAUDE.md`, rules, skills, hooks, settings, subagents and MCP servers are read as in the
interactive program ([claude-compat.md](./claude-compat.md)). What differs:

- Hooks see `CLAUDE_CODE_ENTRYPOINT=sdk-cli` (`cli` in the interactive program).
- A project's hooks run only once trusted with `/hooks` in the interactive program;
  `--dangerously-bypass-hook-trust` runs every enabled hook for one run.
- A server of a project's `.mcp.json` that nobody has approved is not started.
- An enabled MCP server with `required = true` that fails to start ends the run with status 1.
- `CLAUDE_CODE_MCP_STARTUP_WAIT_MS` sets how long the first turn waits, in milliseconds, for MCP
  servers that are not `required` and still starting; `0` waits for none.
- `/<SKILL_NAME>` in the prompt is not expanded; the model may still use the skill.
- A build from source with no version in `[version]` of `$CODEX_HOME/ccn-config.toml` waits up
  to 15 seconds at the start to look one up. Set `override` there to skip it.

## Options

Options marked ¹ are read only directly after `jjcn exec`, before `resume`, `fork` or `review`;
the others may stand anywhere. An option without a value is off by default.

| Option | Default | What it does |
| --- | --- | --- |
| `--json` | | Events as JSON Lines on standard output |
| `-o`, `--output-last-message <OUTPUT_FILE>` | | Also write the final message to a file |
| `--output-schema <SCHEMA_FILE>` | | JSON Schema for the final message. Not with `review` |
| `--color <WHEN>` ¹ | `auto` | Colour the progress: `always`, `never` or `auto` |
| `-s`, `--sandbox <MODE>` ¹ | see [Permissions](#permissions) | `read-only`, `workspace-write` or `danger-full-access` |
| `--approve-for-me` ¹ | | `workspace-write` with a reviewer model. Not with `--sandbox` or `--dangerously-bypass-approvals-and-sandbox` |
| `--dangerously-bypass-approvals-and-sandbox` | | Full Access |
| `--dangerously-approve-everything` | | Full Access, and a yes where your own rules and hooks ask |
| `--dangerously-bypass-hook-trust` | | Run enabled hooks that have not been trusted |
| `--skip-git-repo-check` | | Allow a working directory outside a Git repository |
| `--trust` | | Save the project as trusted. Not with `--ignore-user-config` |
| `--ephemeral` | | Do not save the session |
| `--ignore-user-config` | | Do not load `$CODEX_HOME/config.toml`. The saved login is still used |
| `--ignore-rules` | | Do not load the user's and the project's `.rules` files |
| `--strict-config` | | Exit with an error when `config.toml` has an unknown key |
| `-m`, `--model <MODEL>` | from `config.toml` | The model |
| `-c`, `--config <KEY>=<VALUE>` | | Set one `config.toml` key; the value is read as TOML, or as text when it is not valid TOML. May be repeated. See [config.md](./config.md) |
| `-p`, `--profile <NAME>` ¹ | | Put `$CODEX_HOME/<NAME>.config.toml` on top of the user's `config.toml` |
| `--oss` ¹ | | Use a local model provider |
| `--local-provider <PROVIDER>` ¹ | `oss_provider` of `config.toml` | `lmstudio` or `ollama` |
| `-C`, `--cd <DIR>` ¹ | the current directory | The working directory |
| `--add-dir <DIR>` ¹ | | One more writable directory. May be repeated |
| `-i`, `--image <IMAGE_FILE>` ¹ | | Attach images, separated by commas or by repeating the option. Also after `resume` and `fork` |
| `--worktree` | | Run in a new Git worktree that jjcn manages. Not with `resume`, `review`, `--ephemeral` or `--ignore-user-config` |
| `--agent <NAME>` ¹ | the `agent` setting | Run as that Claude Code subagent: its prompt, model, tools, memory and hooks. Its `initialPrompt` is sent first, before the prompt given, and stands in for a prompt when none is given |
| `--agents <JSON>` ¹ | | More Claude Code subagents, as a JSON object of names to definitions or the path of a file holding one. An invalid value ends the run with status 1 |
| `--remote <ADDRESS>` | | Send the prompt to a running app server. Only a prompt, `resume <SESSION_ID>` by id, `-m`, `-c model_reasoning_effort=<EFFORT>`, `--json`, `-o` and `--color` work with it |
| `--remote-auth-token-env <VARIABLE>` | | The environment variable that holds the bearer token for `--remote` |
| `--cloud` | | Run the session on Codex Cloud. `--env <ENV_ID>` names a saved Cloud environment. Needs a ChatGPT login. Not with `fork`, `review`, `--output-schema`, `--ephemeral`, `--trust`, `--ignore-rules`, `--thread-source`, `--cyber-access-program`, `--remote`, or the options for approvals, the sandbox, profiles, local models and worktrees |
| `--thread-source <SOURCE>` | `user` | A label saved with a new or forked session that says what started it |
| `--cyber-access-program <PROGRAM>` | | Experimental, OpenAI's provider only: `standard`, `daybreak_blue` or `daybreak_red`. Not with `review` |
| `resume --last` | | Take the most recent session |
| `resume --all` | | Look in every directory |
