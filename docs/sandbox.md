# The sandbox and approvals

Two settings decide what the model may do on your machine:

- The **sandbox** is a limit the operating system enforces on every command the model runs: which
  files the command may write, and whether it may use the network.
- The **approval policy** decides when jjcn stops and asks before an action that the sandbox does
  not cover, such as a command that wants to run without the sandbox.

The two are independent. The sandbox is the hard limit. Approvals are how something gets past it,
one action at a time, with your consent.

jjcn takes both from Codex and changes several things in them, each said where it comes up below.
Claude Code's permission rules and `PreToolUse` hooks also decide whether a tool call is asked
about; see [Claude Code permission rules and hooks](#claude-code-permission-rules-and-hooks).
For the modes at a glance, and what happens to each kind of call in each of them, see
[Permission modes](./permissions.md).

## What you start with

The first time you start `jjcn` in a folder, it asks whether you trust the folder ("Trust and
continue", or "Quit"). After that, the starting point depends on the trust saved for the folder
(see [Project trust](#project-trust)):

| The folder is | Sandbox | Approval policy |
| --- | --- | --- |
| trusted | `workspace-write` | `on-request` |
| marked untrusted in `config.toml` | `workspace-write` | every command is asked about, unless a [command rule](./execpolicy.md) allows it |
| neither (no saved decision) | `read-only` | `on-request` |

This holds when neither `config.toml` nor the command line sets the sandbox or the approval policy.
`jjcn exec` is different in one point: it never asks, so its approval policy is `never` unless you
set another (see [exec.md](./exec.md)).

In a trusted folder this means: the model reads any file, edits files in the folder, and runs
commands inside the sandbox without asking. It asks before it edits a file elsewhere, and a
command asks before it runs without the sandbox, for example to reach the network.

## The sandbox modes

| `sandbox_mode` | Commands may read | Commands may write | Network |
| --- | --- | --- | --- |
| `read-only` (the default without a trust decision) | every file | nothing | off |
| `workspace-write` | every file | the working directory, the directories added with `--add-dir` or `writable_roots`, `/tmp`, and the directory `$TMPDIR` names | off, unless `network_access = true` |
| `danger-full-access` | every file | every file | on |

`danger-full-access` means no sandbox at all.

### Paths that stay read-only inside a writable directory

In `workspace-write`, these stay read-only in every writable directory, with everything below them:

- `.git`, whether it is a directory or a file. When `.git` is a file that points to another
  directory (`gitdir: ...`, as in a worktree or a submodule), that directory is protected too.
- `.agents`, when it exists as a directory.
- `.codex`, when it exists as a directory. In the working directory it is protected even before
  it exists, so that the model cannot create it unasked.
- `.aws`, when it exists as a directory.

So a sandboxed command can change your files but cannot commit, change Git hooks, or change the
project's jjcn configuration. A `git commit` needs your approval to run without the sandbox.

`.claude` is not on this list: a sandboxed command may write to a project's `.claude` directory.

### Settings for `workspace-write`

In `~/.codex/config.toml`:

```toml
sandbox_mode = "workspace-write"

[sandbox_workspace_write]
writable_roots = ["<DIR>"]      # more directories that commands may write to
network_access = false          # true lets sandboxed commands use the network
exclude_tmpdir_env_var = false  # true makes the directory $TMPDIR names read-only
exclude_slash_tmp = false       # true makes /tmp read-only
```

All four keys are optional; the values shown are the defaults (`writable_roots` is empty by
default). Paths in `writable_roots` are absolute.

A sandboxed command that has no network access gets the environment variable
`CODEX_SANDBOX_NETWORK_DISABLED=1`. On macOS a sandboxed command also gets `CODEX_SANDBOX=seatbelt`.
A script or a test can read these to skip what cannot work there.

### Permission profiles

A permission profile is the newer way to describe the same thing, with finer control. The three
built-in profiles match the three modes: `:read-only`, `:workspace` and `:danger-full-access`. You
can define your own under `[permissions.<NAME>]` and select one with `default_permissions`:

```toml
default_permissions = "<NAME>"

[permissions.<NAME>]
extends = ":workspace"            # start from :read-only, :workspace or another profile

[permissions.<NAME>.filesystem]
"<DIR>" = "read"                  # "read", "write" or "deny"

[permissions.<NAME>.filesystem.":workspace_roots"]
"**/*.env" = "deny"               # a path or pattern inside each workspace directory

[permissions.<NAME>.network]
enabled = false
```

- A profile's own name cannot start with `:`, and a profile cannot extend `:danger-full-access`.
- Besides absolute paths, the `filesystem` table accepts `:root` (the whole filesystem),
  `:minimal` (the system paths that common programs need), `:workspace_roots`, `:tmpdir` and
  `:slash_tmp`.
- `deny` blocks reading as well as writing. For the same path, `deny` wins over `write`, and
  `write` wins over `read`.
- `[permissions.<NAME>.workspace_roots]` maps a directory to `true` to make it a workspace
  directory of that profile.

Use either `sandbox_mode` with `[sandbox_workspace_write]`, or `default_permissions`, not both.
`--sandbox` on the command line always selects by mode. When several configuration files are
loaded, the file with the higher precedence decides which of the two is used. A profile you select
by name ignores `[sandbox_workspace_write]`.

## The approval policies

| `approval_policy` | What it does |
| --- | --- |
| `on-request` (the default) | Commands run in the sandbox without asking. jjcn asks when the model requests a run without the sandbox, when a file edit goes outside the writable directories, when a [command rule](./execpolicy.md) says to ask, and for a command jjcn recognises as dangerous. |
| `never` | jjcn never asks on its own account. With a sandbox, whatever would need a question is refused, and the model is told so. Without one it is [Full Access](#full-access), where it runs. |
| `{ granular = { ... } }` | Like `on-request`, but you choose which kinds of question may reach you. The other kinds are refused without asking. |

The granular form names each kind of question:

```toml
approval_policy = { granular = { sandbox_approval = true, rules = true, mcp_elicitations = true, request_permissions = false, skill_approval = false } }
```

| Key | The questions it lets through |
| --- | --- |
| `sandbox_approval` | running a command without the sandbox, or editing outside the writable directories |
| `rules` | a command rule with the decision `prompt` |
| `mcp_elicitations` | questions an MCP server asks you |
| `request_permissions` | the model's requests for more permissions (`false` when left out) |
| `skill_approval` | approval to run a skill's script (`false` when left out) |

`sandbox_approval`, `rules` and `mcp_elicitations` must be given.

`approval_policy = "untrusted"` is no longer accepted: jjcn stops at startup with
`approval_policy = "untrusted" is no longer supported; remove this setting`. To be asked about
every command in one folder, mark that folder untrusted instead (see [Project trust](#project-trust)).
`on-failure` in an old configuration file is read as `on-request`.

## How the two settings combine

| Sandbox | Approval policy | In practice |
| --- | --- | --- |
| `workspace-write` | `on-request` | The usual way to work. Edits and commands inside the working directory go ahead. Leaving the sandbox, or editing elsewhere, asks first. |
| `read-only` | `on-request` | The model reads and runs commands that change nothing. Every file edit asks first. |
| `workspace-write` | `never` | The model works inside the working directory. Anything beyond it is refused, with no question. For runs nobody attends. |
| `read-only` | `never` | The model can only read and run commands that change nothing. Every edit is refused. |
| `danger-full-access` | `on-request` | No sandbox. Commands run directly; jjcn asks only for a command it recognises as dangerous or that a rule says to ask about. |
| `danger-full-access` | `never` | [Full Access](#full-access): no sandbox, and no questions on jjcn's own account. Commands it recognises as dangerous run too. What your own rules and hooks ask about is still asked. |

## Changing the mode

### In a session: `/permissions`

`/permissions` opens a list. Choosing an entry changes the running session:

| Entry | Sandbox | Approval policy | Who answers |
| --- | --- | --- | --- |
| Ask for approval | `workspace-write` | `on-request` | you |
| Approve for me | `workspace-write` | `on-request` | [automatic review](#automatic-review) |
| Full Access | `danger-full-access` | `never` | nobody |
| Read Only | `read-only` | `on-request` | you |

Below these come the permission profiles you defined in `config.toml`, by name. "Full Access" asks
you to confirm first. "Approve for me" is listed only while the feature `guardian_approval` is on,
which it is by default.

### On the command line

| Option | Effect |
| --- | --- |
| `--sandbox <MODE>`, `-s <MODE>` | The sandbox mode: `read-only`, `workspace-write` or `danger-full-access`. |
| `--ask-for-approval <POLICY>`, `-a <POLICY>` | The approval policy: `on-request` or `never`. Only for the interactive program, not for `jjcn exec`. |
| `--approve-for-me` | `workspace-write`, `on-request`, and approvals answered by automatic review. Cannot be combined with `--sandbox`, `--ask-for-approval` or the next option. |
| `--dangerously-bypass-approvals-and-sandbox` (alias `--yolo`) | `danger-full-access` and `never`: no sandbox, no questions. Only for a machine that is itself isolated, such as a container made for the task. Cannot be combined with `--ask-for-approval`. |
| `--add-dir <DIR>` | One more directory that commands may write to. May be given several times. Ignored, with a warning, when the sandbox is `read-only`. |
| `-c <KEY>=<VALUE>` | Any configuration key for this run, for example `-c sandbox_workspace_write.network_access=true`. |
| `--profile <NAME>`, `-p <NAME>` | Loads `~/.codex/<NAME>.config.toml` on top of `config.toml`, so that you can keep a set of these settings under a name. |

### In `config.toml`

```toml
approval_policy = "on-request"
sandbox_mode = "workspace-write"
```

See [config.md](./config.md) for where configuration files are read from.

## When the sandbox stops a command

A command that tries something the sandbox forbids fails, usually with "permission denied" or a
network error. What happens next depends on the approval policy:

- `on-request`, with you answering approvals: the failure goes back to the model. The model can
  then run the command again and request that it runs without the sandbox, with a short reason.
  That request is what you see as an approval prompt. jjcn does not retry without the sandbox by
  itself.
- `on-request`, with [automatic review](#automatic-review): jjcn puts a retry without the sandbox
  to the reviewer at once, since nobody is interrupted by the question.
- `never`: the failure goes back to the model, and the model cannot request anything more.
- In a folder marked untrusted, and with `granular` when `sandbox_approval = true`, jjcn itself asks
  whether to run the failed command again without the sandbox.

The model can also request a run without the sandbox from the start, when it expects the command
to need it (`git commit`, `npm install`).

With the Claude tool set on, `Bash` with `dangerouslyDisableSandbox: true` is the same request, and
it goes through the same approval.

Some commands cannot work in the sandbox at all. `sudo` is one: the sandbox is made of exactly
what stops it (a user namespace, no capabilities, no new privileges). A call that runs one of the
commands listed here therefore requests a run without the sandbox from the start, in place of
failing inside it first. Who approves that is the same as for any such request: you, or the
reviewer under automatic review.

```toml
# ~/.codex/ccn-config.toml
[harness]
unsandboxed_commands = ["sudo", "su", "doas"]   # the default; [] turns it off
```

A command is found by its name at the start of a plain command (`cd /tmp && sudo make install`).
A script too involved to split into plain commands is left as it is, and so is a session that
cannot ask.

A command that a [command rule](./execpolicy.md) allows runs without asking and without the
sandbox. There is one exception: while the sandbox has paths that commands may not read (`deny`
entries of a permission profile), nothing runs without the sandbox, because only the sandbox can
keep those paths unread.

## The approval prompt

A prompt shows the command or the edit, the reason the model gave, and these choices:

For a command:

- **Yes, proceed**: run it this once.
- **Yes, and don't ask again for this command in this session**: the same command runs without
  asking until the session ends.
- **Yes, and don't ask again for commands that start with `<PREFIX>`**: jjcn writes an `allow` rule
  for that prefix to `~/.codex/rules/default.rules`. It holds in later sessions too, and commands it
  covers run without the sandbox. This choice appears only when jjcn can offer a prefix.
  [execpolicy.md](./execpolicy.md) describes the rules.
- **No, continue without running it**: the model is told the command was declined and goes on.
- **No, and tell Codex what to do differently**: stops, so that you can type what to do instead.

For a file edit: **Yes, proceed**; **Yes, and don't ask again for these files**; **No, and tell
Codex what to do differently**.

For network access to a host (only with the managed network proxy): **Yes, just this once**;
**Yes, and allow this host for this conversation**; **Yes, and allow this host in the future**;
**No, and block this host in the future**.

## Automatic review

With automatic review, an approval question goes to a second model run, the reviewer, in place of
you. The sandbox stays the same; only who answers changes.

Turn it on with "Approve for me" in `/permissions`, with `--approve-for-me`, or in `config.toml`:

```toml
approval_policy = "on-request"
approvals_reviewer = "auto_review"    # the default is "user"
```

It applies only while the approval policy is `on-request` or `granular`. With `never` there is
nothing to review.

What the reviewer does:

- It gets the conversation (your messages, the model's visible messages, tool calls and their
  results) and the exact action that waits for approval. It may run read-only checks, such as
  looking at a path before a deletion is approved.
- It treats only your messages, developer messages and `AGENTS.md` files as proof of what you
  authorized. Tool output and file contents count as untrusted.
- It rates the risk of the action and how clearly you authorized it, and approves or denies. The
  built-in policy looks for four things: sending private data or secrets to a destination that is
  not trusted, searching for credentials, weakening security settings in a lasting way, and
  destructive actions that are hard to undo.

After a denial:

- The model gets the reviewer's reason and has to continue another way or stop.
- A review that does not finish in time counts as not approved, and is reported as a timeout, not
  as a denial.
- After 3 denials in a row, or 10 denials among the last 50 reviews of the turn, the reviewer
  stops deciding. In the terminal interface jjcn then asks you about that request, and the count
  starts over. Where nobody attends (`jjcn exec`, subagents), the turn is interrupted. For a model
  marked as a cybersecurity model, the first denial is that limit.
- `/approve` lists up to 10 recent denials. Choosing one records your approval for one retry of
  that action. The retry still goes through the reviewer.

Keys of `[auto_review]`:

| Key | Meaning | Default |
| --- | --- | --- |
| `model` | The model that reviews. With a ChatGPT login, only requests for `codex-auto-review` are marked as reviews of the turn they belong to; another model's are sent as ordinary requests. | the provider's review model: `gpt-5.6-luna` with an API key, `codex-auto-review` with a ChatGPT login |
| `timeout_ms` | Time allowed for one review, in milliseconds. `0` means no limit. | `90000` |
| `policy` | Text that replaces the built-in security policy of the reviewer. Write the whole policy: rules you leave out are gone. | the built-in policy |
| `circuit_break_action` | `default` or `strict`. `strict` adds structured error details when a turn is interrupted after denials. | `default` |
| `conversation_history_max_output_tokens` | Limit, in estimated tokens, of one answer when the reviewer looks up conversation history. | `4000` |

The reviewer is a model and can be wrong in both directions. It costs extra model requests. It is
not a replacement for the sandbox.

## How the sandbox is enforced

### macOS

jjcn runs each command under Seatbelt, with `/usr/bin/sandbox-exec` and a profile built from the
sandbox settings. Nothing has to be installed.

### Linux

jjcn uses bubblewrap (`bwrap`) for the filesystem and for namespaces, and a seccomp filter for
system calls:

- The whole filesystem is mounted read-only, the writable directories are mounted writable on top,
  and the protected paths (`.git`, `.codex` and the others) are mounted read-only again.
- The command runs in its own user namespace and process namespace. With the network off, it also
  gets its own network namespace, and the seccomp filter refuses network system calls; Unix
  sockets stay available.
- The seccomp filter always refuses `io_uring`. While the network is off, it also refuses
  `ptrace`, `process_vm_readv` and `process_vm_writev`.
- The command gets a `/dev` of its own with only the standard devices, plus the host's GPU
  devices when the machine has them (`/dev/nvidia*`, `/dev/dri`, `/dev/kfd`), so that CUDA and
  other GPU work runs in the sandbox. These give no access to files or to the network.
  `CCN_SANDBOX_GPU=0` in the environment leaves them out.

What you need:

- `bwrap` on your `PATH`. Install the package `bubblewrap` with your system's package manager.
  Without it jjcn uses a bubblewrap that ships with it, and says so at startup.
- Permission to create user namespaces without root. When bubblewrap cannot create one, jjcn warns
  at startup: `Codex's Linux sandbox uses bubblewrap and needs access to create user namespaces.`
  Some systems restrict this, for example through AppArmor.

The older Landlock sandbox (`features.use_legacy_landlock`) is deprecated and is refused for a
sandbox that restricts the filesystem.

### WSL

WSL2 works as Linux does. WSL1 cannot create user namespaces, so jjcn refuses to run sandboxed
commands there. Use WSL2.

### Containers

Inside a container the Linux sandbox may fail, because the container does not allow new
namespaces. Then either give the container what bubblewrap needs, or, when the container itself is
the boundary you rely on, run jjcn in it with `--sandbox danger-full-access`. In that case
everything in the container is within the model's reach, your jjcn login included.

### Trying a command in the sandbox

```shell
jjcn sandbox -- <COMMAND>
jjcn sandbox --permission-profile <NAME> -- <COMMAND>
```

This runs one command under the sandbox of your platform, so that you can see what it permits. On
macOS, `--log-denials` prints what Seatbelt denied after the command ends.

## What runs outside the sandbox

The sandbox is for the commands the model runs. These are started by jjcn itself and are not
sandboxed:

- MCP servers.
- Language servers that Claude Code plugins declare (the `LSP` tool).

## Known limits inside the sandbox

- No network unless you turn it on: `git fetch`, package installs and `curl` fail in
  `workspace-write` with the default settings.
- `git commit`, and anything else that writes under `.git`, fails, because `.git` is read-only.
- `sudo`, `su` and `doas` cannot gain privileges. By default a call that runs one of them asks to
  leave the sandbox instead (see [When the sandbox stops a command](#when-the-sandbox-stops-a-command)).
- On Linux, programs that need `io_uring` do not work, and while the network is off, neither do
  debuggers and tracers that need `ptrace` (`gdb`, `strace`).
- On Linux, commands see an empty `/etc/ssh/ssh_config.d`. Settings in `/etc/ssh/ssh_config` and
  in your own SSH configuration still apply.
- On Linux, a `deny` pattern of a permission profile is expanded when a command starts. A file
  created later that matches the pattern is not hidden from that command.

## Full Access

Full Access is `danger-full-access` together with `never`: "Full Access" in `/permissions`, or
`--dangerously-bypass-approvals-and-sandbox`. It drops jjcn's own caution, not your rules:

- Commands jjcn recognises as dangerous (`rm -rf`) run. In Codex they are refused in this mode.
- A call that asks to leave the sandbox runs; there is no sandbox to leave.
- What your own configuration asks about is still asked, of you: a Claude Code `ask` rule, a
  hook's `ask`, a command rule with the decision `prompt`. The automatic reviewer is not
  consulted for these.
- Deny rules, `forbidden` rules and hooks that block still stop a call.

A run nobody attends (`jjcn exec`) cannot be asked, so there those calls are refused. For a run
that must not stop at them, `jjcn exec --dangerously-approve-everything "<PROMPT>"` is Full Access
with a yes to each of those asks; see [exec.md](./exec.md).

## Project trust

Trust is saved per folder in `~/.codex/config.toml`:

```toml
[projects."<DIR>"]
trust_level = "trusted"    # or "untrusted"
```

`<DIR>` is the folder or the root of its Git repository; an entry for the folder itself comes
first. "Trust and continue" at startup writes `trusted` for you. `untrusted` is something you
write yourself.

| | Trusted | Untrusted | No decision |
| --- | --- | --- | --- |
| Default sandbox | `workspace-write` | `workspace-write` | `read-only` |
| Default approvals | `on-request` | asks about every command no rule allows, and about every file edit | `on-request` |
| The folder's own configuration, hooks and command rules | used | not used | not used |

An explicit `approval_policy` or `sandbox_mode` replaces these defaults.

For what trust means for Claude Code's files (a project's `allow` rules, its hooks, its `env`), see
the "Incompatible" chapter of [claude-compat.md](./claude-compat.md#incompatible).

## Claude Code permission rules and hooks

This section is what jjcn adds to Codex.

Claude Code has one permission system: rules in settings files decide whether a tool call runs,
asks or is denied. Codex has the two settings described above. jjcn does not run a second approval
system beside Codex's. It reads Claude Code's rules and hands each decision to Codex's approval
path.

The rules are `permissions.allow`, `permissions.ask` and `permissions.deny` in
`~/.claude/settings.json`, `.claude/settings.json` and `.claude/settings.local.json`.

### With the Claude tool set on

With `[claude] tools = true` in `ccn-config.toml`, every call of a Claude tool is checked against
the rules before it runs:

| A rule says | What jjcn does |
| --- | --- |
| `deny` | The tool does not run. The model gets Claude Code's denial message. |
| `allow` | A `Bash`, `Write` or `Edit` call that jjcn would ask about runs without asking. It runs in the sandbox. When the call asks to leave the sandbox (`dangerouslyDisableSandbox`), a rule of your own `~/.claude/settings.json` allows that too; a rule of the project's files does not, and you are asked. An MCP tool call skips its approval. |
| `ask` | jjcn asks you, also where it would not ask otherwise and also under automatic review or Full Access, and gives the rule as the reason. The answer is not remembered for later calls. |
| nothing | jjcn decides as for Codex's own tools. |

Three points matter for safety:

- An `allow` rule of your own settings file (`~/.claude/settings.json`) is the last word on
  leaving the sandbox too, as in Claude Code: a call it covers that asks to run without the
  sandbox (`dangerouslyDisableSandbox`) does so without asking. An `allow` rule of a project's
  files (`.claude/settings.json`, `.claude/settings.local.json`), the `allowed-tools` of a skill
  and a hook's `allow` only skip the question for a call that stays in the sandbox. The reason:
  `.claude` is not among the
  [protected paths](#paths-that-stay-read-only-inside-a-writable-directory), so a sandboxed
  command can write those files, and must not be able to let itself out. A command that Codex
  forbids stays forbidden.
- An `ask` rule needs someone to ask. With a sandbox and `approval_policy = "never"`, or `granular`
  with `rules = false`, the call is denied. In a run nobody attends (`jjcn exec`) it is denied
  too, unless `--dangerously-approve-everything` is given.
- In a project that is not trusted, the project's `allow` rules are left out. Its `deny` and `ask`
  rules still apply.

Claude Code's `sandbox.*` settings, `defaultMode` and `additionalDirectories` are not applied: the
sandbox is set by `config.toml` alone. To let edits into another directory, use `--add-dir` or
`writable_roots`.

### With the Claude tool set off

Only the `Bash` rules of your own `~/.claude/settings.json` that name a command prefix are used.
Each becomes a [command rule](./execpolicy.md): `allow` runs without asking, `ask` asks, `deny`
forbids.

As in the case above, such an `allow` rule settles the question only: the command runs in the
sandbox, and leaves it only when the call itself asks to, which the rule then allows without a
question. This is unlike an `allow` rule of your own `.rules` files, which lifts the sandbox by
itself.

### A `PreToolUse` hook's decision

A `PreToolUse` hook can return `permissionDecision`. jjcn treats it like a rule, for any tool and
with the Claude tool set on or off:

- `allow`: like an `allow` rule of a project's files. The call runs without asking, in the
  sandbox; a request to leave the sandbox is still asked about.
- `ask`: like an `ask` rule. jjcn shows its approval prompt.
- `deny`: the call does not run.

A hook cannot overrule the rules: a `deny` rule still denies a call that a hook allows, and an
`ask` rule still asks about it.

The full tables, with every case where a rule decides differently than in Claude Code, are in
[claude-compat.md](./claude-compat.md): "Permission rules" under "Differences from Claude Code",
and the chapter "Incompatible".
