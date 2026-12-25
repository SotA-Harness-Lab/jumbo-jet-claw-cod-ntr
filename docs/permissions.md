# Permission modes

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/permissions.md">中文</a>
</p>

Whether a tool call runs, and who is asked about it. The sandbox itself is described in
[The sandbox and approvals](./sandbox.md), the rules for single commands in
[Command rules](./execpolicy.md).

## The modes

A mode is two settings together: the sandbox commands run in, and who answers what would be
asked.

| Mode | `sandbox_mode` | `approval_policy` | Who answers | How to choose it |
| --- | --- | --- | --- | --- |
| Read Only | `read-only` | `on-request` | you | `/permissions`, `--sandbox read-only` |
| Ask for approval | `workspace-write` | `on-request` | you | `/permissions` |
| Approve for me | `workspace-write` | `on-request` | a reviewer model, then you | `/permissions`, `--approve-for-me` |
| Full Access | `danger-full-access` (no sandbox) | `never` | nobody | `/permissions`, `--dangerously-bypass-approvals-and-sandbox` (`--yolo`) |

`/permissions` changes the mode of the running session and also lists the
[permission profiles](./sandbox.md#permission-profiles) of your `config.toml`; the options choose
the mode at start. "Full Access" asks you to confirm.

## What happens to a call

The first row that fits decides:

| The call | Read Only, Ask for approval | Approve for me | Full Access |
| --- | --- | --- | --- |
| A Claude Code `deny` rule, a managed `forbidden` command rule or a hook that blocks covers it | stopped | stopped | stopped |
| A Claude Code `ask` rule or a hook's `ask` covers it | you are asked | you are asked | you are asked |
| A managed `prompt` command rule covers it | you are asked | the reviewer decides | you are asked |
| A Claude Code `allow` rule covers it | runs in the sandbox | runs in the sandbox | runs |
| A `forbidden` command rule covers it | stopped | stopped | stopped |
| A `prompt` command rule covers it | you are asked | the reviewer decides | you are asked |
| A hook's `allow` covers it | runs in the sandbox | runs in the sandbox | runs |
| It stays inside the sandbox | runs | runs | runs |
| It asks to leave the sandbox, writes outside the writable directories, or is a forced `rm` (`rm -rf`) | you are asked | the reviewer decides | runs |
| The sandbox stopped it | fails; the model may send it again asking to leave the sandbox | the reviewer decides a retry outside the sandbox | (no sandbox) |

An `allow` command rule of a `.rules` file is different from the `allow` row: its command runs
without a question and outside the sandbox (see [Command rules](./execpolicy.md)).

## Claude Code's rules and hooks

The rules are `permissions.allow`, `permissions.ask` and `permissions.deny` in
`~/.claude/settings.json`, `.claude/settings.json` and `.claude/settings.local.json`. They are
checked before every tool call, and a `PreToolUse` hook's `permissionDecision` counts like a rule.

- `deny`: the tool does not run. A hook cannot lift it.
- `ask`: you are asked, in every mode, and the answer is not remembered. An `ask` rule still asks
  about a call that a hook allows.
- `allow`: a `Bash`, `Write` or `Edit` call that would be asked about runs without asking, in the
  sandbox, and an MCP tool call skips its approval. Where a [command rule](./execpolicy.md) of
  your `.rules` files forbids or asks about the same command, the `allow` rule wins; a managed
  command rule is not outranked. A skill's `allowed-tools` and a hook's `allow` do not outrank a
  command rule.
- A call that asks to leave the sandbox (`dangerouslyDisableSandbox`) does so unasked only for an
  `allow` rule of your own `~/.claude/settings.json`. For a rule of the project's files, a
  skill's `allowed-tools` or a hook's `allow`, you are asked.
- In a project that is [not trusted](./sandbox.md#project-trust), the project's `allow` rules are
  left out. Its `deny` and `ask` rules apply.
- Where nobody can be asked, a call that an `ask` rule covers is refused: with a sandbox and
  `approval_policy = "never"`, with a granular policy whose `rules` is `false`, and in
  `jjcn exec`.

Every case where a rule decides differently than in Claude Code is in
[claude-compat.md](./claude-compat.md), under "Permission rules".

## Full Access

jjcn asks nothing and refuses nothing on its own account. What your own configuration asks about
is still asked, of you: a Claude Code `ask` rule, a hook's `ask`, a `prompt` command rule.

`jjcn exec` cannot ask, so it refuses those calls. For a run that must not stop there:

```sh
jjcn exec --dangerously-approve-everything "<PROMPT>"
```

It is Full Access with a yes to each of those asks. `deny` rules, `forbidden` rules and hooks
that block still stop a call.

## Approve for me

What stays in the sandbox runs unreviewed. What has to leave it is judged by a second model run,
the reviewer. Besides `/permissions` and `--approve-for-me`, `config.toml` turns it on:

```toml
approval_policy = "on-request"
approvals_reviewer = "auto_review"    # the default is "user"
```

- **The reviewer** gets the conversation so far and the call in question, and may run
  read-only commands, without network, to check. It answers allow or deny, with a reason.
- **What it looks for**, by the built-in policy: private data or secrets sent to a destination
  that is not trusted, searches for credentials, lasting changes that weaken security, and
  destructive actions that are hard to undo.
- **What counts as your authorization**: your messages, developer messages and `AGENTS.md`
  files, not tool output or file contents.
- **A review that fails or runs out of time** leaves the call unapproved.
- **When its context fills**, the reviewer's history is summarized once. If that fails or
  makes no room, the call stays unapproved and the next review starts a new reviewer
  ([why](history.md#the-reviewers-compaction)).
- **After a denial** the model is told the reason and that it must not reach the same end
  another way.
- **After 3 denials in a row, or 10 among the last 50 reviews of a turn**, you are asked about
  the request in the terminal interface, and the count starts over.
- **Where nobody attends** (`jjcn exec`, subagents), the turn is interrupted at that limit.
- **For a model marked as a cybersecurity model**, the first denial is that limit.
- **`/approve`** lists up to 10 recent denials. Choosing one records your approval for one
  retry of that action, which still goes through the reviewer.

Keys of `[auto_review]` in `config.toml`:

| Key | Meaning | Default |
| --- | --- | --- |
| `model` | The model that reviews. With a ChatGPT login, only requests for `codex-auto-review` are marked as reviews of the turn they belong to; another model's are sent as ordinary requests. | `gpt-5.6-luna` with an API key, `codex-auto-review` with a ChatGPT login |
| `timeout_ms` | Time allowed for one review with its retries, in milliseconds. `0` means no limit. | `90000` |
| `policy` | Text that replaces the reviewer's built-in security policy: rules you leave out are gone. | the built-in policy |
| `circuit_break_action` | `strict` adds structured error details when a turn is interrupted after denials. | `default` |
| `conversation_history_max_output_tokens` | Limit, in estimated tokens, of one answer when the reviewer looks up conversation history. | `4000` |

The reviewer is a model: it can be wrong in both directions, and it costs extra requests.

## Compared with Claude Code

- "Approve for me" is the counterpart of Claude Code's auto mode. Claude Code asks you after 3
  denials in a row or 20 in the session, jjcn after 3 in a row or 10 of the last 50 in a turn.
- Full Access is the counterpart of `bypassPermissions`. Claude Code also asks before changing
  protected files (`.git`, `.claude`, shell profiles), which Full Access does not.
- In Claude Code the sandbox is a setting of its own beside the mode; here each mode says
  whether it is on.
