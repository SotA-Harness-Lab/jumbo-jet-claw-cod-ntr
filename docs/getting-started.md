# Getting started with jjcn

jjcn (Jumbo Jet ClawCod NTR) is a coding agent that runs in your terminal. You type a request, and
it reads the files of your project, edits them and runs commands, asking for your approval where
your settings require it. It is built on ClawCod NTR, a fork of OpenAI's Codex CLI, so it uses the
models, sandbox and settings of Codex. It reads the configuration you keep for Claude Code
(`CLAUDE.md`, rules, skills, hooks, settings, subagents, MCP servers, plugins) where Claude Code
keeps it, with nothing to convert, and it can give the model Claude Code's tools in place of
Codex's. On top of that it changes how the agent itself works; those changes are described in
[jjcn refinements](./jjcn.md).

The command is `jjcn`. Some files and directories keep the name `codex` (`~/.codex`, the package's
`bin/codex`), because jjcn shares them with Codex or takes them over from it. Its own settings
file and environment variables still carry ClawCod NTR's name (`ccn-config.toml`, `CCN_`).

jjcn builds for macOS and Linux only.

## Install

jjcn has no release yet, so you build it from source. With Rust installed, from the repository's
root:

```shell
cd codex-rs
eval "$(bash ../scripts/fetch-rusty-v8.sh)"
cargo build --release -p codex-cli --bin jjcn
cargo build --release -p codex-code-mode-host
```

This gives you the binary `codex-rs/target/release/jjcn`. [Installing & building](./install.md) has
the requirements and the details.

This binary is enough for everyday use: copy or link it into a directory on your `PATH`. Only
the optional background server (see [The background server](#the-background-server)) needs a
complete package; [Installing and building](./install.md) shows the two ways to build one.

Two commands are worth knowing after that:

- `jjcn --version` prints the version of your build.
- `jjcn update` does not update a build from source: jjcn has no updater of its own. Build again;
  if you use the background server, then run `jjcn app-server daemon update --from-cli` so that
  it uses the new build too.

## First run

```shell
cd <PROJECT_DIR>
jjcn
```

You can also pass the first request on the command line: `jjcn "<PROMPT>"`. On a first run jjcn asks
a few questions, in this order when they apply:

1. **Which Codex version to report.** A build from source has the version `0.0.0`, which the service
   refuses for a ChatGPT account. jjcn therefore looks up the latest official Codex release and
   reports that one. The first time, it asks whether to wait for the lookup; answer yes. Later
   starts use the saved value. See
   [The version reported to the service](./claude-compat.md#the-version-reported-to-the-service).
2. **Sign in.** Choose **Sign in with ChatGPT** to use your ChatGPT plan (a browser opens; when
   jjcn runs over ssh, open the link on your own computer and paste the address the browser ends
   on back into jjcn), **Sign in with Device Code** to type a one-time code instead, or an API key
   for usage-based billing. From the shell, the same is done with `jjcn login`, `jjcn login --device-auth` and
   `printenv OPENAI_API_KEY | jjcn login --with-api-key`. `jjcn login status` shows the current state
   and `jjcn logout` removes the stored credentials. jjcn shares the sign-in with Codex: if you are
   signed in there, you are signed in here. Details: [Authentication](./authentication.md).
3. **Trust this folder?** Shown once for each project. **Trust and continue** lets the project's own
   settings apply (its `.codex/config.toml`, hooks and command rules) and saves the answer; the
   other choice is **Quit**. Inside a Git repository the answer applies to the repository's root.
   A folder you marked untrusted yourself shows **Open restricted** instead: it opens with those
   settings disabled (skills still load) and leaves the saved trust as it is. See
   [Project trust](./sandbox.md#project-trust).

Your Claude Code configuration needs no step at all: when `~/.claude` or the project's `.claude`
exist, they are read.

## The background server

A session runs inside the terminal interface and ends when you close it, as in Claude Code.

`jjcn --daemon` runs the session in a shared background server instead. The server is started if
it is not running, work goes on after you close the interface, and you can connect to it again
later. This server is jjcn's own, kept apart from Codex's and from ClawCod NTR's, under
`~/.codex/jjcn-app-server-daemon`.

- The server installs itself from a complete package, not from a lone binary; see
  [Installing and building](./install.md).
- `jjcn agents` shows the server's sessions.
- `jjcn app-server daemon start`, `restart`, `stop` and `version` manage the server from the shell.
  Inside the interface, `/daemon` does the same.
- After you rebuild jjcn, the running server keeps its old copy until
  `jjcn app-server daemon update --from-cli`. The update may interrupt running work.

When you leave the interface while a session continues in the server, jjcn prints the command that
reconnects to it (`jjcn resume <SESSION_ID>`).

## Working in the terminal interface

### Sending a request

Type what you want in the input box at the bottom and press Enter. For a first try in a project you
do not know, ask it to explain the project. While jjcn works you see its messages, the commands it
runs and the changes it makes.

- Enter while jjcn is working sends your message into the running turn, to steer it.
- Tab queues the message instead: it is sent when the current turn ends.
- Esc stops the current turn. Ctrl+C does the same while jjcn works, and quits when it is idle.
- If jjcn stops responding, press Ctrl+C twice within a second. When jjcn has not taken the
  second press two seconds later, it ends: the terminal is set back for the shell, jjcn prints
  how to resume the session, and the commands it started end with it
  ([When jjcn ends](./long-running-work.md#when-jjcn-ends)).
- Ctrl+J starts a new line (Shift+Enter and Alt+Enter too).

Commit your work in Git before a larger task, so that you can go back to it.

### Approvals

How much jjcn may do without asking is set by two things: the sandbox, which limits what a command
can touch, and the approval policy, which decides when you are asked. `/permissions` lets you
choose between four entries:

| Entry | jjcn may, without asking | Who decides the rest |
| --- | --- | --- |
| Ask for approval | read and edit files in the workspace, run commands there | you: you are asked before the network is used or a file elsewhere is edited |
| Approve for me | the same | an automatic reviewer, in your place |
| Full Access | edit files anywhere, use the network | nothing is asked |
| Read Only | read files in the workspace | you: you are asked before a file is edited or the network is used |

When jjcn needs your approval, a prompt shows the command or the edit and a list of answers. Choose
one with the arrow keys and Enter, or press its key:

| Key | Answer |
| --- | --- |
| `y` | Yes, proceed |
| `a` | Yes, and do not ask again for this command (or these files) in this session |
| `p` | Yes, and do not ask again for commands that start the same way |
| `n` or Esc | No, and tell jjcn what to do differently |

Not every answer is offered each time. From the command line, `--sandbox` and `--ask-for-approval`
set the same things (see [Options](#options)). [Permission modes](./permissions.md) shows the
modes at a glance; [Sandbox](./sandbox.md) and [Command rules](./execpolicy.md) explain both in
full.

If you use Claude Code's hooks or permission rules, they take part here: a `PreToolUse` hook may
allow a tool call, ask about it or block it, and the `permissions` rules of Claude Code's settings
files are checked before each tool call. See [Claude Code compatibility](./claude-compat.md#hooks).

### Files, images and shell commands

- **`@`** opens a file search. Type part of a name and choose a file; its path is put into your
  message.
- **Images**: paste one from the clipboard with Ctrl+V, or paste the path of an image file. It
  shows in the input box as `[Image #1]`. To start with images, use
  `jjcn -i <IMAGE_FILE> "<PROMPT>"`; several files are separated by commas.
- **`!`** at the start of the line runs the rest as a shell command of your own, for example
  `!git status`. Its output is shown in the conversation.
- Ctrl+G opens the message in your external editor, which is better for a long one.
- A large paste is shown as `[Pasted Content <N> chars]` and sent in full.

### Slash commands

Type `/` to see the commands, and go on typing to filter the list. The ones a new user needs:

| Command | What it does |
| --- | --- |
| `/model` | Choose the model and its reasoning effort |
| `/permissions` | Choose what jjcn may do without asking |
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
| `/quit`, `/exit` | Leave jjcn |

The full list is in [Slash commands](./slash_commands.md).

jjcn differs from Codex in two ways here:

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
From the command line, `jjcn -m <MODEL>` starts with a given model. To keep a choice, set `model` and
`model_reasoning_effort` in `~/.codex/config.toml` ([Configuration](./config.md)).

When `config.toml` sets no reasoning effort, jjcn takes `effortLevel` from Claude Code's settings as
the default.

`/plan` switches to Plan mode; Shift+Tab, while jjcn is idle, goes from one mode to the next.

### Resuming and forking sessions

Every conversation is saved. To come back to one:

| Command | What it does |
| --- | --- |
| `jjcn resume` | Choose from the sessions of the current directory |
| `jjcn resume --all` | Choose from the sessions of every directory |
| `jjcn resume --last` | Continue the most recent session |
| `jjcn resume <SESSION_ID>` | Continue one session, by its id or its name |
| `jjcn fork`, `jjcn fork --last`, `jjcn fork <SESSION_ID>` | The same choices, but as a new session that starts as a copy; the original stays as it is. `<SESSION_ID>` is the id here |

`/status` shows the id of the current session and `/rename` gives it a name.
`jjcn archive <SESSION>`, `jjcn unarchive <SESSION>` and `jjcn delete <SESSION>` put a session away,
bring it back, or remove it for good; `<SESSION>` is an id or a name. `jjcn agents` opens an
overview of the sessions in the background server.

### Keys

Press `?` in an empty input box for the list as it is on your machine.

| Key | Action |
| --- | --- |
| Enter | Send the message |
| Tab | Queue the message while jjcn is working |
| Ctrl+J | New line |
| Esc | Stop the current turn |
| Esc Esc | Go back to an earlier message and edit it (with an empty input box). The files the agent changed since can be put back too: see [Rewinding](./rewind.md) |
| Ctrl+C | Stop the current turn; quit when jjcn is idle. Twice, when jjcn does not respond: end it |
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

The model works with Claude Code's tools: `Bash`, `Read`, `Write`, `Edit`, `NotebookEdit`, `Glob`,
`Grep`, `WebFetch`, `WebSearch`, `TodoWrite`, `AskUserQuestion`, `Agent`, `Skill` and `LSP`.
Permission rules such as `Read(...)` and `Edit(...)`, the `tools` of subagents and the matchers of
hooks match as they do in Claude Code.

The tools are a layer over Codex: a command that `Bash` runs goes through Codex's sandbox,
approvals and command rules, and an edit by `Write` or `Edit` is applied and shown as Codex applies
a patch. The model also has the Codex tools that Claude Code has no counterpart for, such as the
tools for goals and memories and the MCP tools.

`Bash` has three parameters that Claude Code's tool does not have:

- `interactive: true` starts the command in a terminal that stays open, for a program that reads
  input while it runs (a REPL, a debugger, a command that asks a question). The call returns
  after about a second with the command's ID and the output so far. The model types into the
  program with `write_stdin`.
- `prefix_rule` proposes the leading words of a command as a
  [command rule](./execpolicy.md), so that later commands that start with them need no approval.
- `additional_permissions` asks for file or network access beyond the sandbox's while the
  command stays sandboxed. It is offered only where `features.exec_permission_approvals` is on.

A `Bash` command that is an `apply_patch` heredoc is not run as a command. jjcn applies it as a
patch, with the approval and the diff of an edit.

A turn without a shell is not offered the tools that need one (`Glob`, `Grep`, `WebFetch`).
A thread that jjcn starts with every tool switched off, such as the one that writes a recap
or a title, is offered none of these tools.

What each tool does and where it differs from Claude Code is in
[Claude tool set](./claude-compat.md#claude-tool-set).

## The command line

`jjcn --help` lists everything, and `jjcn <COMMAND> --help` explains one command.

### Commands

| Command | What it does |
| --- | --- |
| `jjcn [PROMPT]` | Open the terminal interface, with an optional first request |
| `jjcn exec <PROMPT>` (alias `e`) | Run one task without the interface, for scripts; see [Non-interactive mode](./exec.md) |
| `jjcn review` | Run a code review without the interface: `--uncommitted`, `--base <BRANCH>` or `--commit <SHA>` |
| `jjcn resume`, `jjcn fork` | Continue or branch a saved session |
| `jjcn agents` | Browse all sessions and switch between them |
| `jjcn archive`, `jjcn unarchive`, `jjcn delete` | Put away, bring back or remove a saved session |
| `jjcn login`, `jjcn logout` | Sign in and out |
| `jjcn mcp` | Manage MCP servers: `list`, `get`, `add`, `remove`, `login`, `logout` |
| `jjcn plugin` | Manage Codex plugins: `add`, `list`, `remove`, `marketplace` |
| `jjcn features` | Feature flags: `list`, `enable <FEATURE>`, `disable <FEATURE>` |
| `jjcn sandbox` | Run a command inside the sandbox |
| `jjcn app-server daemon` | Manage the background server |
| `jjcn doctor` | Check the installation, configuration, sign-in and connection |
| `jjcn completion <SHELL>` | Print a completion script for `bash` (the default), `zsh`, `fish`, `elvish` or `powershell` |

`jjcn mcp` and `jjcn plugin` manage what Codex's own configuration declares. The MCP servers and
plugins you set up in Claude Code are read in addition, with no command needed.

### Options

These go before the request or the command name, as in `jjcn -m <MODEL> "<PROMPT>"`.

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
| `--worktree` | Run the session in a new Git worktree that jjcn manages |
| `--oss`, `--local-provider <PROVIDER>` | Use a local model through `lmstudio` or `ollama` |
| `--no-alt-screen` | Draw inline, so that the terminal keeps its scrollback |
| `--daemon` | Run the session in the shared background server |
| `--strict-config` | Stop when `config.toml` has a key this version does not know |

jjcn accepts only `on-request` and `never` for `--ask-for-approval`.

## Where things are kept

jjcn's home directory is `~/.codex`, shared with Codex. Set `CODEX_HOME` to use another directory;
it must already exist.

| Path | What it holds |
| --- | --- |
| `~/.codex/config.toml` | Codex's settings: model, sandbox, approvals, the interface, MCP servers. Shared with Codex |
| `~/.codex/<NAME>.config.toml` | A profile, loaded with `--profile <NAME>` |
| `~/.codex/ccn-config.toml` | The settings only jjcn has. You create it yourself |
| `~/.codex/auth.json` | Your sign-in. Shared with Codex |
| `~/.codex/AGENTS.md` | Instructions for every project |
| `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` | Saved sessions, one file each |
| `~/.codex/archived_sessions/` | Archived sessions |
| `~/.codex/history.jsonl` | The messages you typed, for Up and Ctrl+R |
| `~/.codex/jjcn-app-server-daemon/` | The state of jjcn's background server |
| `<PROJECT_DIR>/AGENTS.md` | Instructions for one project |
| `<PROJECT_DIR>/.codex/config.toml` | Settings for one project, used only when the project is trusted |

Claude Code's files are read where they are and never copied: `~/.claude/` (or the directory
`CLAUDE_CONFIG_DIR` names), `~/.claude.json`, and in a project `CLAUDE.md`, `.claude/` and
`.mcp.json`. [What is read](./claude-compat.md#what-is-read) lists each file and what it becomes.

Environment variables of jjcn's own start with `CCN_`: `CCN_LANGUAGE` sets the interface's language
(English or `zh-CN`), as does `[ui] language` in `ccn-config.toml`.

## Where to go next

- [Authentication](./authentication.md): the ways to sign in, and using an API key.
- [Configuration](./config.md) and the [example configuration](./example-config.md): the keys of
  `config.toml`.
- [Sandbox](./sandbox.md) and [Command rules](./execpolicy.md): what jjcn may do, and when it asks.
- [Non-interactive mode](./exec.md): `jjcn exec` in scripts and CI.
- [Skills](./skills.md): writing and using skills.
- [Slash commands](./slash_commands.md): every command of the interface.
- [AGENTS.md](./agents_md.md): giving jjcn instructions for a project.
- [Permission modes](./permissions.md): the modes at a glance, and what jjcn changes in them.
- [jjcn refinements](./jjcn.md): what jjcn adds to the harness itself.
- [Claude Code compatibility](./claude-compat.md): what is read from Claude Code's configuration
  and how each feature behaves.
