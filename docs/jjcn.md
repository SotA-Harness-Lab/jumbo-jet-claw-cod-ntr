# jjcn refinements

What this project changes in the harness itself, on top of ClawCod NTR. Everything in
[Claude Code compatibility](./claude-compat.md) holds here too. That document is written for the
program this one is built on; the rows of its "Not yet implemented" chapter that are done
here say so in their Status column, with the commit that did it.

## Waking for finished background work

A session that has nothing to do goes on by itself when work it left in the background ends:
the model is told, and a new turn starts without the user typing anything. Before, the model
only learned of it at the user's next message, or by polling.

- **Background commands.** When a command started with `exec_command` (the `Bash` tool with
  `run_in_background` in the Claude tool set) ends after the call that started it has returned,
  the model receives a `<background_command_notification>` with the command, its
  `session_id` and its exit code. Output it has not read yet is still returned by
  `write_stdin` with that id. No notice is sent when a tool call already reported the exit: the
  starting call while it still waited, or a `write_stdin` that found the command gone.
- **Background agents.** The notice Codex already writes when a spawned agent finishes now
  starts a turn in the idle parent as well.
- If a turn is running, the notice goes into that turn and nothing new starts.

A session is only woken where upstream's own rules for it allow: it is the root session (a
subagent is not woken; it reads the notice in its next turn), it is not in Plan mode, and the
user has not just interrupted it. In those cases the notice is recorded and the model reads it
at the next turn.

This is upstream's feature `wake_on_agent_messages`, which upstream keeps off and marks as under
development, turned on and extended to commands. To turn it off:

```toml
# ~/.codex/config.toml
[features]
wake_on_agent_messages = false
```

or set `CCN_BACKGROUND_WAKE=0` in the environment. With it off, sessions behave as upstream's:
no notice for commands, and an agent's notice waits for the next turn.

## Continuing a response cut off at the output limit

When a response ends because it reached the output token limit, the turn used to fail with
`Incomplete response returned, reason: max_output_tokens`, although part of the work was done.
Now the model is asked to go on:

- What the response had finished stays: complete tool calls have run and their results are in
  the history, and complete messages are kept.
- Text the model had begun is kept as written, cut off where the limit fell. A tool call or a
  reasoning item that was cut off cannot be replayed and is dropped.
- A short developer message tells the model what happened and asks it to continue with a
  shorter response, without repeating what is already there. A warning tells the user.

This happens up to 3 times in a row; a response that completes resets the count. One more
cut-off response is the error it always was. To change the number, or turn it off with `0`:

```toml
# ~/.codex/ccn-config.toml
[harness]
output_limit_continuations = 3
```

Not covered: with `responses.process_mode = "after_complete_response"`, Codex holds a
response's items until it completes, so a cut-off response leaves nothing to continue from and
the model starts that step over.

## Finishing the work before the turn ends

A turn ends as soon as a model request brings no tool call. Codex's models often end one that
way in the middle of a job: a message saying what they will do next, with nothing after it, or
a progress report while their own plan still has steps open. The user then finds half the
work done and a promise of the rest. Now the harness looks for that before the turn ends and,
when it finds it, sends the model back to work:

- **Commentary with nothing after it.** The model labels the text it writes before tool
  calls as commentary, and its answers as final. A request whose last message is commentary,
  with no tool call after it, did not do what it announced.
- **A plan with steps left.** The plan kept with `update_plan` (`TodoWrite` in the Claude tool
  set), when it was updated in this turn and still has steps that are not completed. Each
  version of the plan sends the turn back once: a model that answers again without changing
  the plan (because the step waits on the user, say) ends its turn.
- **An answer that leaves work.** In a turn that used tools, a model reads the user's latest
  request, the last answer and the plan's open steps, and says whether the agent stopped with
  work it could do itself ("Next I'll...", a partial report, asking whether to go on with what
  was asked), needs the user (a decision, access, an action only the user can take), or is
  done. It is the model `[hooks.models]` names as `default`, or the session's own, at low
  effort; it adds one short request at the end of such a turn. If it fails or takes over a
  minute, the turn ends as before.

When one of these holds, a developer message tells the model what was found and to carry on
until the request is done, or to say plainly what it needs from the user; a warning tells the
user. Stop hooks run after this, once the turn is really ending. The model's instructions also
say, from the start, to carry the request to the end rather than stop to report or announce
the next step.

This happens up to 3 times in a row, and 12 times in a turn; a request that calls tools starts
the count in a row again. It is not done for the harness's own sessions (reviews, compaction,
memory consolidation, hooks), in Plan mode, or for a subagent past its `maxTurns`. To change
the number, turn the whole of it off with `0`, or keep the first two signs without the judging
model:

```toml
# ~/.codex/ccn-config.toml
[harness]
continue_unfinished = 3
unfinished_judge = true
```

Not covered: a model that sends no phase with its messages (other providers) is caught only
by its plan and by the judging model.

## Commands that outlast their timeout

With the Claude tool set on, a `Bash` command that was not started with `run_in_background`
used to be stopped at its timeout (2 minutes, or the `timeout` the model gave, at most 10),
and whatever it had built or downloaded by then was lost. Now it keeps running:

- The call returns at the timeout with the command's id, the output it has written so far,
  and how to read the rest (`write_stdin` with that id).
- The command is then a background command like any other: the model is told when it ends
  (see "Waking for finished background work"), and it is stopped with the session.
- Its `cd` does not carry over to the next command, as with one started with
  `run_in_background`; one that finishes before its timeout carries it over as usual.
- If the turn is interrupted while the call still waits, the command is stopped, as before.
- `sleep` as the first word is still stopped at the timeout, as in Claude Code: there is
  nothing to go on with while a command only waits.

This needs Codex's unified exec, which keeps processes running; without it, and with
`background_on_timeout = false`, commands are stopped at their timeout as before, and the
model is told `Command timed out after ...` (it used to read `Exit code 124`).

Codex's own `exec_command` never stopped a command at a time limit and is unchanged.

## Long command output kept in a file

When a command's output is longer than the model is shown, the model sees its head and its
tail and nothing of the middle, and used to run the command again to see more. Now the output
is written to a file and the last line of what the model reads names it:

```
[Full output saved to: /tmp/ccn-tool-output/<session>/<chunk>.txt - read or search that file
for the part you need instead of running the command again]
```

- This holds for `exec_command`, `write_stdin` and the Claude tool set's `Bash`.
- The files are in the system's temporary directory, in a directory of the session that only
  the user can read. A session's directory is removed once nothing was written to it for a
  week, the next time any session keeps an output.
- Codex itself collects at most 1 MiB of a command's output, the first and the last half of
  that. For a larger output the file holds those two parts, and the line says so.
- Nothing is written for a command that runs on another machine (a remote environment): the
  file would not be where the model's next command runs.

Both are on by default and are turned off in `ccn-config.toml`:

```toml
[harness]
background_on_timeout = false
spill_long_output = false
```

## Monitor and scheduled prompts

Four tools let the model be called back in place of polling. They are offered whether or not
the Claude tool set is on, under the names and with the parameters Claude Code's tools have.

### `Monitor`

`Monitor` starts a long-running command and tells the model what it writes. Parameters:
`command`, `description` (a few words naming what is watched), `timeout_ms` (default 300000,
between 1000 and 1800000) and, an addition of this project, `pattern`, a regular expression
that only lines to deliver match.

- The command is started as a background command is: same approvals, same sandbox, with the
  Claude tool set on the `Bash` permission rules first. It keeps its `session_id`, so
  `write_stdin` still reads all its output and Ctrl-C stops it.
- Lines arrive in `<monitor_event>` messages: those written within 200 ms of each other in
  one, and at most one event every 2 seconds. An event carries up to 40 lines of up to 2000
  bytes; more are counted, not sent. An event starts a turn in an idle session, by the rules
  of "Waking for finished background work".
- The monitor stops its command, with one last event that says why, at the timeout and after
  100 events. When the command ends by itself, its exit is reported as any background
  command's.
- It needs Codex's unified exec.

Not covered: lines the command writes in the instant between the end of the starting call
and the monitor taking over are in `write_stdin`'s output but in no event, and a monitor that
cannot keep up with a flood of output loses chunks, which an event's `omitted_lines` counts.
Claude Code's `ws` parameter (a WebSocket to watch) is not offered.

### `CronCreate`, `CronList`, `CronDelete`

`CronCreate` schedules a prompt: `cron` is a 5-field expression in local time (minute, hour,
day of month, month, day of week; `*`, numbers, ranges, steps and lists; Sunday is 0 or 7;
day of month and day of week together match either), `prompt` the text to deliver, and
`recurring` (default true) whether it is delivered at every match or once.

- A due job is delivered as a `<scheduled_prompt>` message and starts a turn, while no turn is
  running; one that comes due during a turn waits for it to end. Where a session may not be
  woken (Plan mode, a subagent, just interrupted), the prompt is recorded and read at the next
  turn.
- Jobs live in the session and are gone when it ends: Claude Code's `durable` jobs, kept in a
  file, are not offered, and neither is its jitter.
- A recurring job runs one last time once it is 7 days old and is then removed. At most 50
  jobs. A schedule without a time in the next year is refused.
- `CronList` lists the jobs with their next time; `CronDelete` cancels one by its id.

All four are on by default and are turned off together:

```toml
[harness]
background_tools = false
```

## Rewinding puts the files back

Going back to an earlier prompt (Esc, then Esc to pick one, Enter) used to change the
conversation only: the files stayed as the turns taken away had left them. Now the files can
go back too.

- Whenever an edit is applied (`apply_patch`, also when typed in the shell, and the Claude
  tool set's `Write` and `Edit`), what it replaced is kept: for each file, its text before
  the turn's first edit of it, or that the file did not exist. One checkpoint a turn, in
  `$CODEX_HOME/file-history/<thread>/<turn>.json`, readable by the user alone.
- On a rewind, if the turns taken away changed files that still differ from what they held,
  a list asks what to put back: **Restore code and conversation**, **Restore conversation**
  (what a rewind always did), **Restore code** or **Never mind**. It names the files.
  Without such files the rewind goes on as before, unasked.
- Putting back writes each file as it was before the earliest of those turns, and removes
  files they created.

What it does not cover, and the list says so: changes made by shell commands or by hand. Also
not covered: files that are not text or are larger than 10 MiB, and edits in a remote
environment (the checkpoints are on this machine); a turn with such an edit is marked, and the
list says the files may not end up exactly as they were. Checkpoints are not removed when a
session ends.

To turn the checkpoints off:

```toml
[harness]
file_checkpoints = false
```

## Permissions: Full Access, automatic review and the sandbox

Three ways to run, by how much is asked of the user:

| Mode | Sandbox | Who decides what would be asked |
| --- | --- | --- |
| Ask for approval | on | the user |
| Approve for me (`--approve-for-me`, or `/permissions`) | on | a reviewer model; the user after repeated denials |
| Full Access (`--dangerously-bypass-approvals-and-sandbox`, or `/permissions`) | off | nobody: it runs |

In every mode, deny rules, `forbidden` rules and hooks that block still stop a call, and what
the user's own configuration asks about is asked of the user: a Claude Code `ask` rule, a
hook's `ask`, a Codex `prompt` rule.

### Full Access

Full Access used to refuse what it could not ask about. It now runs what was Codex's own
caution, since the user turned that off:

- commands Codex calls dangerous (`rm -rf`), which were refused as "not permitted";
- a call that asks to leave the sandbox (`sandbox_permissions: "require_escalated"`, or
  `dangerouslyDisableSandbox` of the Claude tool set), which was refused although there is no
  sandbox to leave.

What the user's rules and hooks ask about is asked, where it used to be refused. The reviewer
model is not consulted for it: in Full Access it would allow everything.

A run nobody attends (`jjcn exec`) cannot be asked, and refuses those calls. For such runs:

```sh
jjcn exec --dangerously-approve-everything "<PROMPT>"
```

is Full Access with a yes to each of them.

### Approve for me

A command that stays in the sandbox runs without anyone being asked. One that has to leave it,
or that Codex would otherwise ask about, goes to the reviewer model in place of the user. On
top of what Codex did already:

- The reviewer's model can be named. It is the provider's own review model by default
  (`gpt-5.6-luna` with an API key, `codex-auto-review` with a ChatGPT login):

  ```toml
  # ~/.codex/config.toml
  [auto_review]
  model = "gpt-5.6-luna"
  ```

  With a ChatGPT login, only requests for `codex-auto-review` are marked as reviews of the
  turn they belong to; another model's are sent as ordinary requests.
- When the reviewer has denied too much in one turn (3 requests in a row, or 10 of the last
  50), the turn used to be interrupted. In the terminal interface the user is now asked about
  that request instead, and the count starts over. `jjcn exec` and subagents, which nobody
  attends, are interrupted as before.
- A command the sandbox denied used to fail, and the model had to send it again asking to
  leave the sandbox. Now the retry outside the sandbox is put to the reviewer at once.
- An allow rule, or a hook's `allow`, is the last word on a call that asks to leave the
  sandbox: it runs outside it without asking, as in Claude Code.

### What the sandbox cannot run

`sudo` cannot work in the sandbox, which is made of exactly what stops it (a user namespace,
no capabilities, no new privileges). A call that runs one of the commands listed here
therefore asks to leave the sandbox from the start, in place of failing inside it first; the
approval that takes is the user's, or the reviewer's under "Approve for me":

```toml
# ~/.codex/ccn-config.toml
[harness]
unsandboxed_commands = ["sudo", "su", "doas"]   # the default; [] turns it off
```

A command is found by its name at the start of a plain command (`cd /tmp && sudo make
install`); a script too involved to split into plain commands is left as it is.

On Linux, the sandbox's `/dev` held only the standard nodes, so CUDA and any other use of the
GPU failed in it. The host's GPU devices (`/dev/nvidia*`, `/dev/dri`, `/dev/kfd`) are now
bound in when the machine has them; they give no access to files or to the network.
`CCN_SANDBOX_GPU=0` in the environment leaves them out.
