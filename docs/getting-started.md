# Getting started with ccn

ccn (ClawCod NTR) is a coding agent that runs in your terminal. You type a request, and it reads
the files of your project, edits them and runs commands, asking for your approval where your
settings require it. It is a fork of OpenAI's Codex CLI, so it uses the models, sandbox and settings
of Codex. What it adds is that it reads the configuration you keep for Claude Code (`CLAUDE.md`,
rules, skills, hooks, settings, subagents, MCP servers, plugins) where Claude Code keeps it, with
nothing to convert. It can also give the model Claude Code's tools in place of Codex's.

The command is `ccn`. Some files and directories keep the name `codex` (`~/.codex`, the package's
`bin/codex`), because ccn shares them with Codex or takes them over from it.

ccn builds for macOS and Linux only.

## Install

ccn has no release yet, so you build it from source. With Rust installed, from the repository's
root:

```shell
cd codex-rs
eval "$(bash ../scripts/fetch-rusty-v8.sh)"
cargo build --release -p codex-cli --bin ccn
cargo build --release -p codex-code-mode-host
```

This gives you the binary `codex-rs/target/release/ccn`. [Installing & building](./install.md) has
the requirements and the details.

A lone binary can only run with `ccn --no-daemon` (see
[The background server](#the-background-server)). For the normal way of running, build a package
and link its entrypoint as `ccn` on your `PATH`.
The two ways to build one (`scripts/build_codex_package.py`, or `scripts/build-linux-package.sh` in
a container) are in the [README's Usage section](../README.md#usage).

Two commands are worth knowing after that:

- `ccn --version` prints the version of your build.
- `ccn update` does not update a build from source: ccn has no updater of its own. Build again, and
  then run `ccn app-server daemon update --from-cli` so that the background server uses the new
  build too.

## First run

```shell
cd <PROJECT_DIR>
ccn
```

You can also pass the first request on the command line: `ccn "<PROMPT>"`. On a first run ccn asks
a few questions, in this order when they apply:

1. **Which Codex version to report.** A build from source has the version `0.0.0`, which the service
   refuses for a ChatGPT account. ccn therefore looks up the latest official Codex release and
   reports that one. The first time, it asks whether to wait for the lookup; answer yes. Later
   starts use the saved value. See
   [The version reported to the service](./claude-compat.md#the-version-reported-to-the-service).
2. **Sign in.** Choose **Sign in with ChatGPT** to use your ChatGPT plan (a browser opens),
   **Sign in with Device Code** on a machine without a browser, or an API key for usage-based
   billing. From the shell, the same is done with `ccn login`, `ccn login --device-auth` and
   `printenv OPENAI_API_KEY | ccn login --with-api-key`. `ccn login status` shows the current state
   and `ccn logout` removes the stored credentials. ccn shares the sign-in with Codex: if you are
   signed in there, you are signed in here. Details: [Authentication](./authentication.md).
3. **Trust this folder?** Shown once for each project. **Trust and continue** lets the project's own
   settings apply (its `.codex/config.toml`, hooks and command rules) and saves the answer; the
   other choice is **Quit**. Inside a Git repository the answer applies to the repository's root.
   A folder you marked untrusted yourself shows **Open restricted** instead: it opens with those
   settings disabled (skills still load) and leaves the saved trust as it is. See
   [Project trust](./sandbox.md#project-trust).

Your Claude Code configuration needs no step at all: when `~/.claude` or the project's `.claude`
exist, they are read. To start once without any of it, run `CCN_CLAUDE_COMPAT=0 ccn`.

## The background server

By default `ccn` does not run your sessions inside the terminal interface. It starts a background
server, and the interface connects to it. Work therefore goes on after you close the interface, and
you can connect to it again later. This server is ccn's own, kept apart from Codex's, under
`~/.codex/ccn-app-server-daemon`.

- The first `ccn` installs and starts the server. This needs the package described under
  [Install](#install).
- `ccn --no-daemon` runs without it: the server then lives inside the interface and ends with it.
  Use this with a lone binary, or when the background server fails to start.
- Some options also make that one run work without the background server: `--oss`, `--profile`,
  `--search`, `--strict-config`, `--dangerously-bypass-hook-trust`, and `-c` for any key outside
  `features`.
- `ccn app-server daemon start`, `restart`, `stop` and `version` manage the server from the shell.
  Inside the interface, `/daemon` does the same.
- After you rebuild ccn, the running server keeps its old copy until
  `ccn app-server daemon update --from-cli`. The update may interrupt running work.

When you leave the interface while a session continues in the server, ccn prints the command that
reconnects to it (`ccn resume <SESSION_ID>`).

## Working in the terminal interface

### Sending a request

Type what you want in the input box at the bottom and press Enter. For a first try in a project you
do not know, ask it to explain the project. While ccn works you see its messages, the commands it
runs and the changes it makes.

- Enter while ccn is working sends your message into the running turn, to steer it.
- Tab queues the message instead: it is sent when the current turn ends.
- Esc stops the current turn. Ctrl+C does the same while ccn works, and quits when it is idle.
- Ctrl+J starts a new line (Shift+Enter and Alt+Enter too).

Commit your work in Git before a larger task, so that you can go back to it.

### Approvals

How much ccn may do without asking is set by two things: the sandbox, which limits what a command
can touch, and the approval policy, which decides when you are asked. `/permissions` lets you
choose between four entries:

| Entry | ccn may, without asking | Who decides the rest |
| --- | --- | --- |
| Ask for approval | read and edit files in the workspace, run commands there | you: you are asked before the network is used or a file elsewhere is edited |
| Approve for me | the same | an automatic reviewer, in your place |
| Full Access | edit files anywhere, use the network | nothing is asked |
| Read Only | read files in the workspace | you: you are asked before a file is edited or the network is used |

When ccn needs your approval, a prompt shows the command or the edit and a list of answers. Choose
one with the arrow keys and Enter, or press its key:

| Key | Answer |
| --- | --- |
| `y` | Yes, proceed |
| `a` | Yes, and do not ask again for this command (or these files) in this session |
| `p` | Yes, and do not ask again for commands that start the same way |
| `n` or Esc | No, and tell ccn what to do differently |

Not every answer is offered each time. From the command line, `--sandbox` and `--ask-for-approval`
set the same things (see [Options](#options)). [Sandbox](./sandbox.md) and
[Command rules](./execpolicy.md) explain both in full.

If you use Claude Code's hooks or permission rules, they take part here: a `PreToolUse` hook may
allow a tool call, ask about it or block it, and the Bash rules of `~/.claude/settings.json` become
command rules. See [Claude Code compatibility](./claude-compat.md#hooks).

### Files, images and shell commands

- **`@`** opens a file search. Type part of a name and choose a file; its path is put into your
  message.
- **Images**: paste one from the clipboard with Ctrl+V, or paste the path of an image file. It
  shows in the input box as `[Image #1]`. To start with images, use
  `ccn -i <IMAGE_FILE> "<PROMPT>"`; several files are separated by commas.
- **`!`** at the start of the line runs the rest as a shell command of your own, for example
  `!git status`. Its output is shown in the conversation.
- Ctrl+G opens the message in your external editor, which is better for a long one.
- A large paste is shown as `[Pasted Content <N> chars]` and sent in full.

### Slash commands

Type `/` to see the commands, and go on typing to filter the list. The ones a new user needs:

| Command | What it does |
| --- | --- |
| `/model` | Choose the model and its reasoning effort |
| `/permissions` | Choose what ccn may do without asking |
| `/status` | Show the session's settings and token usage |
| `/init` | Create an `AGENTS.md` with instructions for this project |
| `/review` | Review your current changes and report issues |
| `/diff` | Show the Git diff, untracked files included |
| `/compact` | Summarise the conversation to free space in the context |
| `/new` | Start a new conversation |
| `/resume`, `/fork` | Reopen a saved conversation, or branch off this one |
| `/skills` | List and use skills |
| `/mcp` | List the tools of your MCP servers |
| `/hooks` | View and manage hooks |
| `/keymap` | Change key bindings |
| `/quit`, `/exit` | Leave ccn |

The full list is in [Slash commands](./slash_commands.md).

ccn differs from Codex in two ways here:

- A skill is invoked as `/<skill-name> <arguments>`, as in Claude Code. This includes the skills
  under `~/.claude/skills` and the commands under `~/.claude/commands`
  (`git/commit.md` is `/git:commit`). A built-in command wins over a skill of the same name. See
  [Skills](./skills.md) and
  [the compatibility notes](./claude-compat.md#skills-slash-commands-and-invoking-them).
- `exit`, `quit`, `:q`, `:q!`, `:wq`, `:wq!`, `/exit` or `/quit` on a line of its own quits, also
  while a turn is running.

### Model and reasoning effort

`/model` opens a list of models, and then of the reasoning effort levels the chosen model offers.
Alt+, and Alt+. (or Shift+Down and Shift+Up) lower and raise the effort without opening the list.
From the command line, `ccn -m <MODEL>` starts with a given model. To keep a choice, set `model` and
`model_reasoning_effort` in `~/.codex/config.toml` ([Configuration](./config.md)).

When `config.toml` sets no reasoning effort, ccn takes `effortLevel` from Claude Code's settings as
the default.

`/plan` switches to Plan mode; Shift+Tab, while ccn is idle, goes from one mode to the next.

### Resuming and forking sessions

Every conversation is saved. To come back to one:

| Command | What it does |
| --- | --- |
| `ccn resume` | Choose from the sessions of the current directory |
| `ccn resume --all` | Choose from the sessions of every directory |
| `ccn resume --last` | Continue the most recent session |
| `ccn resume <SESSION_ID>` | Continue one session, by its id or its name |
| `ccn fork`, `ccn fork --last`, `ccn fork <SESSION_ID>` | The same choices, but as a new session that starts as a copy; the original stays as it is. `<SESSION_ID>` is the id here |

`/status` shows the id of the current session and `/rename` gives it a name.
`ccn archive <SESSION>`, `ccn unarchive <SESSION>` and `ccn delete <SESSION>` put a session away,
bring it back, or remove it for good; `<SESSION>` is an id or a name. `ccn agents` opens an
overview of all sessions, including those still running in the background server.

### Keys

Press `?` in an empty input box for the list as it is on your machine.

| Key | Action |
| --- | --- |
| Enter | Send the message |
| Tab | Queue the message while ccn is working |
| Ctrl+J | New line |
| Esc | Stop the current turn |
| Esc Esc | Edit your last message (with an empty input box) |
| Ctrl+C | Stop the current turn; quit when ccn is idle |
| Ctrl+D | Quit (with an empty input box) |
| Up, Down | Go through your earlier messages |
| Ctrl+R | Search your earlier messages |
| Ctrl+V | Paste an image |
| Ctrl+G | Open the message in an external editor |
| Ctrl+T | Open the transcript; PageUp and PageDown scroll it, F3 finds text |
| Ctrl+O | Copy the last response |
| Ctrl+L | Clear the terminal |
| Alt+, and Alt+. | Less and more reasoning effort |
| Shift+Tab | Change mode (Plan mode) |

`/keymap` changes any of these, and `/vim` turns on Vim keys in the input box.

## Claude Code's tool set

By default the model works with Codex's tools, and your Claude Code configuration is fitted to
them. ccn can instead offer the model Claude Code's own tools (`Bash`, `Read`, `Write`, `Edit`,
`Glob`, `Grep`, `WebFetch`, `WebSearch`, `TodoWrite`, `AskUserQuestion`, `Agent` and `Skill`).
Permission rules such as `Read(...)` and `Edit(...)`, the `tools` of subagents and the matchers of
hooks then match as they do in Claude Code.

It is off by default. To turn it on, create `~/.codex/ccn-config.toml` with:

```toml
[claude]
tools = true
```

The file is read at the start of a session. `CCN_CLAUDE_COMPAT=0` turns the tool set off again,
together with the rest of the compatibility. What each tool does and where it differs from Claude
Code is in [Claude tool set](./claude-compat.md#claude-tool-set).

## The command line

`ccn --help` lists everything, and `ccn <COMMAND> --help` explains one command.

### Commands

| Command | What it does |
| --- | --- |
| `ccn [PROMPT]` | Open the terminal interface, with an optional first request |
| `ccn exec <PROMPT>` (alias `e`) | Run one task without the interface, for scripts; see [Non-interactive mode](./exec.md) |
| `ccn review` | Run a code review without the interface: `--uncommitted`, `--base <BRANCH>` or `--commit <SHA>` |
| `ccn resume`, `ccn fork` | Continue or branch a saved session |
| `ccn agents` | Browse all sessions and switch between them |
| `ccn archive`, `ccn unarchive`, `ccn delete` | Put away, bring back or remove a saved session |
| `ccn login`, `ccn logout` | Sign in and out |
| `ccn mcp` | Manage MCP servers: `list`, `get`, `add`, `remove`, `login`, `logout` |
| `ccn plugin` | Manage Codex plugins: `add`, `list`, `remove`, `marketplace` |
| `ccn features` | Feature flags: `list`, `enable <FEATURE>`, `disable <FEATURE>` |
| `ccn sandbox` | Run a command inside the sandbox |
| `ccn app-server daemon` | Manage the background server |
| `ccn doctor` | Check the installation, configuration, sign-in and connection |
| `ccn completion <SHELL>` | Print a completion script for `bash` (the default), `zsh`, `fish`, `elvish` or `powershell` |

`ccn mcp` and `ccn plugin` manage what Codex's own configuration declares. The MCP servers and
plugins you set up in Claude Code are read in addition, with no command needed.

### Options

These go before the request or the command name, as in `ccn -m <MODEL> "<PROMPT>"`.

| Option | Effect |
| --- | --- |
| `-m`, `--model <MODEL>` | The model to use |
| `-C`, `--cd <DIR>` | Work in this directory instead of the current one |
| `--add-dir <DIR>` | Make one more directory writable; may be repeated |
| `-i`, `--image <FILE>` | Attach images to the first request |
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

ccn accepts only `on-request` and `never` for `--ask-for-approval`.

## Where things are kept

ccn's home directory is `~/.codex`, shared with Codex. Set `CODEX_HOME` to use another directory;
it must already exist.

| Path | What it holds |
| --- | --- |
| `~/.codex/config.toml` | Codex's settings: model, sandbox, approvals, the interface, MCP servers. Shared with Codex |
| `~/.codex/<NAME>.config.toml` | A profile, loaded with `--profile <NAME>` |
| `~/.codex/ccn-config.toml` | The settings only ccn has. You create it yourself |
| `~/.codex/auth.json` | Your sign-in. Shared with Codex |
| `~/.codex/AGENTS.md` | Instructions for every project |
| `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` | Saved sessions, one file each |
| `~/.codex/archived_sessions/` | Archived sessions |
| `~/.codex/history.jsonl` | The messages you typed, for Up and Ctrl+R |
| `~/.codex/ccn-app-server-daemon/` | The state of ccn's background server |
| `<PROJECT_DIR>/AGENTS.md` | Instructions for one project |
| `<PROJECT_DIR>/.codex/config.toml` | Settings for one project, used only when the project is trusted |

Claude Code's files are read where they are and never copied: `~/.claude/` (or the directory
`CLAUDE_CONFIG_DIR` names), `~/.claude.json`, and in a project `CLAUDE.md`, `.claude/` and
`.mcp.json`. [What is read](./claude-compat.md#what-is-read) lists each file and what it becomes.

Environment variables of ccn's own start with `CCN_`: `CCN_CLAUDE_COMPAT=0` turns the Claude Code
compatibility off, and `CCN_LANGUAGE` sets the interface's language (English or `zh-CN`), as does
`[ui] language` in `ccn-config.toml`.

## Where to go next

- [Authentication](./authentication.md): the ways to sign in, and using an API key.
- [Configuration](./config.md) and the [example configuration](./example-config.md): the keys of
  `config.toml`.
- [Sandbox](./sandbox.md) and [Command rules](./execpolicy.md): what ccn may do, and when it asks.
- [Non-interactive mode](./exec.md): `ccn exec` in scripts and CI.
- [Skills](./skills.md): writing and using skills.
- [Slash commands](./slash_commands.md): every command of the interface.
- [AGENTS.md](./agents_md.md): giving ccn instructions for a project.
- [Claude Code compatibility](./claude-compat.md): what is read from Claude Code's configuration
  and how each feature behaves.
