# Getting started with jjcn

jjcn (Jumbo Jet ClawCod NTR) is a coding agent in your terminal, with the models, sandbox and
settings of OpenAI's Codex CLI. It reads your Claude Code configuration (`CLAUDE.md`, rules,
skills, hooks, settings, subagents, MCP servers, plugins) where it is.

Build it first: [Installing and building](./install.md).

## First run

```shell
cd <PROJECT_DIR>
jjcn
```

`jjcn "<PROMPT>"` passes the first request on the command line. A first run asks up to three
questions:

1. **Wait for the latest version to be fetched?** Answer yes: the service refuses a build from
   source that reports its own version, `0.0.0`
   ([details](./claude-compat.md#the-version-reported-to-the-service)).
2. **Sign in.** **Sign in with ChatGPT** opens a browser; a login made with Codex counts. For ssh,
   a one-time code or an API key, see [Authentication](./authentication.md).
3. **Trust this folder?** **Trust and continue** lets the project's own settings apply
   (`.codex/config.toml`, hooks, command rules) and is saved, for the Git repository's root
   ([Project trust](./sandbox.md#project-trust)).

Then type a request and press Enter. Commit your work in Git before a larger task, so that you can
go back.

## The background server

A session ends when you close the interface. `jjcn --daemon` runs it in a shared background server
instead, started when needed: work goes on after you close the interface, and jjcn prints the
command that reconnects (`jjcn resume <SESSION_ID>`).

- The server needs a package, not a lone binary: [Installing and building](./install.md).
- `jjcn agents` shows the server's sessions.
- `jjcn app-server daemon start`, `restart`, `stop` and `version` manage it, as does `/daemon`.
- After a rebuild the server keeps its old copy until `jjcn app-server daemon update --from-cli`,
  which may interrupt running work.

Its state is in `~/.codex/jjcn-app-server-daemon`, apart from Codex's own server.

## The terminal interface

Press `?` in an empty input box for the keys as they are on your machine; `/keymap` changes them
and `/vim` turns on Vim keys.

| Key | Action |
| --- | --- |
| Enter | Send the message; while jjcn works, into the running turn |
| Tab | Queue the message for the end of the current turn |
| Ctrl+J, Shift+Enter, Alt+Enter | New line |
| Esc | Stop the current turn |
| Esc Esc | With an empty input box: go back to an earlier message and edit it ([Rewinding](./rewind.md)) |
| Ctrl+C | Stop the current turn; quit when idle. Twice within a second when jjcn does not respond: end it ([When jjcn ends](./long-running-work.md#when-jjcn-ends)) |
| Ctrl+D | Quit (with an empty input box) |
| Up, Down | Go through your earlier messages |
| Ctrl+R | Search your earlier messages |
| `@` | Search for a file and put its path into the message |
| `!` at the start of the line | Run the rest as a shell command of your own |
| Ctrl+V | Paste an image (or paste an image file's path) |
| Ctrl+G | Open the message in an external editor |
| Ctrl+T | Open the transcript; PageUp and PageDown scroll it, F3 finds text |
| Ctrl+O | Copy the last response |
| Ctrl+L | Clear the terminal |
| Alt+, and Alt+. (or Shift+Down and Shift+Up) | Less and more reasoning effort |
| Shift+Tab | While idle: next mode (Plan mode) |

`exit`, `quit`, `:q`, `:q!`, `:wq` or `:wq!` on a line of its own quits, also while a turn runs.

### Approvals

`/permissions` chooses how much jjcn may do without asking:

| Entry | jjcn may, without asking | The rest is decided by |
| --- | --- | --- |
| Ask for approval | read and edit files in the workspace, run commands there | you |
| Approve for me | the same | an automatic reviewer |
| Full Access | edit files anywhere, use the network | nothing is asked |
| Read Only | read files in the workspace | you |

An approval prompt lists its answers; choose with the arrow keys and Enter, or press the key:

| Key | Answer |
| --- | --- |
| `y` | Yes, proceed |
| `a` | Yes, and do not ask again for this command (or these files) in this session |
| `p` | Yes, and do not ask again for commands that start the same way |
| `n` or Esc | No, and tell jjcn what to do differently |

Claude Code's `PreToolUse` hooks and `permissions` rules are applied before each tool call
([Claude Code compatibility](./claude-compat.md#hooks)). More: [Permission modes](./permissions.md),
[Sandbox](./sandbox.md), [Command rules](./execpolicy.md).

### Slash commands

Type `/` to see them and go on typing to filter. [Slash commands](./slash_commands.md) has the full
list.

| Command | What it does |
| --- | --- |
| `/model` | Choose the model and its reasoning effort |
| `/permissions` | Choose what jjcn may do without asking |
| `/plan` | Switch to Plan mode |
| `/status` | Show the session's settings, id and token usage |
| `/init` | Create an `AGENTS.md` with instructions for this project |
| `/review` | Review your current changes |
| `/diff` | Show the Git diff, untracked files included |
| `/compact` | Summarise the conversation to free context |
| `/new` | Start a new conversation |
| `/resume`, `/fork` | Reopen a saved conversation, or branch off this one |
| `/rename` | Name the session |
| `/skills`, `/mcp`, `/hooks` | List skills, MCP tools, hooks |
| `/logout` | Sign out |
| `/quit`, `/exit` | Leave jjcn |

A skill or a Claude Code command is invoked as `/<skill-name> <arguments>`
(`~/.claude/commands/git/commit.md` is `/git:commit`); it takes the place of a built-in command
of the same name ([Skills](./skills.md)).

### Model

To keep a model and effort, set `model` and `model_reasoning_effort` in `~/.codex/config.toml`
([Configuration](./config.md)). Where Claude Code's settings set `effortLevel`, it is used instead
of `model_reasoning_effort`.

The model works with Claude Code's tools (`Bash`, `Read`, `Edit` and the rest), run through
Codex's sandbox, approvals and command rules: [Claude tool set](./claude-compat.md#claude-tool-set).

## The command line

`jjcn --help` lists everything; `jjcn <COMMAND> --help` explains one command.

| Command | What it does |
| --- | --- |
| `jjcn [PROMPT]` | Open the terminal interface |
| `jjcn exec <PROMPT>` (alias `e`) | Run one task without the interface: [Non-interactive mode](./exec.md) |
| `jjcn review` | Review code without the interface: `--uncommitted`, `--base <BRANCH>` or `--commit <SHA>` |
| `jjcn resume` | Choose a saved session of this directory (`--all`: of every directory) and continue it |
| `jjcn resume --last`, `jjcn resume <SESSION>` | Continue the most recent session, or one by id or name |
| `jjcn fork`, `jjcn fork --last`, `jjcn fork <SESSION>` | The same, as a new session that starts as a copy |
| `jjcn archive <SESSION>`, `jjcn unarchive <SESSION>` | Put a session away, bring it back |
| `jjcn delete <SESSION>` | Remove a session for good |
| `jjcn agents` | Browse the background server's sessions |
| `jjcn login`, `jjcn logout` | Sign in and out |
| `jjcn mcp` | Codex's MCP servers: `list`, `get`, `add`, `remove`, `login`, `logout` |
| `jjcn plugin` | Codex's plugins: `add`, `list`, `remove`, `marketplace` |
| `jjcn features` | Feature flags: `list`, `enable <FEATURE>`, `disable <FEATURE>` |
| `jjcn sandbox` | Run a command inside the sandbox |
| `jjcn app-server daemon` | Manage the background server |
| `jjcn doctor` | Check the installation, configuration, sign-in and connection |
| `jjcn completion <SHELL>` | Print a completion script: `bash` (the default), `zsh`, `fish`, `elvish`, `powershell` |

The MCP servers and plugins set up in Claude Code are read with no command.

Options go before the request or the command name, as in `jjcn -m <MODEL> "<PROMPT>"`:

| Option | Effect |
| --- | --- |
| `-m`, `--model <MODEL>` | The model to use |
| `-C`, `--cd <DIR>` | Work in this directory |
| `--add-dir <DIR>` | Make one more directory writable; may be repeated |
| `-i`, `--image <FILE>` | Attach images to the first request; several separated by commas |
| `-s`, `--sandbox <MODE>` | `read-only`, `workspace-write` or `danger-full-access` |
| `-a`, `--ask-for-approval <POLICY>` | `on-request` (the model decides when to ask) or `never` |
| `--approve-for-me` | Send approval requests to an automatic reviewer, with the `workspace-write` sandbox |
| `--dangerously-bypass-approvals-and-sandbox` | No approvals and no sandbox. Only for a machine that is isolated from the outside |
| `--search` | Let the model search the web |
| `-p`, `--profile <NAME>` | Also load `$CODEX_HOME/<NAME>.config.toml` on top of `config.toml` |
| `-c`, `--config <KEY>=<VALUE>` | Set one `config.toml` key for this run |
| `--enable <FEATURE>`, `--disable <FEATURE>` | Turn a feature flag on or off for this run |
| `--worktree` | Run the session in a new Git worktree that jjcn manages |
| `--agent <NAME>` | Run the session as that Claude Code subagent: its prompt, model, tools, memory and hooks; its `initialPrompt` is sent as the first turn, before any prompt given. Without it, the `agent` setting of Claude Code's settings files |
| `--agents <JSON>` | More Claude Code subagents for this run, as a JSON object of names to definitions (`{"reviewer": {"description": "...", "prompt": "..."}}`) |
| `--oss`, `--local-provider <PROVIDER>` | Use a local model through `lmstudio` or `ollama` |
| `--no-alt-screen` | Draw inline, so that the terminal keeps its scrollback |
| `--daemon` | Run the session in the shared background server |
| `--strict-config` | Stop when `config.toml` has a key this version does not know |

## Where things are kept

jjcn's home directory is `~/.codex`, shared with Codex. `CODEX_HOME` names another one, which must
exist.

| Path | What it holds |
| --- | --- |
| `~/.codex/config.toml` | Codex's settings: model, sandbox, approvals, the interface, MCP servers |
| `~/.codex/<NAME>.config.toml` | A profile, loaded with `--profile <NAME>` |
| `~/.codex/ccn-config.toml` | The settings only jjcn has. You create it yourself |
| `~/.codex/auth.json` | Your sign-in |
| `~/.codex/AGENTS.md` | Instructions for every project |
| `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` | Saved sessions, one file each |
| `~/.codex/archived_sessions/` | Archived sessions |
| `~/.codex/history.jsonl` | The messages you typed, for Up and Ctrl+R |
| `~/.codex/jjcn-app-server-daemon/` | The state of jjcn's background server |
| `<PROJECT_DIR>/AGENTS.md` | Instructions for one project |
| `<PROJECT_DIR>/.codex/config.toml` | Settings for one project, used only when it is trusted |

Claude Code's files are read where they are: `~/.claude/` (or the directory `CLAUDE_CONFIG_DIR`
names), `~/.claude.json`, and in a project `CLAUDE.md`, `.claude/` and `.mcp.json`
([What is read](./claude-compat.md#what-is-read)).

jjcn's own environment variables start with `CCN_`: `CCN_LANGUAGE` sets the interface's language
(English or `zh-CN`), as does `[ui] language` in `ccn-config.toml`.
