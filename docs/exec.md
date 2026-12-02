# Running jjcn without a person: `jjcn exec`

`jjcn exec` runs one task from start to end without the terminal interface. It reads a prompt,
works on it, prints the answer and exits. Use it in scripts, scheduled jobs and CI.

```bash
jjcn exec "<PROMPT>"
```

`jjcn e` is a short name for the same command.

Three things differ from the interactive program, and the rest of this page explains them:

- Nobody can answer a question, so jjcn never asks for approval. What the sandbox does not allow
  fails. See [Permissions](#permissions-when-nobody-can-answer).
- The answer goes to standard output and everything else to standard error, so the answer can be
  piped or saved. See [What is printed where](#what-is-printed-where).
- The working directory must be inside a Git repository, unless you pass `--skip-git-repo-check`.

## Where the prompt comes from

| You run | The prompt is |
| --- | --- |
| `jjcn exec "<PROMPT>"` | The argument |
| `<COMMAND> \| jjcn exec "<PROMPT>"` | The argument, with the piped text added after it as context |
| `<COMMAND> \| jjcn exec` | The piped text |
| `<COMMAND> \| jjcn exec -` | The piped text. The `-` says so in so many words |

When both an argument and piped text are given, jjcn sends the argument, an empty line, and then
the piped text between a `<stdin>` line and a `</stdin>` line. Piped text that is empty or only
white space is left out.

```bash
git diff --staged | jjcn exec "Describe this change in one paragraph."
```

Details that matter in scripts:

- **Standard input that stays open.** When standard input is not a terminal, jjcn reads it to its
  end before it starts, also when you gave the prompt as an argument. It prints
  `Reading additional input from stdin...` on standard error while it waits. If the program that
  starts jjcn leaves standard input open and sends nothing, as some CI runners and remote shells
  do, jjcn waits and never starts. Close it yourself: `jjcn exec "<PROMPT>" < /dev/null`.
- **No prompt at all.** With no argument and a terminal as standard input, jjcn prints
  `No prompt provided. Either specify one as an argument or pipe the prompt into stdin.` and
  exits with status 1. A piped prompt that is empty ends the same way, with
  `No prompt provided via stdin.`
- **Encoding.** Piped text must be UTF-8. A byte order mark at the start is removed. UTF-16 text
  with a byte order mark is converted. UTF-32 is refused.
- **Images.** `-i <IMAGE_FILE>` (or `--image`) attaches an image to the prompt. Several files are
  separated by commas, or the option is repeated. Before a subcommand the option takes every
  word that follows it as a file, so write the prompt first:
  `jjcn exec "<PROMPT>" -i <IMAGE_FILE>,<IMAGE_FILE_2>`.

## What is printed where

Without `--json`:

- **Standard error** gets the progress. First a header: the line `ClawCod NTR v<VERSION>`, the
  working directory, model, provider, approval policy, sandbox and session id. Then the prompt,
  each command with its output, file changes and diffs, MCP tool calls, web searches, plan
  updates, hook runs (`hook: <EVENT>`), warnings and errors, and at the end the number of tokens
  used.
- **Standard output** gets the model's final message, once, when the run has ended, and nothing
  else. So `jjcn exec "<PROMPT>" > <OUTPUT_FILE>` saves the answer alone.

One exception: when standard output and standard error are both a terminal, the final message is
shown once with the progress and is not printed a second time.

With `--json`, standard output carries events instead. See
[Events as JSON Lines](#events-as-json-lines---json).

### Exit status

| Status | Meaning |
| --- | --- |
| `0` | The run ended and the model gave its answer |
| `1` | The run failed or was interrupted: an error from the service that is not retried, a failed turn, Ctrl-C, a missing prompt, a directory outside a Git repository, a schema or rules file that cannot be read, a required MCP server that did not start, options that cannot be combined |
| `2` | The command line could not be parsed (an unknown option, a missing value) |

When a run fails, standard output stays empty (without `--json`) and the file of
`--output-last-message` gets no message. Ctrl-C does not kill the process at once: jjcn asks the
running turn to stop, then exits with status 1.

`--color <WHEN>` sets whether the progress is coloured: `always`, `never` or `auto` (the default,
which colours only when the stream is a terminal that supports it).

## Permissions when nobody can answer

Two settings decide what the model may do: the approval policy (when jjcn asks a person) and the
sandbox (what commands can touch). [sandbox.md](./sandbox.md) explains both in general. This
section says what is special in `jjcn exec`.

### The approval policy is `never`

`jjcn exec` sets the approval policy to `never`, whatever `approval_policy` in `config.toml` or a
`-c approval_policy=...` says. jjcn does not ask, and the model is told about a failure at once.
In practice:

- A command that needs something the sandbox does not allow fails, and the model sees the error.
- A request to run a command outside the sandbox is refused. Without a sandbox
  (`--sandbox danger-full-access`) there is nothing to leave, and the command runs.
- A question that an MCP server puts to the user (an elicitation) is cancelled.
- A tool that asks the user for input gets a refusal.
- What your own configuration asks about denies the call, since nobody can be asked: a Claude
  Code permission rule of the kind `ask`, a hook's `ask`, a command rule with the decision
  `prompt`. `--dangerously-approve-everything`, below, answers yes to these instead.

The one exception is automatic review, described under `--approve-for-me` below.

### The default sandbox

When neither `--sandbox` nor `sandbox_mode` in `config.toml` chooses a sandbox, the default
depends on whether jjcn has a saved trust decision for the project:

| Project | Default sandbox |
| --- | --- |
| No trust decision saved | `read-only`: commands may read files, not write them, and have no network |
| A trust decision saved in `config.toml` | `workspace-write`: commands may also write in the working directory and the temporary directories; no network unless `sandbox_workspace_write.network_access = true` |

This is where the code of jjcn differs from what the official Codex documentation says, which
names `read-only` as the default without this condition. A CI runner with a fresh home directory
has no saved decision, so it starts as `read-only`. In a script, always pass `--sandbox`, so that
the result does not depend on the machine.

### Options that widen it

| Option | Effect |
| --- | --- |
| `-s`, `--sandbox read-only` | Commands read, never write |
| `--sandbox workspace-write` | Commands also write in the working directory, the directories of `--add-dir` and the temporary directories |
| `--sandbox danger-full-access` | No sandbox. The approval policy stays `never`, so every command runs |
| `--approve-for-me` | The `workspace-write` sandbox, and requests that would go to a person go to an automatic reviewer, which approves or refuses them. It sets `approvals_reviewer = "auto_review"`, `approval_policy = "on-request"` and `sandbox_mode = "workspace-write"`. Cannot be combined with `--sandbox` or the option below |
| `--dangerously-approve-everything` | The option below, and a yes where a rule or a hook of your own asks before a call. For a run that must not stop: nothing is asked and nothing is refused for want of asking. Deny rules, `forbidden` rules and hooks that block still stop a call. Not available with `--remote` |
| `--dangerously-bypass-approvals-and-sandbox` | No sandbox and no approval, as `danger-full-access`, and the Git repository check is skipped too. Commands jjcn recognises as dangerous (`rm -rf`) run as well. Only for a machine that is itself a sandbox, such as a throwaway container or CI runner |

`--add-dir <DIR>` makes one more directory writable beside the working directory. It may be
repeated. To let commands in the `workspace-write` sandbox reach the network, add
`-c sandbox_workspace_write.network_access=true`.

Command rules still apply in every sandbox: see [execpolicy.md](./execpolicy.md).
`--ignore-rules` leaves out the user's and the project's `.rules` files for one run.

### The Git repository check

`jjcn exec` refuses to start outside a Git repository, with the message
`Not inside a trusted directory and --skip-git-repo-check was not specified.` and status 1. The
reason is that changes made inside a repository can be seen and undone with Git. Pass
`--skip-git-repo-check` when the directory is not a repository and you accept that.

### Project trust

A project's own configuration (`.codex/config.toml` in the repository) and the MCP servers it
defines are loaded only when the project is trusted. In a project that is not, jjcn prints a
warning on standard error and goes on without them.

`--trust` saves the project as trusted in the user's `config.toml`, for this run and all later
ones. Know what it allows before you use it: a project's MCP servers are programs that run
outside the sandbox.

- The trust is saved also with `--ephemeral`.
- A project that is marked as untrusted stays so: jjcn exits with an error, and the mark has to be
  changed first.
- `--trust` cannot be combined with `--ignore-user-config`.

What trust means for the Claude Code files of a project is in
[Claude Code configuration in these runs](#claude-code-configuration-in-these-runs).

## Output for programs

### The final message in a file: `--output-last-message`

`-o <OUTPUT_FILE>` (or `--output-last-message <OUTPUT_FILE>`) writes the model's final message
to a file. The message is still printed on standard output. The file is opened before the run
starts and written when it ends. If the run ends without a final message, the file is left empty
and a warning says so.

### A final message of a fixed shape: `--output-schema`

`--output-schema <SCHEMA_FILE>` gives the model a JSON Schema, and the final message is then a
JSON document of that shape. A schema file that cannot be read, or is not valid JSON, ends the
run with status 1 before anything is sent.

A small schema, saved as `<SCHEMA_FILE>`:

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

`<OUTPUT_FILE>` then holds one JSON object, for example
`{"verdict":"fail","problems":["docs/setup.md does not exist"]}`.

### Events as JSON Lines: `--json`

With `--json`, standard output is a stream of JSON objects, one on each line, written as things
happen. The final message is not printed apart: it is the last `agent_message` item. Each object
has a `type`:

| `type` | When | Other fields |
| --- | --- | --- |
| `thread.started` | First, once | `thread_id`, the session id that `jjcn exec resume` takes |
| `turn.started` | The prompt was sent | none |
| `item.started` | A command, tool call, file change, web search or plan began | `item` |
| `item.updated` | A plan changed | `item` |
| `item.completed` | An item ended, well or badly | `item` |
| `turn.completed` | The run ended well | `usage` with `input_tokens`, `cached_input_tokens`, `cache_write_input_tokens`, `output_tokens`, `reasoning_output_tokens`: the session's totals so far |
| `turn.failed` | The run failed | `error` with `message` |
| `error` | An error from the service that is not retried | `message` |

An `item` has an `id` (`item_0`, `item_1`, ...), a `type` and the fields of that type:

| Item `type` | Fields |
| --- | --- |
| `agent_message` | `text`: a message from the model. With `--output-schema`, the last one is the JSON document |
| `reasoning` | `text`: a summary of the model's reasoning |
| `command_execution` | `command`, `aggregated_output`, `exit_code` (`null` while it runs), `status`: `in_progress`, `completed`, `failed` or `declined` |
| `file_change` | `changes`, a list of `path` and `kind` (`add`, `delete`, `update`); `status`: `in_progress`, `completed` or `failed` |
| `mcp_tool_call` | `server`, `tool`, `arguments`, `result`, `error`, `status`: `in_progress`, `completed` or `failed` |
| `collab_tool_call` | A call to a subagent tool: `tool`, `sender_thread_id`, `receiver_thread_ids`, `prompt`, `agents_states`, `status` |
| `web_search` | `id`, `query`, `action`, and `results` when there are any |
| `todo_list` | `items`, a list of `text` and `completed`: the model's plan |
| `error` | `message`: a warning or another problem that did not end the run |

Messages and reasoning appear only as `item.completed`. Hook runs are not in the stream. A run
that lists one directory and answers looks like this (the values are examples):

```json
{"type":"thread.started","thread_id":"<SESSION_ID>"}
{"type":"turn.started"}
{"type":"item.started","item":{"id":"item_0","type":"command_execution","command":"<COMMAND>","aggregated_output":"","exit_code":null,"status":"in_progress"}}
{"type":"item.completed","item":{"id":"item_0","type":"command_execution","command":"<COMMAND>","aggregated_output":"Cargo.toml\nsrc\n","exit_code":0,"status":"completed"}}
{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"The directory holds Cargo.toml and src."}}
{"type":"turn.completed","usage":{"input_tokens":9120,"cached_input_tokens":8064,"cache_write_input_tokens":0,"output_tokens":41,"reasoning_output_tokens":0}}
```

Startup problems, such as the project trust warning, still go to standard error as plain text.

## Sessions: keeping, resuming and forking

Every run is saved as a session under `$CODEX_HOME/sessions` (`~/.codex/sessions` unless
`CODEX_HOME` is set), like an interactive one. `--ephemeral` runs without saving it. The session
id is in the header on standard error and in the `thread.started` event.

### Continue a session: `jjcn exec resume`

```bash
jjcn exec resume <SESSION_ID> "<PROMPT>"
jjcn exec resume --last "<PROMPT>"
```

- `<SESSION_ID>` is the id, or the session's name.
- `--last` takes the most recent session whose working directory is the current one. Add `--all`
  to take the most recent session of any directory.
- The prompt is an argument, or `-` to read it from standard input, or piped text when there is
  no argument. Here piped text is not added to an argument.
- `-i <IMAGE_FILE>` attaches images to this prompt.
- When no session matches, jjcn starts a new one with the prompt.

Each `jjcn exec resume` is a new start of the program and takes its permissions from its own
command line and `config.toml`. Pass the same `--sandbox` again if the first run had one. These
options are read only before the word `resume`: `-s`/`--sandbox`, `--approve-for-me`,
`-C`/`--cd`, `--add-dir`, `-p`/`--profile`, `--oss`, `--local-provider` and `--color`.

```bash
jjcn exec --sandbox workspace-write resume --last "Now fix the second problem too."
```

### Branch off a session: `jjcn exec fork`

```bash
jjcn exec fork <SESSION_ID> "<PROMPT>"
```

This copies the session, found by id or name in any directory, into a new session and sends the
prompt there. The old session stays as it was. Without a prompt the copy is made and jjcn exits;
then images, `-o`, `--output-schema` and `--ephemeral` are refused, since they need a prompt.

## Reviewing code: `jjcn exec review`

`jjcn exec review` runs a code review and prints its findings as the final message. `jjcn review`
runs the same review; of the options on this page it takes only `--trust`, `--strict-config`
and those in the table below. Say what to review with one of:

| Option | Reviews |
| --- | --- |
| `--uncommitted` | Staged, unstaged and untracked changes |
| `--base <BRANCH>` | The changes against that branch |
| `--commit <SHA>` | The changes of one commit. `--title <TITLE>` adds a title for the summary |
| `"<PROMPT>"` | What your instructions say. `-` reads them from standard input |

Only one of the four may be given. With none, jjcn exits with an error. With `jjcn exec review`,
`--json`, `-o` and the permission options work as above.

```bash
jjcn exec review --base main -o <OUTPUT_FILE> < /dev/null
```

## Authentication

`jjcn exec` uses the login saved by `jjcn login`, as the interactive program does. See
[authentication.md](./authentication.md).

For a run with an API key and no saved login, set the environment variable `CODEX_API_KEY`. In
`jjcn exec` and `jjcn review` it comes before any saved login. The interactive program does not
read it.

```bash
CODEX_API_KEY="$(<COMMAND_THAT_PRINTS_THE_KEY>)" jjcn exec "<PROMPT>" < /dev/null
```

Keep the key away from code you do not control. Every command the model runs, and every build
script and test those commands start, can read the environment of the step it runs in. So set
`CODEX_API_KEY` for the one step that runs jjcn, not for the whole job, and take it from the CI
system's secret store. Never write the key into a file of the repository.

## Examples

### In a script

This script writes release notes from the commits since the last tag. It gives no write access,
keeps the progress in a log and stops when jjcn fails.

```bash
#!/usr/bin/env bash
set -euo pipefail

last_tag="$(git describe --tags --abbrev=0)"

if ! git log --oneline "${last_tag}..HEAD" |
  jjcn exec --sandbox read-only --ephemeral \
    "Write release notes in Markdown from these commits. Group them by kind of change." \
    > "<OUTPUT_FILE>" 2> "<LOG_FILE>"; then
  echo "jjcn failed, see <LOG_FILE>" >&2
  exit 1
fi
```

The commits arrive as piped text, so standard input ends by itself and needs no `< /dev/null`.

To read single values from a run, use `--json` and a JSON tool:

```bash
jjcn exec --json "<PROMPT>" < /dev/null |
  jq -r 'select(.type == "item.completed" and .item.type == "agent_message") | .item.text'
```

### In a CI workflow

A GitHub Actions job that reviews a pull request against its base branch and keeps the review
as a file. `CODEX_API_KEY` is a secret you add to the repository's settings; the step that runs
jjcn is the only one that gets it.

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

      # Install jjcn here and put it on the PATH: see docs/install.md.

      - name: Review the changes
        env:
          CODEX_API_KEY: ${{ secrets.CODEX_API_KEY }}
        run: |
          jjcn exec --sandbox read-only --ephemeral \
            review --base "origin/${{ github.base_ref }}" \
            -o review.md < /dev/null

      - uses: actions/upload-artifact@v4
        with:
          name: review
          path: review.md
```

The job fails when jjcn exits with status 1. On a fresh runner the default sandbox would be
`read-only` anyway; the option makes it certain.

## Claude Code configuration in these runs

jjcn reads Claude Code's files in `jjcn exec` as it does in the interactive program:
`CLAUDE.md` and `AGENTS.md`, rules, skills, hooks, settings, subagents and MCP servers.
[claude-compat.md](./claude-compat.md) has the full comparison. What differs when nobody attends:

- **Instruction files.** `AGENTS.md` and `CLAUDE.md` are read as usual
  ([agents_md.md](./agents_md.md)). A project's instruction files, subagents and memory are left
  out only in a project marked as untrusted.
- **Hooks.** Hooks run, and each run shows as a `hook: <EVENT>` line on standard error. A hook
  can tell that no person is there: jjcn sets `CLAUDE_CODE_ENTRYPOINT` to `sdk-cli` in its
  environment, as Claude Code does for `claude -p` (it is `cli` in the interactive program). The
  user's own hooks run without more. A project's hooks run only once each has been trusted,
  which is done in the interactive program with `/hooks`. A run that has to use hooks nobody
  trusted there can pass `--dangerously-bypass-hook-trust`, which runs every enabled hook for
  that one run. Use it only where you have checked where the hooks come from.
- **Permission rules.** An `allow` or `deny` rule of Claude Code's settings works as usual. An
  `ask` rule denies, as said above.
- **MCP servers.** A server of a project's `.mcp.json` that nobody has approved is never started
  in a run without a person. Approve it in the interactive program first, or in the user's own
  settings. A project's own settings files approve its servers only in a trusted project. An
  enabled server with `required = true` in `config.toml` that fails to start ends the run with
  status 1.
- **Skills.** Skills are loaded and the model may use them ([skills.md](./skills.md)). Writing
  `/<SKILL_NAME>` at the start of the prompt does not expand the skill, as it does in the
  interactive program: slash commands belong to the terminal interface
  ([slash_commands.md](./slash_commands.md)).
- **The version reported to the service.** The interactive program looks up the latest official
  Codex release at each start and records it in `[version]` of `$CODEX_HOME/ccn-config.toml`. A
  run without a terminal reports the recorded version and looks nothing up. When nothing is
  recorded and the build has no version of its own (a build from source), the start waits for
  the lookup, 15 seconds at most. On a CI machine, set `override` in `[version]` to skip this.

Claude Code's own options for `claude -p` (`--output-format`, `--max-turns`,
`--append-system-prompt` and the like) do not exist in `jjcn exec`. Its counterparts are `--json`,
whose events have Codex's shape, and `--output-schema`.

## All options

Options marked "anywhere" may stand before or after `resume`, `fork` and `review`. The others
are read only directly after `jjcn exec`, before a subcommand.

| Option | Where | What it does |
| --- | --- | --- |
| `--json` | anywhere | Events as JSON Lines on standard output |
| `-o`, `--output-last-message <OUTPUT_FILE>` | anywhere | Also write the final message to a file |
| `--output-schema <SCHEMA_FILE>` | anywhere | JSON Schema for the final message |
| `--color <WHEN>` | before | `always`, `never` or `auto` (default) |
| `-s`, `--sandbox <MODE>` | before | `read-only`, `workspace-write` or `danger-full-access` |
| `--approve-for-me` | before | `workspace-write` sandbox with automatic review of approval requests |
| `--dangerously-bypass-approvals-and-sandbox` | anywhere | No sandbox, no approval, no Git repository check |
| `--dangerously-approve-everything` | anywhere | The same, and a yes where your own rules and hooks ask |
| `--dangerously-bypass-hook-trust` | anywhere | Run enabled hooks that have not been trusted, for this run |
| `--skip-git-repo-check` | anywhere | Allow a working directory outside a Git repository |
| `--trust` | anywhere | Save the project as trusted |
| `--ephemeral` | anywhere | Do not save the session |
| `--ignore-user-config` | anywhere | Do not load `$CODEX_HOME/config.toml`. The saved login is still used |
| `--ignore-rules` | anywhere | Do not load the user's and the project's `.rules` files |
| `--strict-config` | anywhere | Exit with an error when `config.toml` has a key this version does not know |
| `-m`, `--model <MODEL>` | anywhere | The model for this run |
| `-c`, `--config <KEY>=<VALUE>` | anywhere | Set one `config.toml` key for this run. The key may be dotted (`sandbox_workspace_write.network_access=true`); the value is read as TOML, or as plain text when it is not valid TOML. May be repeated. See [config.md](./config.md) |
| `-p`, `--profile <NAME>` | before | Put `$CODEX_HOME/<NAME>.config.toml` on top of the user's `config.toml` |
| `--oss` | before | Use a local model provider |
| `--local-provider <PROVIDER>` | before | Which local provider: `lmstudio` or `ollama` |
| `-C`, `--cd <DIR>` | before | The working directory of the run |
| `--add-dir <DIR>` | before | One more writable directory. May be repeated |
| `-i`, `--image <IMAGE_FILE>` | before, and after `resume` or `fork` | Attach images to the prompt |
| `--worktree` | anywhere | Run in a new Git worktree that jjcn creates and manages. Not with `resume`, `review`, `--ephemeral` or `--ignore-user-config` |
| `--remote <ADDRESS>` | anywhere | Send the prompt to an app server that is already running, in place of running the session in this process. `--remote-auth-token-env <VARIABLE>` names the environment variable that holds the bearer token. Only a prompt, `resume <SESSION_ID>` with the id itself, `--json`, `-o` and `--color` work with it; the session is configured on the server |
| `--thread-source <SOURCE>` | anywhere | A label saved with a new or forked session that says what started it. The default is `user` |
| `--cyber-access-program <PROGRAM>` | anywhere | Experimental, for OpenAI's provider only: `standard`, `daybreak_blue` or `daybreak_red`. Not with `review` |

`resume` adds `--last` and `--all`. `review` adds `--uncommitted`, `--base`, `--commit` and
`--title`. `jjcn exec --help` prints the list of the build you have; its usage line still says
`codex exec`.
