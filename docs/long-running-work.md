# Long-running commands and background work

What jjcn does with commands that take long, write a lot, or keep running while the model does
something else. These are changes jjcn makes to the harness itself; the settings named here are
in `~/.codex/ccn-config.toml` (see [Configuration](./config.md#the-forks-own-file-ccn-configtoml)).

## Commands that outlast their timeout

A `Bash` command that was not started with `run_in_background` keeps running when it reaches
its timeout (2 minutes, or the `timeout` the model gave, at most 10), so that what it has built
or downloaded by then is not lost:

- The call returns at the timeout with the command's id, the output it has written so far,
  and how to read the rest (`write_stdin` with that id).
- The command is then a background command like any other: the model is told when it ends
  (see [Waking for finished background work](#waking-for-finished-background-work)), and it is stopped with the session,
  or at its [time limit](#time-limit-of-background-commands) in a session nobody attends.
- Its `cd` does not carry over to the next command, as with one started with
  `run_in_background`; one that finishes before its timeout carries it over as usual.
- If the turn is interrupted while the call still waits, the command is stopped.
- `sleep` as the first word is stopped at the timeout, as in Claude Code: there is
  nothing to go on with while a command only waits.

This needs Codex's unified exec, which keeps processes running; without it, and with
`background_on_timeout = false`, commands are stopped at their timeout, and the model is told
`Command timed out after ...`.

## Time limit of background commands

In a session nobody attends, a command left running in the background is stopped at a time
limit, as in Claude Code, so that a forgotten server or watcher does not run for as long as
the program does. In a session a person works in, background commands have no limit.

| Session | Attended | Default limit |
| --- | --- | --- |
| The TUI, `jjcn acp` | yes | none |
| An app-server started with `--session-source vscode` (the default: editor extensions, the Python SDK) | yes | none |
| `jjcn exec` (its prompt is text) | no | 10 minutes |
| An app-server started with `--session-source app-server` (or `mcp`) | no | 30 minutes |

A subagent, and a thread resumed from another kind of session, follow the program they run in.

- A command started with `run_in_background` (or `interactive`) gets the default, or the
  `timeout` passed with it, at most 2 hours. In an attended session that `timeout` has no
  effect.
- A command moved to the background at its timeout gets the default, counted from the move.
- `BASH_DEFAULT_TIMEOUT_MS` above the default replaces it, and when the larger of
  `BASH_MAX_TIMEOUT_MS` and `BASH_DEFAULT_TIMEOUT_MS` is over 2 hours, it is the maximum
  instead. Both are read from the environment and the `env` of Claude Code's settings files.
- The result of the call that leaves the command running says how long it has.
- At the limit the command's process group is killed, every process descended from it with
  it, and the model receives a `<background_command_notification>` with the command, its
  `session_id` and `Background command "<description>" was stopped after reaching its
  background time limit.` (the command itself where the call gave no description). Output it
  has not read is still returned by `write_stdin` with that id, with exit code 124. A
  session nobody attends is woken by it as by any finished background work.

## When jjcn ends

The processes jjcn starts end with it, however it ends: quitting, a crash, a closed terminal
or `kill -9`. This covers shell commands (background ones and those moved to the background at
their timeout included), hooks still running, MCP servers started over stdio, language
servers, plugin helpers, and the processes these started: those still in their process group,
and those that left it (`setsid`, `setpgid`) while the process that started them still runs.
A process that left its group and whose parent has exited (a daemon that detached itself) is
out of reach, and outlives jjcn.

- jjcn starts a small guard process before its first child. The guard holds the other end of
  a pipe only jjcn writes to; when jjcn is gone, the pipe closes and the guard stops every
  process group jjcn registered, with everything descended from them, and kills them. A guard
  that dies is started again at the next child, with the groups still running.
- A hook that finished successfully may leave a helper running on purpose; such a helper is
  not killed.
- A command that is to outlive jjcn is best handed to a service manager (`launchctl`,
  `systemd-run`), which starts it outside jjcn's processes.

## Long command output kept in a file

When a command's output is longer than the model is shown, the model sees its head and its
tail and nothing of the middle, and used to run the command again to see more. Now the output
is written to a file and the last line of what the model reads names it:

```
[Full output saved to: /tmp/ccn-tool-output/<session>/<chunk>.txt - read or search that file
for the part you need instead of running the command again]
```

- This holds for `Bash` and `write_stdin`.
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

## Waking for finished background work

A session that has nothing to do goes on by itself when work it left in the background ends:
the model is told, and a new turn starts without the user typing anything. Before, the model
only learned of it at the user's next message, or by polling.

- **Background commands.** When a command started by `Bash` with `run_in_background` ends
  after the call that started it has returned,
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

## Monitor and scheduled prompts

Four tools let the model be called back in place of polling. They have the names and the
parameters of Claude Code's tools.

### `Monitor`

`Monitor` starts a long-running command and tells the model what it writes. Parameters:
`command`, `description` (a few words naming what is watched), `timeout_ms` (default 300000,
between 1000 and 1800000) and, an addition of this project, `pattern`, a regular expression
that only lines to deliver match.

- The command is started as a background command is: same approvals, same sandbox, with
  the `Bash` permission rules checked first. It keeps its `session_id`, so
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
