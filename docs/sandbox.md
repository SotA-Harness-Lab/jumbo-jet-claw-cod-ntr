# The sandbox and approvals

Two settings decide what the model may do on your machine:

- The **sandbox** is a limit the operating system enforces on every command the model runs: which
  files the command may write, and whether it may use the network.
- The **approval policy** decides when ccn stops and asks before an action the sandbox does not
  cover, such as a command that wants to run without the sandbox.

## What you start with

Where neither `config.toml` nor the command line sets them, the two settings follow the
[trust saved for the folder](#project-trust), which ccn asks about when you first start it there:

| The folder is | Sandbox | Approval policy |
| --- | --- | --- |
| trusted | `workspace-write` | `on-request` |
| marked untrusted | `workspace-write` | asks about every file edit, and about every command no [command rule](./execpolicy.md) allows |
| neither | `read-only` | `on-request` |

In a trusted folder the model reads any file, edits files in the folder and runs commands inside
the sandbox without asking. It asks before it edits a file elsewhere or runs a command without
the sandbox.

`ccn exec` cannot ask: what would need an answer from you is refused (see [exec.md](./exec.md)).

## Changing it

In a session, `/permissions` changes both settings at once:

| Entry | Sandbox | Approval policy | Who answers |
| --- | --- | --- | --- |
| Ask for approval | `workspace-write` | `on-request` | you |
| Approve for me | `workspace-write` | `on-request` | [a reviewer model](#automatic-review) |
| Full Access | `danger-full-access` | `never` | nobody |
| Read Only | `read-only` | `on-request` | you |

Your own [permission profiles](#permission-profiles) are listed below these.

For one run, on the command line:

| Option | Effect |
| --- | --- |
| `--sandbox <MODE>`, `-s <MODE>` | The sandbox mode: `read-only`, `workspace-write` or `danger-full-access`. |
| `--ask-for-approval <POLICY>`, `-a <POLICY>` | The approval policy: `on-request` or `never`. Not for `ccn exec`. |
| `--approve-for-me` | The entry "Approve for me". Cannot be combined with `--sandbox`, `--ask-for-approval` or the next option. |
| `--dangerously-bypass-approvals-and-sandbox` (alias `--yolo`) | No sandbox and no questions. Only for a machine that is itself isolated, such as a container made for the task. Cannot be combined with `--ask-for-approval`. |
| `--add-dir <DIR>` | One more directory that commands may write to. May be given several times. Ignored, with a warning, when the sandbox is `read-only`. |
| `-c <KEY>=<VALUE>` | Any configuration key, for example `-c sandbox_workspace_write.network_access=true`. |
| `--profile <NAME>`, `-p <NAME>` | Loads `~/.codex/<NAME>.config.toml` on top of `config.toml`. |

For every run, in `~/.codex/config.toml` (or another [configuration file](./config.md)):

```toml
approval_policy = "on-request"
sandbox_mode = "workspace-write"
```

## The sandbox modes

| `sandbox_mode` | Commands may read | Commands may write | Network |
| --- | --- | --- | --- |
| `read-only` | every file | nothing | off |
| `workspace-write` | every file | the working directory, the directories added with `--add-dir` or `writable_roots`, `/tmp`, and the directory `$TMPDIR` names | off, unless `network_access = true` |
| `danger-full-access` (no sandbox) | every file | every file | on |

With the network off, `git fetch`, package installs and `curl` fail.

### Paths that stay read-only inside a writable directory

In `workspace-write`, `.git`, `.agents`, `.codex` and `.aws` at the top of every writable directory
are read-only with everything below them, and cannot be created where they do not exist. The
directory a `.git` file points to, as in a worktree or a submodule, is read-only too.

So `git commit` and `git init` have to ask to run without the sandbox, and a command cannot change
Git hooks or the project's ccn configuration. `.claude` is not protected.

### Settings for `workspace-write`

With the defaults shown:

```toml
[sandbox_workspace_write]
writable_roots = []             # more directories that commands may write to, as absolute paths
network_access = false          # true lets sandboxed commands use the network
exclude_tmpdir_env_var = false  # true makes the directory $TMPDIR names read-only
exclude_slash_tmp = false       # true makes /tmp read-only
```

A script can tell that it runs in the sandbox: without network access its environment has
`CODEX_SANDBOX_NETWORK_DISABLED=1`, and on macOS always `CODEX_SANDBOX=seatbelt`.

### Permission profiles

A permission profile describes the same limits with finer control. The built-in `:read-only`,
`:workspace` and `:danger-full-access` match the three modes. Define your own under
`[permissions.<NAME>]` and select it with `default_permissions`:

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
- On Linux a `deny` pattern is expanded when a command starts: a file created later that matches
  it is not hidden from that command.
- `[permissions.<NAME>.workspace_roots]` maps a directory to `true` to make it a workspace
  directory of that profile.

Use either `sandbox_mode` with `[sandbox_workspace_write]`, or `default_permissions`. Where
configuration files set both, the file with the higher precedence decides, and `--sandbox` always
selects by mode. A profile selected by name ignores `[sandbox_workspace_write]`.

## The approval policies

| `approval_policy` | What it does |
| --- | --- |
| `on-request` (the default) | Commands run in the sandbox without asking. ccn asks when the model requests a run without the sandbox, when a file edit goes outside the writable directories, when a [command rule](./execpolicy.md) says to ask, and for a forced `rm` (`rm -rf`). |
| `never` | ccn never asks. Whatever would need a question is refused, a forced `rm` included, and the model is told so. |
| `{ granular = { ... } }` | Like `on-request`, but you choose which kinds of question may reach you. The other kinds are refused without asking. |

The granular form names each kind of question:

```toml
approval_policy = { granular = { sandbox_approval = true, rules = true, mcp_elicitations = true, request_permissions = false, skill_approval = false } }
```

| Key | The questions it lets through | When left out |
| --- | --- | --- |
| `sandbox_approval` | running a command without the sandbox, or editing outside the writable directories | an error |
| `rules` | a command rule with the decision `prompt` | an error |
| `mcp_elicitations` | questions an MCP server asks you | an error |
| `request_permissions` | the model's requests for more permissions | `false` |
| `skill_approval` | approval to run a skill's script | `false` |

`approval_policy = "untrusted"` cannot be set: ccn stops at startup with
`approval_policy = "untrusted" is no longer supported; remove this setting`. To be asked about
every command in one folder, [mark that folder untrusted](#project-trust). `on-failure` is read
as `on-request`.

## When the sandbox stops a command

A command that tries something the sandbox forbids fails, usually with "permission denied" or a
network error. What happens next depends on the approval policy:

| Approval policy | After the failure |
| --- | --- |
| `on-request` | The model gets the failure. It can run the command again and request a run without the sandbox, with a short reason: that request is the approval prompt you see. |
| `never` | The model gets the failure and cannot request anything more. |
| an untrusted folder, or `granular` with `sandbox_approval = true` | ccn itself asks whether to run the command again without the sandbox. |

The model can also request a run without the sandbox from the start (`git commit`, `npm install`).
With Claude Code's tool set on, that is `Bash` with `dangerouslyDisableSandbox: true`.

The answer "Yes, and don't ask again for commands that start with `<PREFIX>`" holds in later
sessions too: it [writes a command rule](./execpolicy.md#rules-that-ccn-writes-itself), and the
commands it covers run without the sandbox.

Where a permission profile has `deny` entries, the denied paths stay unreadable also for a command
that a rule or your answer lets out of the sandbox.

## Automatic review

With "Approve for me", a second model, the reviewer, answers the approval questions in your place.
The sandbox stays the same. To have it in every session, in `config.toml`:

```toml
approval_policy = "on-request"
approvals_reviewer = "auto_review"    # the default is "user"
```

The reviewer sees the conversation and the action that waits, and takes only your messages,
developer messages and `AGENTS.md` files as proof of what you authorized. It can be wrong in both
directions, and it costs extra model requests.

- After a denial the model gets the reviewer's reason and has to go another way or stop. A review
  that does not finish in time counts as not approved.
- ccn interrupts the turn after 3 denials in a row, or 10 among the turn's last 50 reviews. For a
  model marked as a cybersecurity model, the first denial interrupts it.
- `/approve` lists up to 10 recent denials. Choosing one approves one retry of that action, which
  the reviewer still checks.

Keys of `[auto_review]`:

| Key | Meaning | Default |
| --- | --- | --- |
| `timeout_ms` | Time allowed for one review, in milliseconds. `0` means no limit. | `90000` |
| `policy` | Replaces the reviewer's built-in security policy. Write the whole policy: rules you leave out are gone. | the built-in policy |
| `circuit_break_action` | `default` or `strict`. `strict` adds structured error details when a turn is interrupted after denials. | `default` |
| `conversation_history_max_output_tokens` | Limit, in estimated tokens, of one answer when the reviewer looks up the conversation. | `4000` |

## How the sandbox is enforced

Try one command under the sandbox of your platform:

```shell
ccn sandbox -- <COMMAND>
ccn sandbox --permission-profile <NAME> -- <COMMAND>
```

On macOS, `--log-denials` prints what the sandbox denied after the command ends.

The sandbox is for the commands the model runs. MCP servers, and the language servers that
Claude Code plugins declare (the `LSP` tool), are started by ccn itself and are not sandboxed.

### macOS

ccn runs each command under Seatbelt (`/usr/bin/sandbox-exec`). Nothing has to be installed.

### Linux

ccn uses bubblewrap (`bwrap`) and a seccomp filter. It needs:

- `bwrap` on your `PATH`: install the package `bubblewrap`. Without it ccn uses the one in its
  [package](./install.md), and says so at startup.
- Permission to create user namespaces without root, which some systems restrict, for example
  through AppArmor. Otherwise ccn warns at startup:
  `Codex's Linux sandbox uses bubblewrap and needs access to create user namespaces.`

Inside the sandbox, programs that need `io_uring` do not work. While the network is off, neither do
debuggers and tracers that need `ptrace` (`gdb`, `strace`), nor programs that connect to a Unix
socket, such as `docker`.

`features.use_legacy_landlock` is refused for a sandbox that restricts the filesystem.

### WSL

WSL2 works as Linux does. WSL1 cannot create user namespaces, so ccn refuses to run sandboxed
commands there.

### Containers

Inside a container the Linux sandbox may fail, because the container does not allow new
namespaces. Give the container what bubblewrap needs, or run ccn in it with
`--sandbox danger-full-access` when the container itself is the boundary you rely on. Everything in
the container is then within the model's reach, your ccn login included.

## Project trust

Trust is saved per folder in `~/.codex/config.toml`:

```toml
[projects."<DIR>"]
trust_level = "trusted"    # or "untrusted"
```

`<DIR>` is the folder or the root of its Git repository; an entry for the folder itself comes
first. "Trust and continue" at startup writes `trusted` for you. `untrusted` is something you
write yourself.

Besides the [settings you start with](#what-you-start-with), trust decides whether the folder's
own configuration, hooks and command rules are used: only in a trusted folder. What it means for
Claude Code's files (a project's `allow` rules, its hooks, its `env`) is in the "Incompatible"
chapter of [claude-compat.md](./claude-compat.md#incompatible).

## Claude Code permission rules and hooks

ccn also reads `permissions.allow`, `permissions.ask` and `permissions.deny` of Claude Code's
settings files. No rule changes the sandbox. Claude Code's `sandbox.*` settings, `defaultMode` and
`additionalDirectories` are not applied: use `--add-dir` or `writable_roots` to open a directory.

With [Claude Code's tool set](./claude-compat.md#claude-tool-set) on, every call of a Claude tool
is checked against the rules of `~/.claude/settings.json`, `.claude/settings.json` and
`.claude/settings.local.json`:

| A rule says | What ccn does |
| --- | --- |
| `deny` | The tool does not run, and the model is told. |
| `allow` | A `Bash`, `Write` or `Edit` call that ccn would ask about runs without asking, in the sandbox. An MCP tool call skips its approval. |
| `ask` | ccn asks, also where it would not ask otherwise. The answer is not remembered for later calls. |
| nothing | ccn decides as for Codex's own tools. |

Unlike in Claude Code:

- An `allow` rule does not take a command out of the sandbox: `dangerouslyDisableSandbox` still
  asks, and a command that a command rule forbids stays forbidden.
- Under `approval_policy = "never"`, or `granular` with `rules = false`, an `ask` rule denies.
- In a project that is not trusted, the project's `allow` rules are left out. Its `deny` and `ask`
  rules apply.

With the tool set off, only `Bash` rules of your own `~/.claude/settings.json` are used, as
[command rules](./execpolicy.md#claude-codes-bash-rules-ccn-only).

A `PreToolUse` hook's `permissionDecision` works like a rule, for any tool and with the tool set on
or off. It cannot overrule the rules: a `deny` rule still denies a call that a hook allows, and an
`ask` rule still asks about it.
