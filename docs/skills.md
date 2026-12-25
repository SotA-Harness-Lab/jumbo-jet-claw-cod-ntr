# Skills

A skill is a folder with a `SKILL.md` file: instructions for one kind of task, with its scripts
and reference files beside it. The model sees a list of the skills (name, description, path),
and a skill's text enters the conversation only when the skill is used.

jjcn reads Codex's skills and Claude Code's skills and custom commands, each where it already
is, as one feature. The comparison with Claude Code is in
[Claude Code compatibility](./claude-compat.md#skills-slash-commands-and-invoking-them).

## A first skill

The name and text below are only an example.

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

Add one line to the unreleased section of `CHANGELOG.md` that describes this change: $ARGUMENTS
```

In `jjcn`, type:

```text
/changelog-entry Crash on an empty input file
```

The model receives the body with `$ARGUMENTS` replaced by your text. It also picks the skill by
itself when a request matches the description.

A running session takes up a changed skill at the next message, up to 10 seconds after a `.md`
file or a folder changed in a skill directory. A plugin's skills, and a change to another file
alone, need a new session.

## Where skills are looked for

All directories are read, also in an untrusted project. Skills are ordered by scope (project,
user, system, admin), then by name, then by path. Where a name is taken twice, the first one
wins ([Two skills with the same name](#two-skills-with-the-same-name)).

| Scope | Directory | Holds |
| --- | --- | --- |
| project | `.agents/skills` in each directory from the project root down to the working directory | Codex skills |
| project | `.claude/skills` in the same directories | Claude Code skills |
| project | `.claude/commands` in the same directories | Claude Code commands |
| project | `skills` in a project's `.codex` folder that jjcn loads configuration from | Codex skills |
| user | `$CODEX_HOME/skills` (`~/.codex/skills` by default) | Codex skills |
| user | `~/.agents/skills` | Codex skills |
| user | `~/.claude/skills` | Claude Code skills |
| user | `~/.claude/commands` | Claude Code commands |
| user | Installed plugins | Skills and commands, named `<PLUGIN_NAME>:<SKILL_NAME>` |
| system | `$CODEX_HOME/skills/.system` | [Built-in skills](#built-in-skills), written by jjcn |
| admin | `skills` next to the system configuration file (`/etc/codex/skills` on Unix) | Codex skills |
| admin | `.claude/skills` and `.claude/commands` in Claude Code's managed directory (`/etc/claude-code`, on macOS `/Library/Application Support/ClaudeCode`) | Claude Code skills and commands |

- The project root is the nearest directory at or above the working directory that holds a
  `project_root_markers` entry (`.git` by default). Without one, only the working directory is
  searched.
- `~/.claude` is the directory `CLAUDE_CONFIG_DIR` names when it is set.
- The `.claude/skills` of a directory below the working directory is found once a tool call
  works on a file there, unless the project is marked untrusted.
- The `.claude/skills` of a directory added with `--add-dir` is found too.
- The `/` and `$` lists do not show the skills of these two cases; a typed `$<SKILL_NAME>` and
  the `Skill` tool find them.

### What counts as a skill

| In | A skill is |
| --- | --- |
| A skills directory | Every folder that holds a file named exactly `SKILL.md`, up to 6 levels down |
| A commands directory | Every `.md` file, named after its path without `.md`, folders joined with `:` (`commands/git/commit.md` is `git:commit`); its `name` field is ignored |
| A commands directory | A subfolder with a `SKILL.md`: one command named after the folder |

- Folders whose name starts with a dot are skipped.
- Symbolic links to folders are followed, except in the built-in directory, and a skill reached
  twice is listed once. A `SKILL.md` that is itself a link is not found.
- One directory is searched up to 2,000 folders.

### Two skills with the same name

Both stay in the list.

| Invoked by | Takes |
| --- | --- |
| The `Skill` tool, `/<SKILL_NAME>`, a typed `$<SKILL_NAME>` in the TUI | The first enabled skill of that name. When it says `user-invocable: false`, `/<SKILL_NAME>` runs no skill. |
| The `$` list | The skill you choose, by its path |
| `$<SKILL_NAME>` in `jjcn exec` | No skill, when two enabled skills have the name |

- A skill takes the place of the built-in slash command of its name. An alias of a built-in
  command and a service-tier command keep their name; `$<SKILL_NAME>` attaches a skill of that
  name.
- A skill of a nested `.claude/skills` whose name is taken is named by its directory relative
  to the working directory, such as `apps/web:deploy`.

## The skill folder

```text
<SKILL_NAME>/
  SKILL.md             required: frontmatter and instructions
  scripts/             optional: programs the instructions tell the model to run
  references/          optional: longer documents the model reads when it needs them
  assets/              optional: templates and other files to reuse
  agents/openai.yaml   optional: Codex's own settings for the skill
```

Only `SKILL.md` and `agents/openai.yaml` have a fixed name and place. The model reads the other
files only when `SKILL.md` sends it there, by a path relative to the folder or with
`${CLAUDE_SKILL_DIR}`.

## SKILL.md

`SKILL.md` starts with YAML frontmatter between two `---` lines, followed by the instructions.

| | Codex skill directories | Claude Code skill and command directories |
| --- | --- | --- |
| No frontmatter | Not loaded | Loaded |
| No `name` | The folder's name | The folder's name; a command is always named after its file |
| No `description` | The first non-empty line of the body, without `#` marks, cut to 100 characters; not loaded when the body is empty too | The same; with an empty body, `Skill`, or `Custom command` for a command |

- A name has at most 64 characters. After `$` only letters, digits, `_`, `-` and `:` can be
  typed, and upper and lower case are kept apart.
- Boolean fields accept `true`, `yes`, `on`, `1` and `false`, `no`, `off`, `0`, in any case.
- A file that cannot be loaded gives a warning in the TUI with its path and the reason.

### Frontmatter fields

Every field works in a skill of either kind. The tools they name are those of the
[Claude tool set](./claude-compat.md#claude-tool-set).

| Field | What it does |
| --- | --- |
| `name` | What you type after `/` or `$`, and what the model sees. |
| `description` | Shown to the model in its list, cut at 1,024 characters, and in the TUI. The model decides from it whether to use the skill. |
| `when_to_use` | Added to the description as ` - <text>`. |
| `metadata.short-description` | Shown in the TUI's lists in place of `description`. |
| `argument-hint` | Shown after the name in the slash popup, and dimmed in the input once `/<SKILL_NAME>` and one space are typed. |
| `arguments` | Names for the positional arguments, as a list or one string with spaces. Each is `$<name>` in the body, and the input shows those not yet given as `[name] [name]`. A name made only of digits is ignored. |
| `disable-model-invocation` | With `true`, the skill is not offered to the model and the `Skill` tool refuses it. `policy.allow_implicit_invocation` of `agents/openai.yaml` wins over it. |
| `user-invocable` | With any value other than true, the skill is left out of the slash popup and `/<SKILL_NAME>` is an unknown command. The model and `$<SKILL_NAME>` still use it. |
| `paths` | Globs relative to the working directory, as a list or a comma-separated string. The skill stays out of the model's list, the `Skill` tool and `$<SKILL_NAME>` until a tool call works on a file a glob covers. |
| `allowed-tools` | Permission rules such as `Read` or `Bash(git add *)`, as a list or a string. The tools they cover run without asking for the rest of the turn that invokes the skill. Deny and ask rules still win. |
| `disallowed-tools` | A call of a tool it names is refused, from the skill's start until your next message. |
| `context` | With `fork`, a skill the model invokes through the `Skill` tool runs in a subagent. Needs the `Agent` tool. Invoked with `/` or `$`, the skill runs in the main conversation. |
| `agent` | The subagent type of a `context: fork` skill; `general-purpose` when left out. |
| `background` | With `false`, the model waits for a `context: fork` skill's subagent. Otherwise the subagent runs in the background, except in `jjcn exec`, in a VS Code client, with `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1`, and while a subagent of an earlier invocation of the same skill is still running. |
| `model` | A Claude model name, mapped to a Codex model by `[hooks.models]` of `ccn-config.toml`; left out without an entry, and for `inherit`. Used for the turn of `/<SKILL_NAME>`, and by a `context: fork` skill's subagent. |
| `effort` | `low`, `medium`, `high`, `xhigh` or `max`, for the rest of the turn that invokes the skill, or for a `context: fork` skill's subagent. |
| `shell` | Read, but commands always run through `Bash`. |
| `hooks` | Hooks in the shape of a settings file's `hooks`, which run from the skill's invocation to the end of the session, the skill's folder as `CLAUDE_PLUGIN_ROOT`. A handler with `once: true` runs until its first success. A project's skill brings them once the project is trusted. A `context: fork` skill the `Skill` tool runs in a subagent brings none. |

`version` has no effect
([Not yet implemented](./claude-compat.md#skills-and-slash-commands-1)).

The skills of one source (the project's, yours, one plugin's) bring at most 1,024 hooks in a
session, whose matchers total at most 16,384 characters, a matcher counted once for each hook
under it. A skill past either limit brings none of its hooks, with a warning.

### agents/openai.yaml

A skill of either kind may have this file; a commands file has none.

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

| Key | What it does |
| --- | --- |
| `interface.display_name` | The name in the TUI's lists, at most 64 characters. The name to type stays `name`. |
| `interface.short_description` | The description in the TUI's lists, at most 1,024 characters, before `metadata.short-description` and `description`. |
| `interface.icon_small`, `interface.icon_large` | Relative paths under the skill's `assets/`. Another path is ignored. |
| `interface.brand_color` | A colour as `#RRGGBB`. |
| `interface.default_prompt` | A prompt that uses the skill, at most 1,024 characters, for clients that offer one. |
| `policy.allow_implicit_invocation` | `false` keeps the model from using the skill on its own. Default: `true`. |
| `policy.products` | A list of `codex`, `chatgpt`, `atlas`. A skill whose list does not name `codex` is not loaded. |
| `dependencies.tools` | Tools the skill needs. Each entry needs `type` and `value`; `description`, `transport` (`streamable_http` by default, or `stdio`), `url`, `command` and `oauth.callbackPort` are optional. |

An error anywhere in the file, or an unknown value in `policy.products`, drops the whole file
without a message, `allow_implicit_invocation: false` included. The skill still loads.

When you invoke a skill with `/` or `$` in the TUI and an `mcp` dependency is not among your MCP
servers, jjcn asks `Install MCP servers?`. `Install` adds the server to your `config.toml` and
starts its login.

| Case | What happens |
| --- | --- |
| Approval policy `never` | Installed without asking when the session has full write access to the disk; skipped otherwise |
| `jjcn exec`, or a skill the model picks | Nothing is asked or installed |
| `skill_mcp_dependency_install = false` under `[features]` | Nothing is asked or installed |

## Text substitutions

| Placeholder | Replaced by | `/<name> <args>` and the `Skill` tool | `$<name>` |
| --- | --- | --- | --- |
| `$ARGUMENTS` | The arguments as typed | yes | no |
| `$ARGUMENTS[N]`, `$N` | The N-th argument, counted from 0 | yes | no |
| `$<name>` for a name in `arguments` | The argument at that name's position; empty when not given | yes | no |
| `${CLAUDE_SKILL_DIR}` | The folder that holds `SKILL.md` | yes | yes |
| `${CLAUDE_SESSION_ID}` | The id of the jjcn thread | yes | yes |
| `${CLAUDE_PROJECT_DIR}` | The project directory, as hooks receive it | yes | yes |
| `${CLAUDE_EFFORT}` | The current reasoning effort, when the model has one | yes | yes |
| `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`, `${user_config.<KEY>}` | In a plugin's skill: its install path, its data directory and its options | yes | yes |

- Arguments are split as a shell splits them: spaces separate, quotes keep a phrase together, a
  backslash escapes the next character. Operators and globs stay as words.
- `$ARGUMENTS[N]` and `$N` stay as written when there is no N-th argument.
- When no placeholder received an argument, the arguments are added at the end as
  `ARGUMENTS: <args>`.
- With `/<name> <args>` and the `Skill` tool, the body is headed
  `Base directory for this skill: <dir>` and the frontmatter is left out.
- With `$<name>` the file is given whole, as it is on disk.
- An `@<file>` is not attached. Tell the model in words to read the file.

## Shell commands in a skill

With `/<name> <args>` and the `Skill` tool, each ```` ```! ```` block and each inline
``!`<command>` `` (at the start of a line or after a space) runs before the model gets the
skill, and its output takes its place:

````markdown
Changed files: !`git diff --name-only`

```!
git log -1 --format=%s
```
````

- Each command is a `Bash` call in the sandbox, with the skill's `allowed-tools` allowed. Nobody
  is asked: a command that would need an approval is refused. Under "Approve for me" the model
  is told to run it first instead.
- A command that is denied, refused or fails stops the skill: the `Skill` tool returns
  `Shell command failed for pattern "..."` (or `permission check failed`), and `/<name>` ends
  the turn with that warning.
- `$<name>` leaves the commands as written.
- `"disableSkillShellExecution": true` in Claude Code's settings puts
  `[shell command execution disabled by policy]` in place of each command.

## Invoking a skill

| You type | Where | What the model receives |
| --- | --- | --- |
| `/<SKILL_NAME> <args>` at the start of the message | The TUI | The body with the arguments filled in |
| `$<SKILL_NAME>` anywhere in a message | The TUI, [`jjcn exec`](./exec.md) and other clients | Your message, and the whole `SKILL.md` attached |
| `$` | The TUI | Opens the list of skills; choose one to insert it |

- In `/skill-a /skill-b text`, the rest of the line is the arguments of `skill-a`.
- `$PATH`, `$HOME`, `$USER`, `$SHELL`, `$PWD`, `$TMPDIR`, `$TEMP`, `$TMP`, `$LANG`, `$TERM` and
  `$XDG_CONFIG_HOME` are never taken as skills.
- A skill with `paths`, or one set to `"off"` in `skillOverrides`, still shows in the `/` and
  `$` lists. Choosing it sends your message without the skill, and nothing says so.

The model invokes a skill with the `Skill` tool (`skill`, `args`). The tool checks the
`Skill(<name>)` permission rules of Claude Code's settings, fills the placeholders, and returns
`Launching skill: <name>` with the text, or `Unknown skill: <name>`.

A skill is attached whole, whatever its length. A skill of a plugin with `plugin.json` at its
root is cut at 8,000 bytes when you invoke it, with a warning.

### When the context is compacted or folded

jjcn takes a skill's text out and leaves a reference, `SKILL "<name>"`. The model invokes the
skill again before work the skill covers, and gets its text as it is on disk then.

- After a compaction, a skill the model invoked stays as the call that invoked it, with
  `SKILL "<name>" was invoked here` in place of the text.
- A skill invoked several times stays once, where it was invoked last.
- A [fold](./context-folding.md) over a skill's text lists the skill in its header.
- A skill you attached with `/` or `$` is not kept across a compaction; your message that names
  it is.

## Enabling and disabling

`/skills` opens a menu: **List skills**, the list `$` opens, and **Enable/Disable Skills**,
where Space or Enter switches a skill and saves at once to `config.toml`. A disabled skill is
not shown to the model, not listed for `/` or `$`, and not found by the `Skill` tool.

```toml
# One skill, by the path of its SKILL.md
[[skills.config]]
path = "<ABSOLUTE_PATH_TO_SKILL_MD>"
enabled = false

# Every skill of this name
[[skills.config]]
name = "<SKILL_NAME>"
enabled = false
```

- An entry has either `path` or `name`; one with both or neither is ignored. A later entry wins.
- An entry without `enabled` makes the whole `[skills]` table of that file invalid, with only a
  line in the log.
- The entries are read from your `config.toml` and `-c` overrides, not from a project's
  `.codex/config.toml`.
- A skill disabled by a `name` entry cannot be enabled in the menu.

| Key | Default | What it does |
| --- | --- | --- |
| `skills.bundled.enabled` | `true` | `false` turns off the built-in skills. |
| `skills.include_instructions` | `true` | `false` stops jjcn from giving the model the list of skills. |
| `skills.max_context_tokens` | 5% of the model's context window | The most tokens the list may take, at most 100,000. With an unknown context window and no value, 8,000 characters. |

When the list does not fit, jjcn shortens or removes descriptions and may leave skills out, with
a warning that starts with `Exceeded skills context budget`. You can still invoke such a skill.

`skillOverrides` in Claude Code's settings files applies to skills outside plugins:

| Value | Effect |
| --- | --- |
| `"off"` | Disables the skill |
| `"user-invocable-only"` | Keeps the model from invoking it |
| `"name-only"` | Lists it without its description |

## Built-in skills

jjcn writes seven skills to `$CODEX_HOME/skills/.system` at start and replaces that folder when
its own copy changes, so do not edit it. Their text speaks of Codex.

| Skill | What it is for |
| --- | --- |
| `skill-creator` | Writes or changes a skill, under `$CODEX_HOME/skills` unless you name another place. |
| `skill-installer` | Lists and installs skills from the `openai/skills` repository on GitHub, or a repository or path you name, into `$CODEX_HOME/skills/<SKILL_NAME>`. Stops when that folder exists. Needs network access. |
| `imagegen` | Generates or edits bitmap images. |
| `openai-docs` | Answers questions about how Codex and ChatGPT Work behave, and helps with a first OpenAI API integration. |
| `review-agent` | Reviews a code change. The model does not pick it by itself. |
| `create-statusline` | Builds a status line provider as an MCP server. The model does not pick it by itself. |
| `match-settings-to-the-task` | Changes the session's own settings to fit the task. Present only with `features.config_tools` on (off by default). |

To install a skill by hand, copy its folder into one of the directories of
[Where skills are looked for](#where-skills-are-looked-for).
