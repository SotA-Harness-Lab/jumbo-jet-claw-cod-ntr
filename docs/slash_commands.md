# Slash commands

A slash command is a line that starts with `/` in the input box of the terminal interface. It
does something in `jjcn` itself (changes the model, starts a new conversation, shows a diff)
instead of being sent to the model as a message.

This page lists every command of this build, with its arguments, and says where `jjcn` differs
from OpenAI's Codex. `jjcn` also offers your skills and Claude Code's custom commands as
`/<name>`; see [Skills and custom commands](#skills-and-custom-commands).

## How to enter a command

1. Type `/` as the first character of the input. A popup opens above the input with the
   commands you can use now, each with a short description.
2. Keep typing to narrow the list. The popup shows names that are equal to what you typed
   first, then names that start with it. Matching ignores upper and lower case.
3. Pick a row with Up and Down (or Ctrl+P and Ctrl+N).
4. Press Enter to run the highlighted command, or Tab to complete its name in the input so
   that you can type arguments after it.

Other keys in the popup:

| Key | What it does |
| --- | --- |
| Tab | Completes the name and adds one space. `/skills` is the one exception: Tab opens it at once. |
| `/` | Completes the highlighted name, as Tab does. |
| Esc | Closes the popup and keeps what you typed. The popup stays closed until you change the name. |

You do not have to use the popup. A full line such as `/diff` or `/model --reasoning=high`
followed by Enter works the same way.

### Rules for the input line

- The `/` must be the first character of the first line. A line that starts with a space is
  an ordinary message.
- A name with a second `/` in it, such as `/usr/bin/env`, is not a command. It is sent as an
  ordinary message, so you can start a message with a path.
- A name that is neither a command nor a skill is not sent. `jjcn` prints
  `Unrecognized command '/<name>'` and leaves your text in the input.
- Command names are lower case and must be typed in full. Only the popup completes them.

### Arguments

Arguments follow the name after a space: `/review look for race conditions`. The commands
that accept arguments are marked in the lists below. Where the syntax shows options
(`--reasoning`, `--clear`), write the value after `=` or after a space, and put quotes around
a value with spaces. A bare `--` ends the options.

A command that takes no arguments runs only when it stands alone. If you type text after it
(`/status please`), the whole line goes to the model as an ordinary message.

If you already have a draft in the input, put the cursor at the start, type `/` and part of a
name, and press Tab or Enter. For a command that accepts arguments, the rest of the draft
becomes its arguments.

### While a turn is running

Some commands cannot run while the model is working. They are marked "No" in the column
"While a turn runs" of the [table](#all-built-in-commands). If you run one with Enter, `jjcn`
prints `'/<name>' is disabled while a task is in progress.` and does nothing.

To run a command after the current turn instead, press Tab (the default queue key) on the
finished line while the turn is running. The line is queued. `jjcn` reads a queued command only
when its turn comes, so its menu, or its error message, appears after the current turn ends.

`/exit` and `/quit` are never queued; see [Leaving jjcn](#leaving-jjcn).

### In a side conversation

Inside a side conversation (`/side`) only these commands work: `/agents`, `/copy`, `/daemon`,
`/diff`, `/export`, `/ide`, `/mention`, `/pwd`, `/raw`, `/rename`, `/status`, `/usage` and
`/warnings`. The popup leaves the others out until you type part of a name, and then shows
them as not available. Press Ctrl+C to return to the main conversation first. Skills invoked
as `/<name>` keep working.

## All built-in commands

The build has 64 command names. Three of them have a second spelling (`/pwd` and `/cwd`,
`/pets` and `/pet`, `/stop` and `/clean`), and two pairs of names do the same thing (`/exit`
and `/quit`, `/side` and `/btw`).

"Listed" says when the popup shows the command. A command that is not listed still runs when
you type its full name, unless the column says it does not exist in that case.

| Command | Section | While a turn runs | Listed |
| --- | --- | --- | --- |
| `/agents` | [Conversations](#conversations-and-sessions) | Yes | Always |
| `/approve` | [Model and permissions](#model-mode-and-permissions) | Yes | Always |
| `/apps` | [Tools](#tools-and-integrations) | Yes | Never; exists only with `features.apps` on and a ChatGPT sign-in |
| `/archive` | [Conversations](#conversations-and-sessions) | Yes, it stops the turn | Always |
| `/btw` | [Conversations](#conversations-and-sessions) | Yes | Only after you type part of its name |
| `/cd` | [Context](#context-and-working-directory) | No | Always |
| `/clear` | [Conversations](#conversations-and-sessions) | No | Always |
| `/compact` | [Context](#context-and-working-directory) | No | Always |
| `/config` | [Appearance](#appearance-and-input) | No | Always |
| `/copy` | [Changes and output](#changes-and-output) | Yes | Always; the command does not exist on Android |
| `/daemon` | [Tools](#tools-and-integrations) | Yes | Always |
| `/daybreak` | [Model and permissions](#model-mode-and-permissions) | Yes | Only with the OpenAI provider and a ChatGPT sign-in or an API key, or when Daybreak is on |
| `/debug-config` | [Status](#status-and-diagnostics) | Yes | Never |
| `/debug-m-drop` | [Status](#status-and-diagnostics) | No | Never |
| `/debug-m-update` | [Status](#status-and-diagnostics) | No | Never |
| `/delete` | [Conversations](#conversations-and-sessions) | No | Always |
| `/diff` | [Changes and output](#changes-and-output) | Yes | Always |
| `/exit` | [Conversations](#conversations-and-sessions) | Yes | Always |
| `/experimental` | [Model and permissions](#model-mode-and-permissions) | No | Always |
| `/export` | [Changes and output](#changes-and-output) | No | Always |
| `/feedback` | [Status](#status-and-diagnostics) | Yes | Always |
| `/fork` | [Conversations](#conversations-and-sessions) | No | Always |
| `/goal` | [Model and permissions](#model-mode-and-permissions) | Yes | Only with `features.goals` on; otherwise it does not exist |
| `/hooks` | [Tools](#tools-and-integrations) | Yes | Always |
| `/ide` | [Context](#context-and-working-directory) | Yes | Always |
| `/import` | [Context](#context-and-working-directory) | No | Always |
| `/init` | [Context](#context-and-working-directory) | No | Always |
| `/keymap` | [Appearance](#appearance-and-input) | No | Always |
| `/logout` | [Conversations](#conversations-and-sessions) | No | Always |
| `/mcp` | [Tools](#tools-and-integrations) | Yes | Always |
| `/memories` | [Context](#context-and-working-directory) | No | Always |
| `/mention` | [Context](#context-and-working-directory) | Yes | Always |
| `/model` | [Model and permissions](#model-mode-and-permissions) | Yes | Always |
| `/new` | [Conversations](#conversations-and-sessions) | No | Always |
| `/permissions` | [Model and permissions](#model-mode-and-permissions) | Yes | Always |
| `/pets` (`/pet`) | [Appearance](#appearance-and-input) | No | Always, as `/pets` |
| `/plan` | [Model and permissions](#model-mode-and-permissions) | No | Always |
| `/plugins` | [Tools](#tools-and-integrations) | Yes | Only with `features.plugins` on; otherwise it does not exist |
| `/presets` | [Appearance](#appearance-and-input) | Yes | Always |
| `/ps` | [Changes and output](#changes-and-output) | Yes | Always |
| `/pwd` (`/cwd`) | [Context](#context-and-working-directory) | Yes | Always, as `/pwd` |
| `/quit` | [Conversations](#conversations-and-sessions) | Yes | Only after you type part of its name |
| `/raw` | [Changes and output](#changes-and-output) | Yes | Always |
| `/recap` | [Context](#context-and-working-directory) | No | Always |
| `/rename` | [Conversations](#conversations-and-sessions) | Yes | Always |
| `/resume` | [Conversations](#conversations-and-sessions) | No | Always |
| `/review` | [Changes and output](#changes-and-output) | No | Always |
| `/rollout` | [Status](#status-and-diagnostics) | Yes | Debug builds only; it does not exist in a release build |
| `/setup-default-sandbox` | [Model and permissions](#model-mode-and-permissions) | No | Windows only; it does not exist on Linux and macOS |
| `/side` | [Conversations](#conversations-and-sessions) | Yes | Always |
| `/skills` | [Context](#context-and-working-directory) | Yes | Always |
| `/status` | [Status](#status-and-diagnostics) | Yes | Always |
| `/statusline` | [Appearance](#appearance-and-input) | Yes | Always |
| `/stop` (`/clean`) | [Changes and output](#changes-and-output) | Yes | Always, as `/stop` |
| `/subagents` | [Conversations](#conversations-and-sessions) | Yes | Always |
| `/test-approval` | [Status](#status-and-diagnostics) | Yes | Debug builds only; it does not exist in a release build |
| `/theme` | [Appearance](#appearance-and-input) | No | Always |
| `/title` | [Appearance](#appearance-and-input) | Yes | Always |
| `/tui` | [Appearance](#appearance-and-input) | No | Always |
| `/usage` | [Status](#status-and-diagnostics) | Yes | Only when signed in with ChatGPT |
| `/vim` | [Appearance](#appearance-and-input) | No | Always |
| `/voice` | [Tools](#tools-and-integrations) | Yes | Only where real-time voice is supported; otherwise it does not exist |
| `/warnings` | [Status](#status-and-diagnostics) | Yes | Always |
| `/worktree` | [Conversations](#conversations-and-sessions) | No | Only when the session's workspace is on this machine, not a remote workspace or environment; otherwise it does not exist |

The feature names in the table (`features.goals`, `features.plugins`, `features.apps`) are
keys of the `[features]` table in `~/.codex/config.toml`; all three are on by default. See
[config.md](./config.md).

Codex's `/app` command, which opens a session in the desktop app, is not in `jjcn`: the desktop
app integration was removed.

## Conversations and sessions

| Command | Arguments | What it does |
| --- | --- | --- |
| `/new` | `[<NAME>]` | Starts a new conversation in the same `jjcn` process. The screen is not cleared. With `<NAME>`, the new conversation gets that name. |
| `/clear` | `[<NAME>]` | Clears the terminal and starts a new conversation, with `<NAME>` as its name when given. |
| `/resume` | `[<SESSION_ID_OR_NAME>]` | Without an argument, opens the list of saved conversations to pick one. With an argument, resumes the conversation that has this id or name. |
| `/fork` | `[<NAME>]` | Copies the current conversation into a new one and continues there. The original stays as it was. |
| `/worktree` | none | Opens a menu to continue this conversation, or start a new one, in a new Git worktree that `jjcn` manages, and to browse the worktrees it made. Needs a local Git repository. |
| `/rename` | `[<NAME>]` | Renames the current conversation. Without an argument it asks for the name. |
| `/archive` | none | Asks for confirmation, then archives this session. If a turn is running, it is stopped first. |
| `/delete` | none | Asks for confirmation, then deletes this session for good, together with its subagents and saved side conversations. This cannot be undone. |
| `/side`, `/btw` | `[<PROMPT>]` | Opens a side conversation next to the main one, for a question that should not become part of the main conversation. With `<PROMPT>`, the prompt is sent there at once. Not available inside a side conversation or while a code review is running. |
| `/agents` | none | Opens the agent command center, the overview of this session's conversations and agents. |
| `/subagents` | none | Opens a picker to switch between the subagents of this session. |
| `/exit`, `/quit` | none | Leaves `jjcn`. See below. |
| `/logout` | none | Signs out of the account. See [authentication.md](./authentication.md). |

In a Git repository where `jjcn` can manage worktrees, `/new` and `/fork` first ask where the
conversation should run: in the current Git worktree, or in a new one created for it.

### Leaving jjcn

`jjcn` differs from Codex here, and follows Claude Code. Any of these, alone in the input,
ends the session:

```text
exit    quit    :q    :q!    :wq    :wq!    /exit    /quit
```

- Spaces around the word are ignored. Nothing else is: `Exit` and `exit now` are ordinary
  messages.
- It works while a turn is running too. The word is not sent to the model and not queued
  behind the turn. Codex has only `/exit` and `/quit`, and Tab queues them behind a running
  turn.
- When nothing is running, `jjcn` quits at once. When work is still running, it asks first and
  names what quitting would stop: the turn in progress, other sessions and subagents, side
  conversations, background terminals. Connected to the local background server (`/daemon`),
  it asks only when a turn is running, and offers a menu: cancel the turn, leave it running in
  the background, or stop it and quit. Connected to a remote server, it quits at once.
- In shell mode (a line that starts with `!`) the words are not read as exit words.

## Model, mode and permissions

| Command | Arguments | What it does |
| --- | --- | --- |
| `/model` | `[<MODEL>] [--reasoning=<LEVEL>] [--speed=<TIER>]` | Without arguments, opens the picker for the model and its reasoning effort. With arguments, sets them for this session without the picker. |
| `/plan` | `[<PROMPT>]` | Switches to Plan mode. With `<PROMPT>`, also sends the prompt in that mode. |
| `/goal` | `[<OBJECTIVE> \| edit \| pause \| resume \| clear]` | Sets or shows the goal of a long task. See below. |
| `/permissions` | `[<PROFILE_ID> [--approval-policy=<POLICY>] [--reviewer=user\|auto_review]]` | Without arguments, opens the menu that sets what `jjcn` may do without asking. With arguments, selects a permission profile directly. |
| `/approve` | none | Lists recent actions that the automatic reviewer denied, and lets you approve one retry of one of them. |
| `/daybreak` | none | Turns Daybreak (wider access for security work) on or off for this conversation. It needs the OpenAI provider, with a ChatGPT sign-in or an API key that has Daybreak support. |
| `/experimental` | none | Opens the list of experimental features to turn on or off. |
| `/setup-default-sandbox` | none | Windows only, and only while the weaker sandbox is in use: sets up the elevated sandbox. |

Details of the arguments:

- `/model`: `<MODEL>` must be a model that the picker lists. Without `<MODEL>` the current
  model is kept, so `/model --reasoning=high` changes only the effort. With `<MODEL>` and no
  `--reasoning`, the model's default effort is used. `<LEVEL>` must be an effort the model
  supports. `<TIER>` is `standard`, `flex`, or a speed tier that the model offers. A wrong
  value prints the values that are available.
- `/permissions`: `<POLICY>` is `untrusted`, `on-request` or `never`, or a granular policy
  written as JSON. `--reviewer` says who answers approval requests: you (`user`) or the
  automatic reviewer (`auto_review`). See [sandbox.md](./sandbox.md) and
  [execpolicy.md](./execpolicy.md).
- `/goal` without arguments opens the goal menu. `/goal <OBJECTIVE>` sets the goal, and asks
  before it replaces an existing one. `edit` opens the goal in an editor, `pause` and `resume`
  stop and continue work on it, and `clear` removes it. The name also works with more than
  one `o`, such as `/gooal`.

### Speed tier commands

When the current model offers speed tiers, each tier is a command of its own, named after
the tier (for example `/fast`), listed right after `/model`. It turns that tier on or off, takes
no arguments, and can run while a turn is running, but not in a side conversation. These names
come from the model catalog, so they are not among the 64 built-in names, and a model without
tiers has none.

## Context and working directory

| Command | Arguments | What it does |
| --- | --- | --- |
| `/compact` | none | Replaces the earlier part of the conversation with a summary, to free room in the context window. |
| `/recap` | none | Writes a summary of the conversation so far. The conversation itself is not shortened. |
| `/init` | none | Asks the model to write an `AGENTS.md` for the repository in the working directory. An existing `AGENTS.md` is left as it is. |
| `/mention` | none | Puts `@` into the input, which opens the file search. See [Other prefixes](#other-prefixes-in-the-input). |
| `/ide` | `[on \| off \| status]` | Turns on or off the sending of your IDE's context (the selection, the open files) with each message. Without an argument it switches between on and off; `status` shows the state. |
| `/memories` | none | Opens the settings for using and writing memories. If the memory feature is off, it offers to turn it on. |
| `/skills` | none | Opens a menu with two entries: list the skills (the same list `$` opens), or enable and disable skills. |
| `/import` | none | Copies set-up, the current project and recent conversations from Claude Code or Cursor into Codex's own configuration. |
| `/cd` | `[<DIRECTORY>]` | Changes the working directory of the session. Without an argument it goes to your home directory. |
| `/pwd`, `/cwd` | none | Prints the working directory. With text after the name it prints `Usage: /pwd` instead. |

Notes:

- `/init` writes `AGENTS.md`, as in Codex. `jjcn` also reads `CLAUDE.md` files and Claude
  Code's rules without any command; see [agents_md.md](./agents_md.md) and
  [claude-compat.md](./claude-compat.md).
- `/import` is Codex's one-time copy. `jjcn` reads Claude Code's skills, hooks, settings,
  subagents, MCP servers and plugins where they are, so you do not need `/import` for them.
  [claude-compat.md](./claude-compat.md) says what is read.
- `/cd` needs a quiet session: the main conversation (not a side conversation), no turn
  running, no queued input, and no background terminals. Otherwise it prints an error and
  changes nothing.

## Changes and output

| Command | Arguments | What it does |
| --- | --- | --- |
| `/review` | `[<INSTRUCTIONS>]` | Starts a code review. Without arguments it offers four kinds: against a base branch, the uncommitted changes, one commit, or your own instructions. With `<INSTRUCTIONS>` it starts a review with those instructions at once. |
| `/diff` | none | Shows the Git diff of the working directory, untracked files included. Outside a Git repository it says so. |
| `/copy` | none | Opens a picker to copy the last response, or one code block of it, to the clipboard. |
| `/export` | `[<FILE>]` | Saves the whole conversation as Markdown. Without an argument it asks: copy to the clipboard, or save to a file (the suggested name is `codex-session-<SESSION_ID>.md`). With `<FILE>` it writes that file. |
| `/raw` | `[on \| off]` | Turns raw scrollback on or off: plain output that is easier to select and copy in the terminal. Without an argument it switches. |
| `/ps` | none | Lists the background terminals of the session with their recent output. |
| `/stop`, `/clean` | none | Stops all background terminals. |

## Tools and integrations

| Command | Arguments | What it does |
| --- | --- | --- |
| `/mcp` | `[verbose \| login <SERVER_NAME> [--environment <ENVIRONMENT_ID>]]` | Lists the MCP servers with their tools and sign-in state. `verbose` shows every detail. `login` starts the sign-in for one configured server. |
| `/apps` | none | Lists apps (connectors). It is not in the popup: type it in full. |
| `/plugins` | none | Opens the plugin browser. |
| `/hooks` | none | Opens the browser of lifecycle hooks, to look at them and manage them. |
| `/voice` | `[settings \| mute \| stop]` | Starts or stops voice. `settings` opens the voice settings, `mute` mutes voice, `stop` ends it. |
| `/daemon` | none | Opens the menu for the local background server. |

`jjcn` also takes MCP servers, plugins and hooks from Claude Code's configuration. How each of
them is treated is in [claude-compat.md](./claude-compat.md).

## Appearance and input

| Command | Arguments | What it does |
| --- | --- | --- |
| `/config` | none | Opens the panel of preferences. |
| `/theme` | none | Opens the picker for the syntax highlighting theme. |
| `/statusline` | `[<ITEM>... \| --clear] [--colors \| --no-colors]` | Chooses what the status line shows. Without arguments it opens the set-up view. With item ids, it shows those items in that order; `--clear` shows none. `--colors` and `--no-colors` turn the theme's colours on and off. |
| `/title` | `[<ITEM>... \| --clear]` | The same for the terminal's title. |
| `/keymap` | `[debug]` | Opens the picker to change keyboard shortcuts. `debug` shows the shortcuts in effect. |
| `/vim` | none | Turns Vim mode of the input on or off. |
| `/tui` | none | Chooses how the interface starts next time: Scrollback (the terminal's own copy, paste and scrollback) or Fullscreen. It applies after a restart. |
| `/pets` (`/pet`) | `[<PET_ID> \| off]` | Opens the picker for the terminal pet. With a pet's id it selects that pet. `off` hides it; `disable`, `disabled`, `hide`, `hidden` and `none` do the same. |
| `/presets` | none | Opens the numbered slots that hold prompts or slash commands you want to reuse, to run, save, edit or delete one. |

The item ids for `/statusline` and `/title` are the ones their set-up views show. `--clear`
cannot be combined with items.

## Status and diagnostics

| Command | Arguments | What it does |
| --- | --- | --- |
| `/status` | none | Shows the configuration of the session and its token usage. |
| `/usage` | `[daily \| weekly \| cumulative]` | Opens the account's usage menu, where you can also redeem a reset of a usage limit. With an argument it opens that view of the usage history directly. Needs a ChatGPT sign-in. |
| `/warnings` | none | Shows the warnings kept from this session, with their details. |
| `/debug-config` | none | Prints the layers the configuration came from and where each requirement comes from. Not in the popup: type it in full. |
| `/feedback` | none | Writes an issue report for jjcn's repository. You pick a category (bug, bad result, safety check, feature request, other), write a note on what happened or what you want, and choose whether to attach the conversation. The model of the session drafts the issue from the note, the recent conversation, the environment (versions, model, provider, sign-in mode, approval policy, terminal) and the recent warnings and errors of the log, with secrets removed; Esc stops it. When the model cannot draft it, jjcn writes the sections itself and marks those left to fill in with angle brackets. The report is written to `$CODEX_HOME/feedback/<DATE>-<TIME>-<TITLE>.md` (`~/.codex` when `CODEX_HOME` is not set): its first line is the title, the body starts on the third. An attached conversation goes inside the report while the body stays under 60,000 characters, and into `<SAME NAME>-conversation.md` beside it otherwise. Nothing is sent anywhere. The printed command opens the report as an issue: `gh issue create -R SotA-Harness-Lab/jumbo-jet-claw-cod-ntr --title "$(head -n 1 <PATH>)" --body-file <(tail -n +3 <PATH>)`. |
| `/rollout` | none | Debug builds only: prints the path of the session's rollout file. |
| `/test-approval` | none | Debug builds only: shows a sample approval request. |
| `/debug-m-drop`, `/debug-m-update` | none | Leftovers for memory maintenance. In this build they only print a notice. Do not use them. |

## Skills and custom commands

This part is what `jjcn` adds to Codex. In Codex a skill is attached with `$<name>` only. In
`jjcn`, as in Claude Code, every skill is also a command:

```text
/<SKILL_NAME> <ARGUMENTS>
```

- This works for every skill `jjcn` lists: Claude Code's skills (`~/.claude/skills`, a
  project's `.claude/skills`, plugins) and Codex's own. See [skills.md](./skills.md).
- The popup lists skills after the built-in commands, and only once you have typed at least
  one character after `/`. A skill whose name is equal to what you typed still comes first.
  Enter or Tab on a skill completes its name so that you can type
  arguments. Enter on a complete name sends the line.
- The line is sent to the model as you typed it, with the skill attached. `jjcn` fills the
  arguments into the skill's text (`$ARGUMENTS`, `$0`, `$1`, named arguments) as Claude Code
  does.
- A skill invoked this way can also be queued with Tab while a turn is running.

### Argument hints

Two fields of a skill's frontmatter help you while you type:

- `argument-hint`: the popup shows it after the skill's name, for example
  `/deploy <environment>`. Once you have typed the name and exactly one space, the same hint
  is shown dimmed in the input, after the cursor. It is not part of your text.
- `arguments` (the names of the skill's arguments): while the input ends with a space, the
  names you have not typed yet are shown dimmed, as `[environment] [tag]`. Each word you type
  takes one name off the front; a quoted value counts as one word.

### Claude Code's custom commands

Markdown files in Claude Code's command directories are loaded as skills, so they are listed,
invoked and filled in the same way:

| File | Command |
| --- | --- |
| `~/.claude/commands/<NAME>.md` | `/<NAME>` |
| `.claude/commands/<NAME>.md` in a project | `/<NAME>` |
| `commands/<DIR>/<NAME>.md` in either place | `/<DIR>:<NAME>` |
| A command of a Claude Code plugin | `/<PLUGIN>:<NAME>` |

### When a name is taken

- A built-in command and a skill with the same name: the built-in command runs. This is the
  opposite of Claude Code, where the skill replaces the command. The popup does not list such
  a skill. Attach it with `$<name>` instead.
- A skill whose frontmatter says `user-invocable: false` is for the model only. It is not in
  the popup, and `/<name>` is an unknown command. `$<name>` still attaches it.
- Only the first name counts. In `/skill-a /skill-b text`, `skill-a` is invoked and the rest
  of the line is its arguments.

The full comparison with Claude Code, field by field, is in
[claude-compat.md](./claude-compat.md#skills-slash-commands-and-invoking-them), under
"Skills, slash commands and invoking them" and the "Skills and slash commands" tables of the
later chapters.

### Codex's custom prompts

Older versions of Codex read prompt files from `~/.codex/prompts` and offered them as slash
commands. This build has no such feature. Use a skill, a file in `.claude/commands`, or a slot
of `/presets` instead.

## Things that are easy to miss

- A message of several lines whose first line is only a command without arguments (`/status`,
  then more lines) runs the command, and the other lines are lost.
- A command that cannot run during a turn is also refused while a code review is running.
- `/statusline <ITEMS>` and `/title <ITEMS>` with arguments change the running session only. The
  set-up views that open without arguments save to your `config.toml`, as do `/theme` and
  `/keymap` (`tui.status_line`, `tui.terminal_title`, `tui.theme`, `tui.keymap`).
- `/hooks` lists Claude Code's hooks too, beside Codex's own.
- `/usage` needs a ChatGPT sign-in; without one it says so.

## Other prefixes in the input

Three more characters have a meaning in the input. They are not commands.

| Prefix | Where | What it does |
| --- | --- | --- |
| `$` | Anywhere in a message | Opens the list of skills and apps. Picking one attaches it to the message as `$<name>`. |
| `@` | Anywhere in a message | Opens a search over files, plugins and skills, to mention one of them in the message. |
| `!` | First character of the input | Switches the input to shell mode. The footer shows "Shell mode", and Enter runs the line as a shell command instead of sending it to the model. |

Shell mode starts only when you type the `!` at the start. A `!` that ends up first because
you deleted the text before it stays ordinary text.
