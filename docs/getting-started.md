# Getting started with ccn

ccn (ClawCod NTR) is a coding agent in your terminal, with the models, sandbox and settings of
OpenAI's Codex CLI. It reads your Claude Code configuration (`CLAUDE.md`, rules, skills, hooks,
settings, subagents, MCP servers, plugins) where it is.

Build it first: [Installing and building](./install.md).

## First run

```shell
cd <PROJECT_DIR>
ccn
```

`ccn "<PROMPT>"` passes the first request on the command line. A first run asks up to three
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

`CCN_CLAUDE_COMPAT=0 ccn` starts once without your Claude Code configuration.

## The background server

`ccn` runs your sessions in a background server and connects the interface to it: work goes on
after you close the interface, and ccn prints the command that reconnects
(`ccn resume <SESSION_ID>`).

- The server needs a package, not a lone binary: [Installing and building](./install.md).
- `ccn --no-daemon` runs the session inside the interface, and it ends with it. `--profile`,
  `--strict-config`, `--dangerously-bypass-hook-trust` and `-c` for a key outside `features` do
  the same for that run.
- `ccn agents` shows the server's sessions.
- `ccn app-server daemon start`, `restart`, `stop` and `version` manage it, as does `/daemon`.
- After a rebuild the server keeps its old copy until `ccn app-server daemon update --from-cli`,
  which may interrupt running work.

Its state is in `~/.codex/ccn-app-server-daemon`, apart from Codex's own server.

## The terminal interface

Press `?` in an empty input box for the keys as they are on your machine; `/keymap` changes them
and `/vim` turns on Vim keys.

| Key | Action |
| --- | --- |
| Enter | Send the message; while ccn works, into the running turn |
| Tab | Queue the message for the end of the current turn |
| Ctrl+J, Shift+Enter, Alt+Enter | New line |
| Esc | Stop the current turn |
| Esc Esc | With an empty input box: edit your last message |
| Ctrl+C | Stop the current turn; quit when idle |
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

`/permissions` chooses how much ccn may do without asking:

| Entry | ccn may, without asking | The rest is decided by |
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
| `n` or Esc | No, and tell ccn what to do differently |

Claude Code's `PreToolUse` hooks and `permissions` rules are applied before each tool call
([Claude Code compatibility](./claude-compat.md#hooks)). More: [Sandbox](./sandbox.md),
[Command rules](./execpolicy.md).

### Slash commands

Type `/` to see them and go on typing to filter. [Slash commands](./slash_commands.md) has the full
list.

| Command | What it does |
| --- | --- |
| `/model` | Choose the model and its reasoning effort |
| `/permissions` | Choose what ccn may do without asking |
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
| `/quit`, `/exit` | Leave ccn |

A skill or a Claude Code command is invoked as `/<skill-name> <arguments>`
(`~/.claude/commands/git/commit.md` is `/git:commit`); a built-in command of the same name wins
([Skills](./skills.md)).

### Model

To keep a model and effort, set `model` and `model_reasoning_effort` in `~/.codex/config.toml`
([Configuration](./config.md)). Without `model_reasoning_effort`, `effortLevel` of Claude Code's
settings is the default.

### Claude Code's tool set

The model works with Codex's tools. To give it Claude Code's instead (`Bash`, `Read`, `Write`,
`Edit`, `NotebookEdit`, `Glob`, `Grep`, `WebFetch`, `WebSearch`, `TodoWrite`, `AskUserQuestion`,
`Agent`, `Skill`), create `~/.codex/ccn-config.toml` with:

```toml
[claude]
tools = true
```

Permission rules such as `Read(...)`, the `tools` of subagents and the matchers of hooks then
match as in Claude Code: [Claude tool set](./claude-compat.md#claude-tool-set).

## The command line

`ccn --help` lists everything; `ccn <COMMAND> --help` explains one command.

| Command | What it does |
| --- | --- |
| `ccn [PROMPT]` | Open the terminal interface |
| `ccn exec <PROMPT>` (alias `e`) | Run one task without the interface: [Non-interactive mode](./exec.md) |
| `ccn review` | Review code without the interface: `--uncommitted`, `--base <BRANCH>` or `--commit <SHA>` |
| `ccn resume` | Choose a saved session of this directory (`--all`: of every directory) and continue it |
| `ccn resume --last`, `ccn resume <SESSION>` | Continue the most recent session, or one by id or name |
| `ccn fork`, `ccn fork --last`, `ccn fork <SESSION>` | The same, as a new session that starts as a copy |
| `ccn archive <SESSION>`, `ccn unarchive <SESSION>` | Put a session away, bring it back |
| `ccn delete <SESSION>` | Remove a session for good |
| `ccn agents` | Browse all sessions and switch between them |
| `ccn login`, `ccn logout` | Sign in and out |
| `ccn mcp` | Codex's MCP servers: `list`, `get`, `add`, `remove`, `login`, `logout` |
| `ccn plugin` | Codex's plugins: `add`, `list`, `remove`, `marketplace` |
| `ccn features` | Feature flags: `list`, `enable <FEATURE>`, `disable <FEATURE>` |
| `ccn sandbox` | Run a command inside the sandbox |
| `ccn app-server daemon` | Manage the background server |
| `ccn doctor` | Check the installation, configuration, sign-in and connection |
| `ccn completion <SHELL>` | Print a completion script: `bash` (the default), `zsh`, `fish`, `elvish`, `powershell` |

The MCP servers and plugins set up in Claude Code are read with no command.

Options go before the request or the command name, as in `ccn -m <MODEL> "<PROMPT>"`:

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
| `--worktree` | Run the session in a new Git worktree that ccn manages |
| `--oss`, `--local-provider <PROVIDER>` | Use a local model through `lmstudio` or `ollama` |
| `--no-alt-screen` | Draw inline, so that the terminal keeps its scrollback |
| `--no-daemon` | Run without the background server |
| `--strict-config` | Stop when `config.toml` has a key this version does not know |

## Where things are kept

ccn's home directory is `~/.codex`, shared with Codex. `CODEX_HOME` names another one, which must
exist.

| Path | What it holds |
| --- | --- |
| `~/.codex/config.toml` | Codex's settings: model, sandbox, approvals, the interface, MCP servers |
| `~/.codex/<NAME>.config.toml` | A profile, loaded with `--profile <NAME>` |
| `~/.codex/ccn-config.toml` | The settings only ccn has. You create it yourself |
| `~/.codex/auth.json` | Your sign-in |
| `~/.codex/AGENTS.md` | Instructions for every project ([AGENTS.md](./agents_md.md)) |
| `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` | Saved sessions, one file each |
| `~/.codex/archived_sessions/` | Archived sessions |
| `~/.codex/history.jsonl` | The messages you typed, for Up and Ctrl+R |
| `~/.codex/ccn-app-server-daemon/` | The state of ccn's background server |
| `<PROJECT_DIR>/AGENTS.md` | Instructions for one project |
| `<PROJECT_DIR>/.codex/config.toml` | Settings for one project, used only when it is trusted |

Claude Code's files are read where they are: `~/.claude/` (or the directory `CLAUDE_CONFIG_DIR`
names), `~/.claude.json`, and in a project `CLAUDE.md`, `.claude/` and `.mcp.json`
([What is read](./claude-compat.md#what-is-read)).

ccn's own environment variables start with `CCN_`: `CCN_LANGUAGE` sets the interface's language
(English or `zh-CN`), as does `[ui] language` in `ccn-config.toml`.
