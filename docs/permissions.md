# Permission modes

How jjcn decides whether a tool call runs, who is asked about it, and what the sandbox has to
do with it. This is the current behaviour as a whole; what Codex does on its own account is
described in [its documentation](https://developers.openai.com/codex/security), and how
Claude Code's rules and hooks are read in [Claude Code compatibility](./claude-compat.md).

## The modes

A mode is two settings together: whether commands run in the sandbox, and who decides what
would otherwise be asked.

| Mode | Sandbox | Who decides | How to choose it |
| --- | --- | --- | --- |
| Read Only | on, nothing may be written | the user | `/permissions`, `--sandbox read-only` |
| Ask for approval | on, the working directory may be written | the user | `/permissions` |
| Approve for me | on, the working directory may be written | a reviewer model, then the user | `/permissions`, `--approve-for-me` |
| Full Access | off | nobody: the call runs | `/permissions`, `--dangerously-bypass-approvals-and-sandbox` (`--yolo`) |

`/permissions` changes the mode during a session; the options choose it at start. In
`config.toml` the same settings are `sandbox_mode`, `approval_policy` and
`approvals_reviewer`.

## What happens to a call

In the order in which it is decided:

| The call | Read Only, Ask for approval | Approve for me | Full Access |
| --- | --- | --- | --- |
| A deny rule, a `forbidden` rule or a hook that blocks covers it | stopped | stopped | stopped |
| A Claude Code `ask` rule or a hook's `ask` covers it | the user is asked | the user is asked | the user is asked |
| A Codex `prompt` rule covers it | the user is asked | the reviewer decides | the user is asked |
| An allow rule or a hook's `allow` covers it | runs in the sandbox; outside it, if it asks to leave it, only for a rule of your own `~/.claude/settings.json` | the same | runs |
| It stays inside the sandbox | runs | runs | runs |
| It asks to leave the sandbox, writes outside the writable directories, or Codex calls it dangerous (`rm -rf`) | the user is asked | the reviewer decides | runs |
| The sandbox denied it | fails; the model may send it again asking to leave the sandbox | the reviewer decides a retry outside the sandbox | (no sandbox) |

What the user's own configuration says is kept in every mode: Full Access drops Codex's
caution, not the user's rules. A Claude Code `ask` rule and a hook's `ask` are always answered
by a person, never by the reviewer. A Codex `prompt` rule asks whoever reviews approvals,
which under "Approve for me" is the reviewer model.

## Full Access

Nothing is asked on Codex's account and nothing is refused for want of asking. The user's
`ask` rules, hooks that ask and `prompt` rules are still asked, of the user.

A run nobody attends, `jjcn exec`, cannot be asked, so it refuses the calls those rules and
hooks ask about. For a run that must not stop there:

```sh
jjcn exec --dangerously-approve-everything "<PROMPT>"
```

It is Full Access with a yes to each of those asks. Deny rules, `forbidden` rules and hooks
that block still stop a call.

## Approve for me

The mode for working without being interrupted while keeping the sandbox: what stays in the
sandbox runs unreviewed, since it cannot reach beyond it, and only what has to leave it is
judged.

- **The reviewer** is a model that gets the conversation so far and the call in question,
  and may run read-only commands, without network, to check. It answers allow or deny, with
  a reason. A review that fails or takes longer than its time limit (90 seconds, 3 attempts)
  counts as a denial.
- **Its model** is the provider's own review model: `gpt-5.6-luna` with an API key,
  `codex-auto-review` with a ChatGPT login. To name another:

  ```toml
  # ~/.codex/config.toml
  [auto_review]
  model = "gpt-5.6-luna"
  ```

  With a ChatGPT login, only requests for `codex-auto-review` are marked as reviews of the
  turn they belong to; another model's are sent as ordinary requests.
- **After a denial** the model is told the reason and that it must not reach the same end
  another way.
- **After too many denials** in one turn (3 in a row, or 10 of the last 50 reviews), the
  user is asked about the request in the terminal interface, and the count starts over.
  Where nobody attends (`jjcn exec`, subagents), the turn is interrupted, and `jjcn exec`
  ends with a failure.

## The sandbox

The sandbox limits what a command can write and reach: Seatbelt on macOS, bubblewrap with
seccomp on Linux. Two things it stood in the way of:

- **Commands that gain privileges.** `sudo` cannot work in the sandbox, which is made of
  exactly what stops it (a user namespace, no capabilities, no new privileges). A call that
  runs one of the listed commands asks to leave the sandbox from the start, in place of
  failing inside it first; who approves that is in the table above.

  ```toml
  # ~/.codex/ccn-config.toml
  [harness]
  unsandboxed_commands = ["sudo", "su", "doas"]   # the default; [] turns it off
  ```

  A command is found by its name at the start of a plain command
  (`cd /tmp && sudo make install`). A script too involved to split into plain commands is
  left as it is, and so is a session that cannot ask.
- **The GPU, on Linux.** The sandbox's `/dev` held only the standard nodes, so CUDA and any
  other use of the GPU failed in it. The host's GPU devices (`/dev/nvidia*`, `/dev/dri`,
  `/dev/kfd`) are bound in when the machine has them; they give no access to files or to the
  network. `CCN_SANDBOX_GPU=0` in the environment leaves them out.

## Compared with Claude Code

- "Approve for me" is the counterpart of Claude Code's auto mode: a model judges what would
  be asked, and the user is asked after repeated denials. The limits differ: Claude Code
  counts 3 denials in a row or 20 in the session, jjcn 3 in a row or 10 of the last 50 in a
  turn.
- Full Access is the counterpart of `bypassPermissions`. Both keep deny rules and still ask
  for `ask` rules; Claude Code also asks before changing protected files (`.git`, `.claude`,
  shell profiles), which Full Access does not.
- In Claude Code the sandbox is a setting of its own beside the mode; here each mode says
  whether it is on.
