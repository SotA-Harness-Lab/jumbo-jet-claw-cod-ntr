# The sandbox and approvals

Two settings decide what the model may do on your machine:

- The **sandbox** is a limit the operating system enforces on every command the model runs: which
  files the command may write, and whether it may use the network.
- The **approval policy** decides when jjcn stops and asks before an action the sandbox does not
  cover, such as a command that wants to run without the sandbox.

[Permission modes](./permissions.md) shows the usual pairs of the two, what happens to each kind
of call, and who answers: you, or a reviewer model.

## What you start with

The first time you start `jjcn` in a folder, it asks whether you trust the folder ("Trust and
continue", or "Quit"). Where neither `config.toml` nor the command line sets them, the two
settings follow the [trust saved for the folder](#project-trust):

| The folder is | Sandbox | Approval policy |
| --- | --- | --- |
| trusted | `workspace-write` | `on-request` |
| marked untrusted | `workspace-write` | asks about every file edit, and about every command no [command rule](./execpolicy.md) allows |
| neither | `read-only` | `on-request` |

In a trusted folder the model reads any file, edits files in the folder and runs commands inside
the sandbox without asking. It asks before it edits a file elsewhere or runs a command without
the sandbox.

`jjcn exec` cannot ask: it refuses every approval request (see [exec.md](./exec.md)).

## The sandbox modes

| `sandbox_mode` | Commands may read | Commands may write | Network |
| --- | --- | --- | --- |
| `read-only` | every file | nothing | off |
| `workspace-write` | every file | the working directory, the directories added with `--add-dir` or `writable_roots`, `/tmp`, and the directory `$TMPDIR` names | off, unless `network_access = true` |
| `danger-full-access` (no sandbox) | every file | every file | on |

With the network off, `git fetch`, package installs and `curl` fail.

### Paths that stay read-only inside a writable directory

In `workspace-write`, `.git`, `.agents`, `.codex` and `.aws` at the top of every writable directory
stay read-only with everything below them, and a command cannot create them where they do not
exist. The directory a `.git` file points to (`gitdir: ...`, as in a worktree or a submodule) is
read-only too.

So a sandboxed command can change your files but cannot commit, change Git hooks, or change the
project's jjcn configuration: `git commit` and `git init` have to ask to run without the sandbox.

`.claude` is not on this list: a sandboxed command may write to a project's `.claude` directory.

### Settings for `workspace-write`

In `~/.codex/config.toml`, with the defaults shown:

```toml
sandbox_mode = "workspace-write"

[sandbox_workspace_write]
writable_roots = []             # more directories that commands may write to, as absolute paths
network_access = false          # true lets sandboxed commands use the network
exclude_tmpdir_env_var = false  # true makes the directory $TMPDIR names read-only
exclude_slash_tmp = false       # true makes /tmp read-only
```

Claude Code's `sandbox.*` settings, `defaultMode` and `additionalDirectories` are not applied.

A sandboxed command without network access gets `CODEX_SANDBOX_NETWORK_DISABLED=1` in its
environment, and on macOS every sandboxed command gets `CODEX_SANDBOX=seatbelt`, so that a script
or a test can skip what cannot work there.

### Permission profiles

A permission profile describes the same limits with finer control. The three built-in profiles
match the three modes: `:read-only`, `:workspace` and `:danger-full-access`. Define your own under
`[permissions.<NAME>]` and select one with `default_permissions`:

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
| `on-request` (the default) | Commands run in the sandbox without asking. jjcn asks when the model requests a run without the sandbox, when a file edit goes outside the writable directories, when a [command rule](./execpolicy.md) says to ask, and for a forced `rm` (`rm -rf`). |
| `never` | jjcn never asks on its own account. With a sandbox, whatever would need a question is refused, and the model is told so. Without one it is [Full Access](./permissions.md#full-access). |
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

`approval_policy = "untrusted"` cannot be set: jjcn stops at startup with
`approval_policy = "untrusted" is no longer supported; remove this setting`. To be asked about
every command in one folder, [mark that folder untrusted](#project-trust). `on-failure` is read
as `on-request`.

## Choosing at start

| Option | Effect |
| --- | --- |
| `--sandbox <MODE>`, `-s <MODE>` | The sandbox mode: `read-only`, `workspace-write` or `danger-full-access`. |
| `--ask-for-approval <POLICY>`, `-a <POLICY>` | The approval policy: `on-request` or `never`. Not for `jjcn exec`. |
| `--approve-for-me` | [Approve for me](./permissions.md#approve-for-me). Cannot be combined with `--sandbox`, `--ask-for-approval` or the next option. |
| `--dangerously-bypass-approvals-and-sandbox` (alias `--yolo`) | [Full Access](./permissions.md#full-access). Only for a machine that is itself isolated, such as a container made for the task. Cannot be combined with `--ask-for-approval`. |
| `--add-dir <DIR>` | One more directory that commands may write to. May be given several times. Ignored, with a warning, when the sandbox is `read-only`. |
| `-c <KEY>=<VALUE>` | Any configuration key for this run, for example `-c sandbox_workspace_write.network_access=true`. |
| `--profile <NAME>`, `-p <NAME>` | Loads `~/.codex/<NAME>.config.toml` on top of `config.toml`. |

In `config.toml` (see [config.md](./config.md) for where it is read from):

```toml
approval_policy = "on-request"
sandbox_mode = "workspace-write"
```

## When the sandbox stops a command

A command that tries something the sandbox forbids fails, usually with "permission denied" or a
network error. What happens next depends on the approval policy:

| Approval policy | After the failure |
| --- | --- |
| `on-request`, you answer | The model gets the failure. It can run the command again and request a run without the sandbox, with a short reason: that request is the approval prompt you see. |
| `on-request`, [Approve for me](./permissions.md#approve-for-me) | jjcn puts a retry without the sandbox to the reviewer at once. |
| `never` | The model gets the failure and cannot request anything more. |
| an untrusted folder, or `granular` with `sandbox_approval = true` | jjcn itself asks whether to run the command again without the sandbox. |

The model requests a run without the sandbox, also from the start (`git commit`,
`npm install`), by calling `Bash` with `dangerouslyDisableSandbox: true`. Where
`features.exec_permission_approvals` is on, `Bash` also takes `additional_permissions`: the
command stays in the sandbox and asks only for the file or network access it names.

A call that runs a command that cannot work in the sandbox at all requests a run without it from
the start:

```toml
# ~/.codex/ccn-config.toml
[harness]
unsandboxed_commands = ["sudo", "su", "doas"]   # the default; [] turns it off
```

A command is found by its name at the start of a plain command (`cd /tmp && sudo make install`).
A script too involved to split into plain commands is left as it is, and so is a session that
cannot ask.

A command that an `allow` [command rule](./execpolicy.md) covers runs without asking and without
the sandbox, unless a permission profile has `deny` entries: then nothing leaves the sandbox.

## The approval prompt

A prompt shows the command or the edit, the reason the model gave, and these choices.

For a command:

- **Yes, proceed**: run it this once.
- **Yes, and don't ask again for this command in this session**
- **Yes, and don't ask again for commands that start with `<PREFIX>`**: jjcn writes an `allow`
  rule for that prefix to `~/.codex/rules/default.rules`. It holds in later sessions too, and
  commands it covers run without the sandbox (see [execpolicy.md](./execpolicy.md)).
- **No, continue without running it**: the model is told the command was declined and goes on.
- **No, and tell Codex what to do differently**: stops, so that you can type what to do instead.

For a file edit: **Yes, proceed**; **Yes, and don't ask again for these files**; **No, and tell
Codex what to do differently**.

For network access to a host (only with the managed network proxy): **Yes, just this once**;
**Yes, and allow this host for this conversation**; **Yes, and allow this host in the future**;
**No, and block this host in the future**.

## How the sandbox is enforced

Try one command under the sandbox of your platform:

```shell
jjcn sandbox -- <COMMAND>
jjcn sandbox --permission-profile <NAME> -- <COMMAND>
```

On macOS, `--log-denials` prints what the sandbox denied after the command ends.

The sandbox is for the commands the model runs. MCP servers, and the language servers that
Claude Code plugins declare (the `LSP` tool), are started by jjcn itself and are not sandboxed.

### macOS

jjcn runs each command under Seatbelt (`/usr/bin/sandbox-exec`). Nothing has to be installed.

### Linux

jjcn uses bubblewrap (`bwrap`) and a seccomp filter. It needs:

- `bwrap` on your `PATH`: install the package `bubblewrap`. Without it jjcn uses the copy
  in its [package](./install.md#make-a-package-for-the-background-server), and says so at startup.
- Permission to create user namespaces without root, which some systems restrict, for example
  through AppArmor. Otherwise jjcn warns at startup:
  `Codex's Linux sandbox uses bubblewrap and needs access to create user namespaces.`

Inside the sandbox:

- Programs that need `io_uring` do not work. While the network is off, neither do debuggers and
  tracers that need `ptrace` (`gdb`, `strace`), nor programs that connect to a Unix socket, such
  as `docker`.
- `/dev` holds only the standard devices and the host's GPU devices (`/dev/nvidia*`, `/dev/dri`,
  `/dev/kfd`), so that CUDA runs in the sandbox. `CCN_SANDBOX_GPU=0` in the environment leaves
  the GPU out.
- `features.use_legacy_landlock` is refused for a sandbox that restricts the filesystem.

### WSL

WSL2 works as Linux does. WSL1 cannot create user namespaces, so jjcn refuses to run sandboxed
commands there.

### Containers

Inside a container the Linux sandbox may fail, because the container does not allow new
namespaces. Give the container what bubblewrap needs, or, when the container itself is the
boundary you rely on, run jjcn in it with `--sandbox danger-full-access`: everything in the
container is then within the model's reach, your jjcn login included.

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
Claude Code's files (a project's `allow` rules, its hooks, its `env`) is under "Changes to
Codex's core" in [claude-compat.md](./claude-compat.md#changes-to-codexs-core).
