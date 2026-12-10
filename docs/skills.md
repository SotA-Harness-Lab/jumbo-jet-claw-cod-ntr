# Skills

A skill is a folder with a `SKILL.md` file: instructions for one kind of task, and next to them
any scripts, reference files and templates the task needs. jjcn shows the model a short list of the
skills it found (name, description and path). The full text of a skill enters the conversation
only when the skill is used, so many skills can be installed without filling the context.

jjcn reads two kinds of skills and treats them as one feature:

- Codex skills, from `.agents/skills` and the directories under `CODEX_HOME`.
- Claude Code skills and custom commands, from `~/.claude` and a project's `.claude`, read where
  they are. Nothing is copied or converted.

Both kinds appear in the same lists, are invoked the same way, and may use the same frontmatter
fields. Where they differ, this page says so at that place. The full comparison with Claude Code
is in [Claude Code compatibility](./claude-compat.md#skills-slash-commands-and-invoking-them).

## A first skill

The skill below is only an example; choose your own name and text.

1. Create the folder and the file:

   ```shell
   mkdir -p ~/.agents/skills/changelog-entry
   ```

   `~/.agents/skills/changelog-entry/SKILL.md`:

   ```markdown
   ---
   name: changelog-entry
   description: Add an entry to CHANGELOG.md. Use when the user asks to record a change in the changelog.
   argument-hint: <what changed>
   ---

   Add one entry to `CHANGELOG.md` at the root of the repository.

   1. Read the file and find the section for the unreleased version. Create it if it is missing.
   2. Write one line that describes this change: $ARGUMENTS
   3. Keep the style of the entries that are already there. Do not change other lines.
   ```

2. Start `jjcn` in a repository and type:

   ```text
   /changelog-entry Fixed the crash on an empty input file
   ```

   While you type `/cha`, the popup lists the skill after the built-in commands; Enter or Tab
   completes the name. After `/changelog-entry ` the input shows the hint `<what changed>` in a
   dim colour.

3. The model receives the body of `SKILL.md` with `$ARGUMENTS` replaced by your text, and does
   the task.

The model can also pick the skill by itself when a request matches the description, for example
"record this fix in the changelog". For that reason the description should say what the skill
does and when to use it.

A running session reloads its skills when a `.md` file or a folder changes inside a skill
directory, or the directory itself changes. Changes are collected for up to 10 seconds, and the
next message uses the new skills. A change to another file alone (such as `agents/openai.yaml`),
anything in a folder whose name starts with a dot, in `__pycache__` or in `node_modules`, and a
plugin's skills do not cause a reload. If a skill does not appear, start a new session.

## Where skills are found

### Directories

| Directory | Kind | Scope |
| --- | --- | --- |
| `.agents/skills` in each directory from the project root down to the working directory | Codex | project |
| `.claude/skills` in the same directories | Claude Code | project |
| `.claude/commands` in the same directories | Claude Code commands | project |
| `skills` inside a project's `.codex` folder that jjcn loads configuration from | Codex | project |
| `~/.agents/skills` | Codex | user |
| `$CODEX_HOME/skills` (`~/.codex/skills` by default) | Codex | user |
| `~/.claude/skills` | Claude Code | user |
| `~/.claude/commands` | Claude Code commands | user |
| Skills and commands of installed plugins | both | user |
| `$CODEX_HOME/skills/.system` | built-in skills, written by jjcn | system |
| `skills` next to the system configuration file (`/etc/codex/skills` on Unix) | Codex | admin |
| `.claude/skills` and `.claude/commands` in Claude Code's managed directory (`/etc/claude-code` on Linux, `/Library/Application Support/ClaudeCode` on macOS) | Claude Code | admin |

Notes:

- The project root is the nearest directory at or above the working directory that holds one of
  the `project_root_markers` of `config.toml` (`.git` by default). When no marker is found, only
  the working directory is searched.
- `~/.claude` is the directory named by `CLAUDE_CONFIG_DIR` when that variable is set.
- `$CODEX_HOME/skills` is the older place for a user's Codex skills. It is still read, and the
  built-in `skill-creator` and `skill-installer` write there. For skills you write by hand,
  `~/.agents/skills` works the same way.
- Project trust does not decide whether the project rows are read: `.agents/skills`,
  `.claude/skills`, `.claude/commands` and the `skills` folder of a project's `.codex` are loaded
  in an untrusted project too.
- With the Claude Code rows on, jjcn also finds the `.claude/skills` of directories below the
  working directory, unless the project is marked untrusted, once a tool call works on a file
  there, and the `.claude/skills` of directories added with `--add-dir`. The TUI's `/` and `$`
  lists do not show these skills; a typed `$<SKILL_NAME>` and the `Skill` tool find them. See
  [What is read](./claude-compat.md#what-is-read) and the skills table of the compatibility page.

### What counts as a skill inside a directory

- In a skills directory, every folder that holds a file named exactly `SKILL.md` is a skill. The
  folder may be nested: jjcn looks up to 6 levels below the directory. This is deeper than Claude
  Code, which looks one level down, so every Claude Code skill is found.
- Folders whose name starts with a dot are skipped, with everything in them.
- Symbolic links to folders are followed, except in the built-in directory. A skill reached
  twice, for example through a link from `~/.agents/skills` into `~/.claude/skills`, is listed
  once.
- One directory is searched up to 2,000 folders.
- In a commands directory, every `.md` file is a skill named after its path without `.md`, the
  folders joined with `:`. `commands/git/commit.md` is `git:commit`. The `name` field of such a
  file is ignored. A subfolder with a `SKILL.md` is one command named after the folder, and the
  other `.md` files of that folder are its resources.
- A plugin's skills and commands are named `<PLUGIN_NAME>:<SKILL_NAME>`.

### Two skills with the same name

jjcn does not merge skills and does not let one hide another. Both stay in the list, ordered by
scope (project, user, system, admin), then by name, then by path. What happens next depends on
how the skill is invoked:

- The `Skill` tool takes the first enabled skill of that name in this order, so a project skill
  comes before a user skill.
- In the TUI, `/<SKILL_NAME>` and a typed `$<SKILL_NAME>` take the first enabled skill of that
  name in this order. When that first skill says `user-invocable: false`, `/<SKILL_NAME>` runs
  no skill. To attach another skill of the name, choose it from the `$` list, which attaches it
  by its path.
- `$<SKILL_NAME>` in the prompt of `jjcn exec` attaches no skill when two enabled skills have
  that name.
- A built-in slash command wins over a skill of the same name: `/<SKILL_NAME>` then runs the
  command. `$<SKILL_NAME>` still attaches the skill.
- A skill found later in a nested `.claude/skills` whose name is already taken is named by its
  directory relative to the working directory, such as `apps/web:deploy`.

The simple fix is to keep names unique, or to disable one of the two by its path (see
[Listing, enabling and disabling](#listing-enabling-and-disabling)).

## The skill folder

```text
<SKILL_NAME>/
  SKILL.md             required: frontmatter and instructions
  scripts/             optional: programs the instructions tell the model to run
  references/          optional: longer documents the model reads when it needs them
  assets/              optional: templates and other files to reuse
  agents/openai.yaml   optional: Codex's own settings for the skill
```

Only `SKILL.md` and `agents/openai.yaml` have a fixed name and place. The other folder names are
a convention: the model is told to run what is in `scripts/` instead of typing the code again,
and to reuse what is in `assets/`. Refer to these files from `SKILL.md` by a path relative to the
skill folder, or with `${CLAUDE_SKILL_DIR}` (see [Text substitutions](#text-substitutions)).

Keep `SKILL.md` short and move detail into `references/`. The model reads `SKILL.md` whole when
it uses the skill, and the other files only when `SKILL.md` sends it there.

## SKILL.md

`SKILL.md` starts with YAML frontmatter between two `---` lines, followed by the instructions in
Markdown.

How strictly the frontmatter is read depends on where the skill is:

| | Codex skill directories | Claude Code skill and command directories |
| --- | --- | --- |
| No frontmatter at all | The skill is not loaded | Loaded |
| No `name` | The folder's name is used | The same (a command is always named after its file) |
| No `description` | The first non-empty line of the body is used, without `#` marks, cut to 100 characters. The skill is not loaded when the body is empty too | The same; with an empty body the description is `Skill`, or `Custom command` for a command |

When a file cannot be loaded (no frontmatter in a Codex skill, invalid YAML, a name that is too
long), the TUI shows a warning with the file's path and the reason, at the start and again when a
reload finds a new error. A built-in skill that fails is not reported.

For both kinds:

- A name may be at most 64 characters. Use lower-case letters, digits and hyphens: a name typed
  after `$` may only hold letters, digits, `_`, `-` and `:`.
- A value that contains `: ` (as in `description: Use for: releases`) is accepted without quotes.
- A file may start with a UTF-8 byte order mark.
- Boolean fields accept `true`, `yes`, `on`, `1` and `false`, `no`, `off`, `0`, in any case.

### Frontmatter fields

Every field below works in a skill of either kind. The tools that the fields name are those of
the [Claude tool set](./claude-compat.md#claude-tool-set).

| Field | What it does in jjcn |
| --- | --- |
| `name` | The skill's name: what you type after `/` or `$`, and what the model sees. Without it, the folder's name. |
| `description` | Shown to the model in its list of skills, and in the TUI. The model decides from it whether to use the skill. |
| `when_to_use` | Added to the description as ` - <text>`. |
| `metadata.short-description` | A shorter description for the TUI's lists, shown in place of `description`. |
| `argument-hint` | Text shown after the name in the slash popup, and dimmed in the input once `/<SKILL_NAME>` and one space are typed. |
| `arguments` | Names for the positional arguments, as a list or as one string with spaces between the names. Each name can be used in the body as `$<name>`. While you type, the input shows the names not yet given, as `[name] [name]`. A name made only of digits is ignored. |
| `disable-model-invocation` | With `true`, the skill is not offered to the model and the `Skill` tool refuses it. You can still invoke it. An explicit `policy.allow_implicit_invocation` in `agents/openai.yaml` wins over this field. |
| `user-invocable` | With any value other than true, the skill is left out of the slash popup and `/<SKILL_NAME>` is an unknown command. The model can still use it, and `$<SKILL_NAME>` still attaches it. |
| `paths` | Globs relative to the working directory, as a list or a comma-separated string. The skill stays out of the model's list, the `Skill` tool and `$<SKILL_NAME>` until a tool call works on a file one of the globs covers; then it is offered for the rest of the session. The slash popup lists the skill from the start. |
| `allowed-tools` | Permission rules such as `Read` or `Bash(git add *)`, as a list or a string split at spaces and commas outside parentheses. The tools they cover run without asking for the rest of the turn that invokes the skill. Deny and ask rules still win. |
| `disallowed-tools` | A call of a tool it names is refused, from the skill's start until your next message. The model still sees the tool in its list and is told why the call was refused. |
| `context` | With the value `fork`, a skill that the model invokes through the `Skill` tool runs in a subagent, and the subagent's answer is the result. This needs the `Agent` tool. A skill that you invoke with `/` or `$` runs in the main conversation all the same. |
| `agent` | The subagent type for a `context: fork` skill. Without it, `general-purpose`. |
| `model` | For a `context: fork` skill: a Claude model name, mapped to a Codex model through `[hooks.models]` of `ccn-config.toml`. Left out when no entry fits, or when the value is `inherit`. Ignored for a skill that runs in the main conversation. |
| `effort` | For a `context: fork` skill: `low`, `medium`, `high`, `xhigh` or `max`. Other values are ignored, and so is the field for a skill that runs in the main conversation. |

Fields that Claude Code has and jjcn does not act on: `hooks`, `shell`, `version` and
`background`. They do no harm in a file. See
[Not yet implemented](./claude-compat.md#skills-and-slash-commands-1) for each of them.

### agents/openai.yaml

This optional file holds settings that come from Codex. A Claude Code skill may have one too.
A file that cannot be read is ignored and the skill still loads.

```yaml
interface:
  display_name: "<NAME_SHOWN_IN_LISTS>"
  short_description: "<ONE_LINE_FOR_LISTS>"
  icon_small: "./assets/<SMALL_ICON_FILE>"
  icon_large: "./assets/<LARGE_ICON_FILE>"
  brand_color: "#<RRGGBB>"
  default_prompt: "<PROMPT_THAT_USES_THE_SKILL>"
policy:
  allow_implicit_invocation: false
  products: [codex]
dependencies:
  tools:
    - type: "mcp"
      value: "<MCP_SERVER_NAME>"
      description: "<WHAT_IT_IS_FOR>"
      transport: "streamable_http"
      url: "<MCP_SERVER_URL>"
```

| Key | What it does in jjcn |
| --- | --- |
| `interface.display_name` | The name shown in the TUI's skill lists, at most 64 characters. The name to type stays `name` of `SKILL.md`. |
| `interface.short_description` | The description shown in the TUI's lists, at most 1,024 characters. It comes before `metadata.short-description` and `description`. |
| `interface.icon_small`, `interface.icon_large` | Relative paths under the skill's `assets/` folder. An absolute path, or a path outside `assets/`, is ignored. |
| `interface.brand_color` | A colour as `#RRGGBB`. Another form is ignored. |
| `interface.default_prompt` | A prompt that uses the skill, at most 1,024 characters, for clients that offer one. |
| `policy.allow_implicit_invocation` | `false` keeps the skill out of the model's hands, like `disable-model-invocation: true`. When this key is present it decides, whatever the frontmatter says. Default: `true`. |
| `policy.products` | A list of `codex`, `chatgpt`, `atlas`. A skill whose list does not name `codex` is not loaded. An empty or missing list means no limit. |
| `dependencies.tools` | Tools the skill needs. Each entry needs `type` and `value`; `description`, `transport` (`streamable_http` when left out, or `stdio`), `url`, `command` and `oauth.callbackPort` are optional. An entry without `type` or `value` is dropped. When you invoke the skill with `/` or `$` in the TUI and an entry of type `mcp` (with its `url`, or its `command` for `stdio`) is not among your MCP servers, jjcn asks `Install MCP servers?`. `Install` adds the server to the user's `config.toml` and starts its login where it has one. With the approval policy `never`, jjcn does not ask: it installs the server when the session has full write access to the disk, and skips it otherwise. Nothing is asked or installed in `jjcn exec`, for a skill the model picks by itself, or with `skill_mcp_dependency_install = false` under `[features]`. |

A commands file has no `agents/openai.yaml`.

## Text substitutions

jjcn can fill placeholders into the body of `SKILL.md` before the model sees it. Which ones are
filled depends on how the skill was invoked:

| Placeholder | Replaced by | `/<name> <args>` and the `Skill` tool | `$<name>` |
| --- | --- | --- | --- |
| `$ARGUMENTS` | The arguments as typed | yes | no |
| `$ARGUMENTS[N]`, `$N` | The N-th argument, counted from 0 | yes | no |
| `$<name>` for a name in `arguments` | The argument at that name's position; empty when it was not given | yes | no |
| `${CLAUDE_SKILL_DIR}` | The folder that holds `SKILL.md` | yes | yes |
| `${CLAUDE_SESSION_ID}` | The id of the jjcn thread | yes | yes |
| `${CLAUDE_PROJECT_DIR}` | The project directory, the same one that hooks receive | yes | yes |
| `${CLAUDE_EFFORT}` | The current reasoning effort, when the model has one | yes | yes |
| `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`, `${user_config.<KEY>}` | In a plugin's skill: the plugin's install path, its data directory and its options | yes | yes |

Details for the argument placeholders:

- The arguments are split into words as a shell splits them: spaces separate words, single and
  double quotes keep a phrase together, and a backslash escapes the next character. Shell
  operators and globs are not interpreted; they stay as words.
- `$ARGUMENTS[N]` and `$N` stay as written when there is no N-th argument, so the `$1` of an `awk`
  program in the body is not lost.
- A value that was put in is not read again for placeholders.
- When the body has no placeholder that received an argument, and arguments were given, they are
  added at the end as `ARGUMENTS: <args>`.
- With `/<name> <args>` and the `Skill` tool, the frontmatter is left out and the body is headed
  by the line `Base directory for this skill: <dir>`. With `$<name>`, the file is given whole,
  frontmatter included.

These substitutions are done for skills that are files on this machine.

### Inline shell commands are not run

Claude Code runs the commands of ```` ```! ```` blocks and of inline ``!`<command>` `` when a
skill is invoked, and puts their output into the text. jjcn does not. The text stays as written,
so the model sees the commands and may run them itself, with the usual approvals. An `@<file>`
in a skill's text is not attached either. If a skill depends on such output, tell the model in
plain words to run the command first (see
[Adapting a Claude Code skill](#adapting-a-claude-code-skill)).

## Invoking a skill

### By you

| You type | Where | What the model receives |
| --- | --- | --- |
| `/<SKILL_NAME> <args>` | The TUI, at the start of the message | The body with the arguments filled in, as described above |
| `$<SKILL_NAME>` anywhere in a message | The TUI, `jjcn exec` and other clients | Your message, and the whole `SKILL.md` attached |
| `$` | The TUI | Opens the list of skills; choose one to insert it |

- `/<SKILL_NAME>` works for every skill jjcn lists, of either kind, unless the skill says
  `user-invocable: false`. The message is sent as typed with the skill attached.
- Only the first skill of a message is taken from `/`: in `/skill-a /skill-b text`, the rest of
  the line is the arguments of `skill-a`.
- `/<SKILL_NAME> <args>` is a feature of the TUI. In [`jjcn exec`](./exec.md), use
  `$<SKILL_NAME>` and write what you want in the message itself.
- A skill with `paths` cannot be attached with `$` before one of its files has been worked on.

### By the model

The model always sees the list of enabled skills that allow it (name, description, path). To use
one, it invokes the `Skill` tool with `skill` (the name) and `args`:

| | What happens |
| --- | --- |
| Placeholders | Filled as for `/<name> <args>` |
| `allowed-tools`, `disallowed-tools` | Applied for the turn |
| `context: fork` | The skill runs in a subagent, when the `Agent` tool is available |
| `Skill(<name>)` permission rules of Claude Code's settings | Checked before the skill is loaded |

The `Skill` tool returns `Launching skill: <name>` followed by the expanded text, refuses a skill
with `disable-model-invocation`, and reports `Unknown skill: <name>` for a name that is not in the
list.

To keep the model from using a skill on its own, set `disable-model-invocation: true` in the
frontmatter or `policy.allow_implicit_invocation: false` in `agents/openai.yaml`.

### Long skills

A skill that you invoke with `/` or `$` is attached whole, whatever its length, in the TUI and in
`jjcn exec`. The one exception is a skill of a plugin in the Agent Plugins format (a plugin with
`plugin.json` at its root): its text is cut at 8,000 bytes after the placeholders are filled, and
jjcn warns ``Skill `<SKILL_NAME>` exceeded the main prompt context limit and was truncated.``
A long `SKILL.md` still fills the context, so keep it short, and move detail into files beside it
that the instructions tell the model to read.

The text of a skill the model invoked is kept whole in the conversation, however long it is,
where the output of a command would be cut.

### When the context is compacted or folded

A skill's text stays in the conversation until the context is made smaller. Then jjcn takes the
text out and leaves a reference to the skill, `SKILL "<name>"`, so that the model still knows
which skills it was following and reads one again only when the work ahead needs it:

- After a compaction, each skill the model invoked through the `Skill` tool stays as the call
  that invoked it, with a line in place of the text: `SKILL "<name>" was invoked here`, that its
  instructions still bind the work it covers, and that the `Skill` tool reads it again. A skill
  invoked several times stays once, where it was invoked last.
- When the model [folds](./context-folding.md) a stretch that holds a skill's text, the fold's
  header lists the skills folded with it in the same form.

jjcn's instructions to the model explain the form: before work a skill covers, invoke the skill
again, which returns its whole text as it is on disk then; for other work, leave it unread.

A skill you attached with `/` or `$` is not kept across a compaction: your message, which names
the skill, is.

## Listing, enabling and disabling

### In the TUI

`/skills` opens a menu with two entries:

- **List skills** opens the same list as typing `$`.
- **Enable/Disable Skills** shows every skill with a checkbox. Type to search, press Space or
  Enter to switch one, Esc to close. Each change is saved at once to `config.toml`: disabling
  a skill adds a `[[skills.config]]` entry with the skill's path, and enabling it removes that
  entry. A skill disabled by a `name` entry cannot be enabled here.

A disabled skill is not shown to the model, not listed for `/` or `$`, and not found by the
`Skill` tool.

### In config.toml

```toml
# Disable one skill by the path of its SKILL.md
[[skills.config]]
path = "<ABSOLUTE_PATH_TO_SKILL_MD>"
enabled = false

# Disable every skill of this name, wherever it is found
[[skills.config]]
name = "<SKILL_NAME>"
enabled = false
```

- An entry has either `path` or `name`. An entry with both, or with neither, is ignored.
- Entries are applied in order, and a later entry wins for the skills it matches.
- These entries are read from the user's `config.toml` and from `-c` overrides on the command
  line, not from a project's `.codex/config.toml`.
- This is also the way to hide a Claude Code skill from jjcn while keeping it in Claude Code.

Other keys of the `[skills]` table:

| Key | Default | What it does |
| --- | --- | --- |
| `skills.bundled.enabled` | `true` | `false` turns off the built-in skills. |
| `skills.include_instructions` | `true` | `false` stops jjcn from giving the model the list of skills. |
| `skills.max_context_tokens` | 5% of the model's context window | The most tokens the list of skills may take. A value above 100,000 counts as 100,000. When the context window is not known and the key is not set, the limit is 8,000 characters. |

When the list does not fit the limit, jjcn shortens or removes descriptions and may leave skills
out of the model's list. When skills are left out, it shows a warning that starts with
`Exceeded skills context budget`. A skill left out of the list can still be invoked by you.

See [Configuration](./config.md) for where `config.toml` is and how its layers work.

### From Claude Code's settings

`skillOverrides` in Claude Code's settings files is applied to skills that do not come from a
plugin: `"off"` disables a skill, `"user-invocable-only"` keeps the model from invoking it, and
`"name-only"` lists it without its description.

## Things that are easy to miss

- A skill with `paths`, or one set to `"off"` in Claude Code's `skillOverrides`, still shows in
  the `/` and `$` lists of the interface. Choosing it sends your message without the skill, and
  nothing says so.
- A `[[skills.config]]` entry without `enabled` makes the whole `[skills]` table of that file
  invalid: every entry in it is ignored, with only a line in the log.
- Skill names are compared with upper and lower case kept apart, for `/`, `$` and the `Skill`
  tool.
- `$PATH`, `$HOME`, `$USER`, `$SHELL`, `$PWD`, `$TMPDIR`, `$TEMP`, `$TMP`, `$LANG`, `$TERM` and
  `$XDG_CONFIG_HOME` are never taken as skills, so a skill with such a name cannot be invoked
  with `$`.
- A `SKILL.md` that is itself a symbolic link to a file is not found. A linked folder is.
- A description longer than 1,024 characters is cut in the list the model gets.
- An error anywhere in `agents/openai.yaml`, or a value in `policy.products` that jjcn does not
  know, drops that whole file without a message, `allow_implicit_invocation: false` included.

## Built-in skills

jjcn carries five skills inside the program and writes them to `$CODEX_HOME/skills/.system` at
start. That folder is replaced when the program's copy changes, so do not edit it.

| Skill | What it is for |
| --- | --- |
| `skill-creator` | Writes a new skill or changes one. It creates the folder under `$CODEX_HOME/skills` unless you name another place. Invoke it with `$skill-creator` and a description of the skill you want. |
| `skill-installer` | Lists and installs skills from the `openai/skills` repository on GitHub, or from another GitHub repository or path that you name, into `$CODEX_HOME/skills/<SKILL_NAME>`. It stops when that folder already exists. It needs network access. Invoke it with `$skill-installer`. |
| `imagegen` | Generates or edits bitmap images. |
| `openai-docs` | Answers questions about how Codex and ChatGPT Work behave, and helps with a first OpenAI API integration. |
| `review-agent` | Reviews a code change. The model does not pick it by itself. |

These skills come from Codex and their text speaks of Codex. Claude Code's own bundled skills
are not part of jjcn.

To install a skill by hand, copy its folder into one of the directories of
[Where skills are found](#where-skills-are-found). No command or restart is needed beyond that.

## Adapting a Claude Code skill

A Claude Code skill in `~/.claude/skills` or `.claude/skills` works in jjcn without any change:
it is listed, and `/<SKILL_NAME> <args>` expands it as Claude Code does. The points below make
it work well in every case.

1. **Replace inline shell commands.** jjcn does not run ```` ```! ```` blocks or ``!`<command>` ``.
   Write an instruction instead, for example "First run `git status --short` and read its
   output."
2. **Do not rely on `@<file>`.** Tell the model to read the file, with a path that starts at
   `${CLAUDE_SKILL_DIR}` or at the repository root.
3. **Write a description that says when to use the skill.** The model has only the list entry
   to decide from before it invokes the skill.
4. **Make the body readable without expansion.** A skill attached with `$<SKILL_NAME>` is given
   as it is on disk, with `$ARGUMENTS` still in it. Say in words what the arguments are ("the
   text after the command is the file to review").
5. **Map the model of a forked skill.** For `context: fork` with `model`, add the Claude model
   name to `[hooks.models]` in `ccn-config.toml`; without an entry the skill's `model` is left
   out.
6. **Remove what jjcn ignores, or accept that it is ignored.** `hooks` in the frontmatter are not
   registered, `shell` is not used, and `model` and `effort` do not change a skill that runs in
   the main conversation.
7. **Mind the name.** jjcn uses `name` from the frontmatter and falls back to the folder's name.
   If the two differ, the skill is `/<name>` here.
8. **Add `agents/openai.yaml` only if you need it**, for a display name or to set
   `allow_implicit_invocation`.

The same skill keeps working in Claude Code after these changes.

## See also

- [Claude Code compatibility](./claude-compat.md): every difference from Claude Code, with its
  status.
- [Configuration](./config.md) and the [example configuration](./example-config.md).
- [Slash commands](./slash_commands.md).
- [AGENTS.md](./agents_md.md), for instructions that should apply to every task instead of one
  kind of task.
