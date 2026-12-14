# Running ccn without a person: `ccn exec`

`ccn exec` (or `ccn e`) runs one task without the terminal interface: it reads a prompt, works on
it, prints the answer and exits. Use it in scripts, scheduled jobs and CI.

```bash
ccn exec --sandbox read-only "<PROMPT>" < /dev/null > <OUTPUT_FILE>
```

- The answer goes to standard output and the progress to standard error.
- Nobody can approve anything: what would need an approval is refused.
- The working directory must be inside a Git repository, unless you pass
  `--skip-git-repo-check`.
- ccn first reads standard input to its end, unless it is a terminal. Where a CI runner or a
  remote shell leaves it open, ccn waits for ever; `< /dev/null` prevents that.

## The prompt

| You run | The prompt is |
| --- | --- |
| `ccn exec "<PROMPT>"` | The argument |
| `<COMMAND> \| ccn exec "<PROMPT>"` | The argument, an empty line, then the piped text between a `<stdin>` and a `</stdin>` line |
| `<COMMAND> \| ccn exec` or `<COMMAND> \| ccn exec -` | The piped text |

```bash
git diff --staged | ccn exec "Describe this change in one paragraph."
```

- Piped text is UTF-8; UTF-16 with a byte order mark is converted, UTF-32 is refused.
- `-i <IMAGE_FILE>` attaches images, several separated by commas. Write the prompt first:
  `ccn exec "<PROMPT>" -i <IMAGE_FILE>,<IMAGE_FILE_2>`.
- Without any prompt, ccn exits with status 1.

## Output

Standard error gets the settings of the run and its session id, the prompt, and what happens:
commands with their output, file changes, tool calls, hook runs (`hook: <EVENT>`), warnings, and
the number of tokens used.

Standard output gets the model's final message when the run has ended. When both are a terminal,
the message is shown once.

| Exit status | Meaning |
| --- | --- |
| `0` | The run ended and the model gave its answer |
| `1` | The run failed or was interrupted. Standard output stays empty |
| `2` | The command line could not be parsed |

| Option | Effect |
| --- | --- |
| `-o`, `--output-last-message <OUTPUT_FILE>` | Also write the final message to a file; it is left empty when the run gives none |
| `--output-schema <SCHEMA_FILE>` | The final message is a JSON document of this JSON Schema |
| `--json` | Standard output carries events as JSON Lines instead |
| `--color <WHEN>` | Colour the progress: `always`, `never` or `auto` (the default) |

```bash
ccn exec "Check the README for broken internal links." \
  --output-schema <SCHEMA_FILE> -o <OUTPUT_FILE> < /dev/null
```

### Events as JSON Lines

With `--json` each line of standard output is one object with a `type`. An interrupted run ends
without `turn.completed` or `turn.failed`.

| `type` | When | Other fields |
| --- | --- | --- |
| `thread.started` | First, once | `thread_id`, the session id that `ccn exec resume` takes |
| `turn.started` | The prompt was sent | none |
| `item.started` | A command, tool call, file change, web search or plan began | `item` |
| `item.updated` | A plan changed | `item` |
| `item.completed` | An item ended, well or badly | `item` |
| `turn.completed` | The run ended well | `usage` with `input_tokens`, `cached_input_tokens`, `cache_write_input_tokens`, `output_tokens`, `reasoning_output_tokens`: the session's totals so far |
| `turn.failed` | The run failed | `error` with `message` |
| `error` | An error from the service, also one that is retried: the run goes on until `turn.completed` or `turn.failed` | `message` |

An `item` has an `id` (`item_0`, `item_1`, ...), a `type` and the fields of that type:

| Item `type` | Fields |
| --- | --- |
| `agent_message` | `text`: a message from the model. The last one is the final message. `phase` when the model gives one |
| `reasoning` | `text`: a summary of the model's reasoning |
| `command_execution` | `command`, `aggregated_output`, `exit_code` (`null` while it runs), `status`: `in_progress`, `completed`, `failed` or `declined` |
| `file_change` | `changes`, a list of `path` and `kind` (`add`, `delete`, `update`); `status`: `in_progress`, `completed` or `failed` |
| `mcp_tool_call` | `server`, `tool`, `arguments`, `result`, `error`, `status`: `in_progress`, `completed` or `failed` |
| `collab_tool_call` | A call to a subagent tool: `tool`, `sender_thread_id`, `receiver_thread_ids`, `prompt`, `agents_states`, `status` |
| `web_search` | `call_id`, `query`, `action`, and `results` when there are any |
| `todo_list` | `items`, a list of `text` and `completed`: the model's plan |
| `error` | `message`: a warning or another problem that did not end the run |

Messages and reasoning appear only as `item.completed`. Hook runs are not in the stream, and
startup warnings still go to standard error as plain text.

```bash
ccn exec --json "<PROMPT>" < /dev/null |
  jq -r 'select(.type == "item.completed" and .item.type == "agent_message") | .item.text'
```

## Permissions

`ccn exec` takes `approval_policy` from `config.toml` (`on-request` when it is not set) and
refuses at once whatever would be asked of you: a command that asks to leave the sandbox, a
question from an MCP server or a tool, a Claude Code `ask` rule.

With a policy other than `never`, a warning on standard error says so;
`-c 'approval_policy="never"'` runs without it. [sandbox.md](./sandbox.md) explains the policies
and the sandbox.

Without `--sandbox` and `sandbox_mode`, the sandbox is `read-only` in a project with no saved
trust decision (a fresh CI runner) and `workspace-write` in one that has one. Pass `--sandbox` in
a script, so that the result does not depend on the machine.

| Option | Effect |
| --- | --- |
| `-s`, `--sandbox read-only` | Commands read, never write, and have no network |
| `--sandbox workspace-write` | Commands also write in the working directory, the directories of `--add-dir` and the temporary directories. `-c sandbox_workspace_write.network_access=true` adds the network |
| `--sandbox danger-full-access` | No sandbox |
| `--approve-for-me` | The `workspace-write` sandbox, and an automatic reviewer answers what would be asked. Not with `--sandbox` or the option below |
| `--dangerously-bypass-approvals-and-sandbox` | No sandbox, no approval and no Git repository check. Only for a throwaway container or CI runner |
| `--add-dir <DIR>` | One more writable directory. May be repeated |
| `--skip-git-repo-check` | Run outside a Git repository |
| `--ignore-rules` | Leave out the user's and the project's `.rules` files ([execpolicy.md](./execpolicy.md)) |
| `--trust` | Save the project as trusted in the user's `config.toml`, also with `--ephemeral`. Not with `--ignore-user-config` |

A project's `.codex/config.toml` and the MCP servers it defines are loaded only in a trusted
project; elsewhere ccn warns and goes on without them. These servers run outside the sandbox, so
know what `--trust` allows. In a project marked untrusted, `--trust` exits with an error.

## Sessions

A run is saved as a session under `$CODEX_HOME/sessions`, unless you pass `--ephemeral`. Its id is
printed at the start and is in the `thread.started` event.

```bash
ccn exec resume <SESSION> "<PROMPT>"
ccn exec resume --last "<PROMPT>"
ccn exec fork <SESSION> "<PROMPT>"
```

- `<SESSION>` is an id or a name.
- `resume` looks for a name, and for the most recent session with `--last`, in the current
  directory; `--all` adds the other directories. When none matches, a new session is started;
  an unknown id is an error.
- `fork` copies a session of any directory into a new one and sends the prompt there. Without a
  prompt it only makes the copy, and takes no images, `-o`, `--output-schema` or `--ephemeral`.
- Piped text is the prompt of `resume` when there is no argument, and of `fork` only for `-`.
- `resume` keeps the sandbox and the approval policy saved with the session; `fork` keeps only
  the approval policy. To change the sandbox, pass it before the word `resume` or `fork`:

  ```bash
  ccn exec --sandbox workspace-write resume --last "Now fix the second problem too."
  ```

## Reviewing code

`ccn exec review` runs a code review and prints its findings as the final message. Give one of:

| Option | Reviews |
| --- | --- |
| `--uncommitted` | Staged, unstaged and untracked changes |
| `--base <BRANCH>` | The changes against that branch |
| `--commit <SHA>` | The changes of one commit. `--title <TITLE>` adds a title for the summary |
| `"<PROMPT>"` | What your instructions say. `-` reads them from standard input |

```bash
ccn exec review --base main -o <OUTPUT_FILE> < /dev/null
```

`--output-schema` does not work with `review`. `ccn review` runs the same review and takes only
these options, `--trust` and `--strict-config`; others go before the word `review`, such as
`ccn -m <MODEL> review --uncommitted`.

## Authentication

`ccn exec` uses the login saved by `ccn login` ([authentication.md](./authentication.md)). The
environment variable `CODEX_API_KEY` comes before it; the interface does not read it:

```bash
CODEX_API_KEY="$(<COMMAND_THAT_PRINTS_THE_KEY>)" ccn exec "<PROMPT>" < /dev/null
```

Every command the model runs can read the environment of its step. Set the variable for the one
step that runs ccn, from the CI system's secret store.

## In a CI workflow

A GitHub Actions job that reviews a pull request against its base branch and keeps the review as
a file. The job fails when ccn exits with status 1.

```yaml
name: review
on: pull_request

permissions:
  contents: read

jobs:
  review:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
          persist-credentials: false

      # Build ccn here and put it on the PATH: see docs/install.md.

      - name: Review the changes
        env:
          CODEX_API_KEY: ${{ secrets.CODEX_API_KEY }}
        run: |
          ccn exec --sandbox read-only --ephemeral \
            review --base "origin/${{ github.base_ref }}" \
            -o review.md < /dev/null

      - uses: actions/upload-artifact@v4
        with:
          name: review
          path: review.md
```

## Claude Code configuration in these runs

ccn reads Claude Code's files in `ccn exec` as in the interface
([claude-compat.md](./claude-compat.md)). What differs when nobody attends:

- **Hooks** get `CLAUDE_CODE_ENTRYPOINT=sdk-cli`, as for `claude -p`. Your own hooks run; a
  project's hooks run once each has been trusted with `/hooks` in the interface.
  `--dangerously-bypass-hook-trust` runs every enabled hook for one run.
- **Permission rules**: `allow` and `deny` work as usual; an `ask` rule denies, unless the
  automatic reviewer answers it (`--approve-for-me`).
- **MCP servers**: a server of a project's `.mcp.json` that nobody has approved is not started.
  An enabled server with `required = true` in `config.toml` that fails to start ends the run with
  status 1.
- **Skills** are loaded, and `$<SKILL_NAME>` in the prompt attaches one. `/<SKILL_NAME>` is not
  expanded ([skills.md](./skills.md)).
- **Instruction files, subagents and memory** of a project are left out only in a project marked
  untrusted ([agents_md.md](./agents_md.md)).
- **The reported version**: a run without a terminal reports the version recorded in `[version]`
  of `$CODEX_HOME/ccn-config.toml`. When a build from source has none recorded, the start waits
  for the lookup, 15 seconds at most; set `override` there on a CI machine.

`claude -p`'s options (`--output-format`, `--max-turns`, `--append-system-prompt`) do not exist
here; the counterparts are `--json`, whose events have Codex's shape, and `--output-schema`.

## Other options

Options may stand before or after `resume`, `fork` and `review`, except `-s`, `--approve-for-me`,
`-C`, `--add-dir`, `-p`, `--oss`, `--local-provider` and `--color`, which go before them.

| Option | What it does |
| --- | --- |
| `-m`, `--model <MODEL>` | The model for this run |
| `-c`, `--config <KEY>=<VALUE>` | Set one `config.toml` key for this run; the value is read as TOML. May be repeated ([config.md](./config.md)) |
| `-p`, `--profile <NAME>` | Put `$CODEX_HOME/<NAME>.config.toml` on top of the user's `config.toml` |
| `-C`, `--cd <DIR>` | The working directory of the run |
| `--oss` | Use a local model; `--local-provider lmstudio` or `--local-provider ollama` says through which program |
| `--ignore-user-config` | Do not load `$CODEX_HOME/config.toml`. The saved login is still used |
| `--strict-config` | Exit with an error when `config.toml` has a key this version does not know |
| `--worktree` | Run in a new Git worktree that ccn manages. Not with `resume`, `review`, `--ephemeral` or `--ignore-user-config` |
| `--remote <ADDRESS>` | Send the prompt to an app server that is already running; `--remote-auth-token-env <VARIABLE>` names the variable that holds its bearer token. Only a prompt, `resume <SESSION_ID>`, `-m`, `-c model_reasoning_effort=<LEVEL>`, `--json`, `-o` and `--color` work with it |
| `--cloud`, `--env <ENV_ID>` | Open the session on Codex Cloud, in that saved environment. Needs a ChatGPT login. Not with `fork`, `review`, `--output-schema`, `--ephemeral`, or the options for the sandbox, profiles, local models and worktrees |
| `--thread-source <SOURCE>` | A label saved with a new or forked session that says what started it. The default is `user` |
| `--cyber-access-program <PROGRAM>` | Experimental, for OpenAI's provider: `standard`, `daybreak_blue` or `daybreak_red`. Not with `review` |
