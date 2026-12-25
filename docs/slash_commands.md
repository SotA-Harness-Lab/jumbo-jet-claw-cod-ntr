# Slash commands

A slash command is a line that starts with `/` in the input of the terminal interface. It acts
on `jjcn` itself instead of being sent to the model.

```text
/model --reasoning=high
```

Type `/` to open the popup and keep typing to narrow it. Enter runs the highlighted command;
Tab completes its name, to type arguments after it.

## Commands

A second name in a row is another spelling of the same command. `[...]` marks arguments that can
be left out; a command without them takes none.

| Command | What it does |
| --- | --- |
| `/agents` | Opens the agent command center, the overview of this session's conversations and agents. |
| `/approve` | Lists recent actions that the automatic reviewer denied, to approve one retry of one of them. |
| `/apps` | Lists apps (connectors). |
| `/archive` | Asks, then archives this session. A running turn is stopped first. |
| `/cd [<DIRECTORY>]` | Changes the working directory of the session, to your home directory without an argument. Refused while a turn runs, input is queued or a background terminal is open. |
| `/clear [<NAME>]` | Clears the terminal and starts a new conversation, named `<NAME>` when given. |
| `/compact` | Replaces the earlier part of the conversation with a summary, to free room in the context window. |
| `/config` | Opens the panel of preferences. |
| `/copy` | Opens a picker to copy the last response, or one code block or quote of it, to the clipboard. |
| `/daemon` | Opens the menu for the local background server. |
| `/daybreak` | Turns Daybreak (wider access for security work) on or off for this conversation. |
| `/debug-config` | Prints the layers the configuration came from and where each requirement comes from. |
| `/debug-m-drop`, `/debug-m-update` | Only print a notice. |
| `/delete` | Asks, then deletes this session for good, with its subagents and saved side conversations. |
| `/diff` | Shows the Git diff of the working directory, untracked files included. |
| `/dot` | Opens your Dot conversation. |
| `/exit`, `/quit` | Leaves `jjcn`. See [Leaving jjcn](#leaving-jjcn). |
| `/experimental` | Opens the list of experimental features to turn on or off. |
| `/export [<FILE>]` | Saves the whole conversation as Markdown to `<FILE>`. Without an argument it asks: the clipboard, or a file (suggested name `codex-session-<SESSION_ID>.md`). |
| `/feedback` | Writes an issue report for jjcn's repository into `$CODEX_HOME/feedback/`. See [/feedback](#feedback). |
| `/fork [<NAME>]` | Copies the current conversation into a new one and continues there. |
| `/goal [<OBJECTIVE> \| edit \| pause \| resume \| clear]` | Sets the goal of a long task, asking before it replaces one. Without arguments it opens the goal menu; `edit` opens the goal in an editor, `pause` and `resume` stop and continue work on it, `clear` removes it. |
| `/hooks` | Opens the browser of lifecycle hooks, Codex's and Claude Code's. |
| `/ide [on \| off \| status]` | Turns on or off the sending of your IDE's context (the selection, the open files) with each message. Without an argument it switches. |
| `/import` | Copies set-up, the current project and recent conversations from Claude Code or Cursor into Codex's own configuration. Not needed for what `jjcn` reads in place ([claude-compat.md](./claude-compat.md#what-is-read)). |
| `/init` | Asks the model to write an `AGENTS.md` for the working directory. An existing one is left as it is. See [agents_md.md](./agents_md.md). |
| `/keymap [debug]` | Opens the picker to change keyboard shortcuts. `debug` shows the shortcuts in effect. |
| `/logout` | Signs out of the account. See [authentication.md](./authentication.md). |
| `/mcp [verbose \| login <SERVER_NAME> [--environment <ENVIRONMENT_ID>]]` | Lists the MCP servers with their tools and sign-in state, in full with `verbose`. `login` starts the sign-in for one configured server. |
| `/memories` | Opens the settings for using and writing memories, or offers to turn the feature on. |
| `/mention` | Puts `@` into the input, which opens the file search. |
| `/model [<MODEL>] [--reasoning=<LEVEL>] [--speed=<TIER>]` | Opens the picker for the model and its reasoning effort. With arguments it sets them for this session: `<MODEL>` is one the picker lists, `<LEVEL>` an effort the model supports, `<TIER>` `standard`, a speed tier of the model, or `flex` with an OpenAI API key. Without `<MODEL>` the model is kept; without `--reasoning` a new model takes its default effort. |
| `/new [<NAME>]` | Starts a new conversation in the same process, named `<NAME>` when given. The screen is not cleared. |
| `/permissions [<PROFILE_ID> [--approval-policy=<POLICY>] [--reviewer=user\|auto_review]]` | Opens the menu that sets what `jjcn` may do without asking, or selects a permission profile directly. `<POLICY>` is `untrusted`, `on-request`, `never` or a granular policy as JSON. See [permissions.md](./permissions.md), [sandbox.md](./sandbox.md) and [execpolicy.md](./execpolicy.md). |
| `/pets [<PET_ID> \| off]`, `/pet` | Opens the picker for the terminal pet, selects the pet with that id, or hides it. |
| `/plan [<PROMPT>]` | Switches to Plan mode and sends `<PROMPT>` in it when given. |
| `/plugins` | Opens the plugin browser. |
| `/presets` | Opens the numbered slots that hold prompts or slash commands to reuse: run, save, edit or delete one. |
| `/ps` | Lists the background terminals of the session with their recent output. |
| `/pwd`, `/cwd` | Prints the working directory. |
| `/raw [on \| off]` | Turns raw scrollback on or off: plain output that is easier to select and copy. Without an argument it switches. |
| `/rc`, `/remote` | Opens the remote control menu of the local background server: enable or disable it, and add a device with a pairing code. |
| `/recap` | Writes a summary of the conversation so far. The conversation is not shortened. |
| `/rename [<NAME>]` | Renames the current conversation, asking for the name when none is given. |
| `/resume [<SESSION_ID_OR_NAME>]` | Resumes that conversation, or opens the list of saved conversations. |
| `/review [<INSTRUCTIONS>]` | Starts a code review with those instructions. Without arguments it offers four kinds: against a base branch, the uncommitted changes, one commit, or your own instructions. |
| `/rollout` | Prints the path of the session's rollout file. |
| `/side [<PROMPT>]`, `/btw` | Opens a side conversation, for a question that should stay out of the main one, and sends `<PROMPT>` there when given. |
| `/skills` | Opens a menu: list the skills, or enable and disable them. See [skills.md](./skills.md#enabling-and-disabling). |
| `/status` | Shows the configuration of the session and its token usage. |
| `/statusline [<ITEM>... \| --clear] [--colors \| --no-colors]` | Opens the set-up view of the status line, which saves to `tui.status_line`. With item ids it shows those items, in that order, for this session only; `--clear` shows none. `--colors` and `--no-colors` turn the theme's colours on and off. |
| `/stop`, `/clean` | Stops all background terminals. |
| `/subagents` | Opens a picker to switch between the subagents of this session. |
| `/test-approval` | Shows a sample approval request. |
| `/theme` | Opens the picker for the syntax highlighting theme. |
| `/title [<ITEM>... \| --clear]` | The same as `/statusline`, for the terminal's title (`tui.terminal_title`). |
| `/tui` | Chooses how the interface starts next time: Scrollback (the terminal's own copy, paste and scrollback) or Fullscreen. |
| `/usage [daily \| weekly \| cumulative]` | Opens the account's usage menu, where a reset of a usage limit can be redeemed, or that view of the usage history. Needs a ChatGPT sign-in. |
| `/vim` | Turns Vim mode of the input on or off. |
| `/voice [settings \| mute \| stop]` | Starts or stops voice. `settings` opens the voice settings. |
| `/warnings` | Shows the warnings kept from this session, with their details. |
| `/worktree` | Opens a menu to continue this conversation, or start a new one, in a new Git worktree that `jjcn` manages, and to browse those it made. Needs a Git repository. |

When the current model offers speed tiers, each tier is one more command named after it, such
as `/fast`, listed after `/model`. It turns the tier on or off.

In a Git repository on this machine, `/new` and `/fork` first ask where the conversation runs: the
current worktree, or a new one.

### When a command exists

| Command | Exists only |
| --- | --- |
| `/apps` | With `features.apps` on and a ChatGPT sign-in |
| `/copy` | Off Android |
| `/dot` | With `features.tui_dots` on (off by default) |
| `/goal` | With `features.goals` on |
| `/pets` | With `features.pets` on |
| `/plugins` | With `features.plugins` on |
| `/rollout`, `/test-approval` | In a debug build |
| `/voice` | In a jjcn started from its package, with the voice runtime in it |
| `/worktree` | When the session's workspace is on this machine |

The features are keys of `[features]` in `~/.codex/config.toml` ([config.md](./config.md)); all
but `tui_dots` are on by default.

Some commands are left out of the popup and run when typed in full:

| Command | In the popup |
| --- | --- |
| `/apps`, `/debug-config`, `/debug-m-drop`, `/debug-m-update` | Never |
| `/quit`, `/btw` | Once you type part of the name |
| `/daybreak` | With the OpenAI provider and a ChatGPT sign-in or an API key, or when Daybreak is on |
| `/usage` | With a ChatGPT sign-in |

### While a turn runs

These commands are refused while the model is working or a code review runs, with
`'/<name>' is disabled while a task is in progress.`:

`/cd`, `/clear`, `/compact`, `/config`, `/debug-m-drop`, `/debug-m-update`, `/delete`,
`/experimental`, `/export`, `/fork`, `/import`, `/init`, `/keymap`, `/logout`, `/memories`,
`/new`, `/pets`, `/plan`, `/recap`, `/resume`, `/review`, `/theme`,
`/tui`, `/vim`, `/worktree`.

To run one after the turn, press Tab on the finished line: it is queued, and its menu or error
appears when its turn comes.

### In a side conversation

Only these commands work in a side conversation: `/agents`, `/archive`, `/copy`, `/daemon`,
`/diff`, `/dot`, `/export`, `/ide`, `/mention`, `/pwd`, `/raw`, `/rc`, `/rename`, `/status`,
`/usage` and `/warnings`. Press Ctrl+C to return to the main conversation for the others.
Skills invoked as `/<name>` keep working.

## The input line

- The `/` is the first character of the first line. After a space the line is an ordinary
  message.
- A name with a second `/`, such as `/usr/bin/env`, is sent as an ordinary message.
- A name that is neither a command nor a skill is not sent: `jjcn` prints
  `Unrecognized command '/<name>'` and keeps your text.
- Names are typed in full, in lower case. Only the popup completes them.
- An option's value follows `=` or a space, in quotes when it holds spaces. A bare `--` ends the
  options.
- Text after a command that takes no arguments (`/status please`) makes the whole line an
  ordinary message.
- In a message of several lines whose first line is only a command without arguments, the
  command runs and the other lines are lost.

| Key in the popup | What it does |
| --- | --- |
| Up, Down, Ctrl+P, Ctrl+N | Pick a row |
| Enter | Runs the highlighted command |
| Tab, `/` | Completes the name and adds a space; on `/skills`, Tab opens it at once |
| Esc | Closes the popup and keeps what you typed |

With a draft already in the input, put the cursor at the start, type `/` and part of a name, and
press Tab or Enter: for a command that accepts arguments, the draft becomes its arguments.

## Leaving jjcn

Any of these, alone in the input, ends the session:

```text
exit    quit    :q    :q!    :wq    :wq!    /exit    /quit
```

- Spaces around the word are ignored; `Exit` and `exit now` are ordinary messages.
- It works while a turn runs, and is never queued behind the turn.
- When work is still running, `jjcn` asks first and names what quitting would stop: the turn,
  other sessions and subagents, side conversations, background terminals.
- Connected to the local background server (`/daemon`), it asks only when a turn runs: cancel
  the turn, leave it running in the background, or stop it and quit.
- Connected to a remote server, it quits at once.
- In shell mode (a line that starts with `!`) the words are not exit words.

## /feedback

`/feedback` uploads nothing. You pick a category (bug, bad result, safety check, feature
request, other), write a note, and choose whether to attach the conversation.

1. The model of the session drafts the issue from the note, the recent conversation, the
   environment and the log's recent warnings and errors, with secrets removed. Esc stops it.
   When the model cannot draft it, `jjcn` marks the sections left to fill in with angle
   brackets.
2. The report is written to `$CODEX_HOME/feedback/<DATE>-<TIME>-<TITLE>.md` (`~/.codex` when
   `CODEX_HOME` is not set). Its first line is the title, and the body starts on the third.
3. An attached conversation goes into the report while the body stays under 60,000 characters,
   and into `<SAME_NAME>-conversation.md` beside it otherwise.
4. To open the report as an issue, run the command `jjcn` prints:

   ```shell
   gh issue create -R SotA-Harness-Lab/jumbo-jet-claw-cod-ntr \
     --title "$(head -n 1 <PATH>)" --body-file <(tail -n +3 <PATH>)
   ```

## Skills and custom commands

Every skill `jjcn` lists is also a command, as in Claude Code:

```text
/<SKILL_NAME> <ARGUMENTS>
```

The line is sent to the model with the skill attached and the arguments filled into its text.
[skills.md](./skills.md) has the directories, the frontmatter and the placeholders.

- The popup lists skills after the built-in commands, once you have typed a character after
  `/`.
- A skill takes the place of the built-in command of the same name, in the popup too. An alias
  of a built-in command (`/quit`, `/clean`) and a service-tier command keep their name, and the
  popup leaves a skill of that name out. Attach it with `$<SKILL_NAME>`.
- A skill with `user-invocable: false` is not in the popup, and `/<SKILL_NAME>` is an unknown
  command. `$<SKILL_NAME>` attaches it.
- In `/skill-a /skill-b text`, `skill-a` is invoked and the rest is its arguments.
- Tab queues a skill line while a turn runs.

Two frontmatter fields show hints while you type:

| Field | Shown |
| --- | --- |
| `argument-hint` | After the name in the popup, and dimmed in the input once the name and one space are typed |
| `arguments` | The names not typed yet, dimmed as `[environment] [tag]`, while the input ends with a space |

Markdown files in Claude Code's command directories are loaded as skills:

| File | Command |
| --- | --- |
| `~/.claude/commands/<NAME>.md` | `/<NAME>` |
| `.claude/commands/<NAME>.md` in a project | `/<NAME>` |
| `commands/<DIR>/<NAME>.md` in either place | `/<DIR>:<NAME>` |
| A command of a Claude Code plugin | `/<PLUGIN>:<NAME>` |

Prompt files in `~/.codex/prompts` are not read. Use a skill, a file in `.claude/commands` or a
slot of `/presets`.

## Other prefixes in the input

| Prefix | Where | What it does |
| --- | --- | --- |
| `$` | Anywhere in a message | Opens the list of skills and apps. Picking one attaches it as `$<name>`. |
| `@` | Anywhere in a message | Opens a search over files, plugins and skills, to mention one. |
| `!` | Typed as the first character | Switches the input to shell mode: Enter runs the line as a shell command. |
