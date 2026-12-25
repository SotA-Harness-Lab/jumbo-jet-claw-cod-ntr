# Long-running commands and background work

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/long-running-work.md">中文</a>
</p>

What jjcn does with commands that take long, write a lot, or keep running while the model does
something else. The `[harness]` settings named here are in `$CODEX_HOME/ccn-config.toml` (see
[Configuration](./config.md#the-forks-own-file-ccn-configtoml)).

## Commands that outlast their timeout

A `Bash` command keeps running in the background when it reaches its timeout: 2 minutes, or the
`timeout` the model gave, at most 10 minutes.

- The call returns the command's id and its output so far; `write_stdin` with that id reads the
  rest.
- The model is told when the command ends
  ([Waking for finished background work](#waking-for-finished-background-work)).
- Its `cd` does not carry over to the next command.
- The command is stopped when the turn is interrupted while the call still waits.
- A command whose first word is `sleep` is stopped at the timeout.

`background_on_timeout = false` stops every command at its timeout.

## Time limit of background commands

Where nobody attends the session, a background command is stopped at a time limit.

| Session | Default limit |
| --- | --- |
| The TUI (with `--daemon` too), `jjcn acp`, `jjcn remote-control`, `jjcn app-server --attended` | none |
| `jjcn exec` | 10 minutes |
| `jjcn app-server` without `--attended` | 30 minutes |

A subagent follows the program it runs in.

- The `timeout` passed with `run_in_background` or `interactive` replaces the default, up to 2
  hours. Where the default is none, it has no effect.
- A command moved to the background at its timeout gets the default, counted from the move.
- `BASH_DEFAULT_TIMEOUT_MS`, when larger, replaces the default. `BASH_MAX_TIMEOUT_MS`, when over
  2 hours, replaces the maximum.
- Both are read from the environment and the `env` of Claude Code's settings files.
- At the limit the command and every process descended from it are killed, and the model
  receives a `<background_command_notification>`. `write_stdin` then returns the unread output
  with exit code 124.

## When jjcn ends

The processes jjcn starts end with it, however it ends: quitting, a crash, a closed terminal or
`kill -9`. That covers shell commands, hooks, stdio MCP servers, language servers, plugin
helpers and what these started.

- A process that left its process group (`setsid`, `setpgid`) and whose parent has exited
  outlives jjcn.
- A helper that a successfully finished hook left running is not killed.
- Start a command that is to outlive jjcn through a service manager (`launchctl`,
  `systemd-run`).

## Long command output kept in a file

Of an output of `Bash` or `write_stdin` too long to show, the model sees the head and the tail.
The last line names a file with the whole output:

```
[Full output saved to: /tmp/ccn-tool-output/<session>/<chunk>.txt - read or search that file
for the part you need instead of running the command again]
```

- The files are in the system's temporary directory, readable by the user alone.
- A session's directory is removed once nothing was written to it for a week.
- Of an output over 1 MiB, the file holds the first and the last 512 KiB.
- Nothing is written for a command that runs on another machine.

`spill_long_output = false` turns this off.

## Waking for finished background work

An idle session starts a new turn by itself when work it left in the background ends.

- **Background commands.** The model receives a `<background_command_notification>` with the
  command, its `session_id` and its exit code. `write_stdin` with that id returns the unread
  output.
- **Background agents.** The notice that a spawned agent finished starts a turn in the idle
  parent.
- **Hooks.** A hook with `"asyncRewake": true` in Claude Code's settings runs in the
  background; at exit code 2 the model receives its stderr (or stdout) as a `<system-reminder>`.
  After 8 such notices in a row with no prompt of yours in between, the next ones start no
  turn and are read at the next one; `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` sets another number,
  and `0` removes the limit.
- While a turn is running, the notice goes into that turn.
- A subagent, a session in Plan mode and one the user has just interrupted are not woken: the
  model reads the notice at the next turn.

To turn it off, set `CCN_BACKGROUND_WAKE=0` in the environment, or:

```toml
# $CODEX_HOME/config.toml
[features]
wake_on_agent_messages = false
```

Commands then send no notice, and the notice of an agent or a hook waits for the next turn.

## Monitor and scheduled prompts

Four tools call the model back in place of polling. `background_tools = false` turns them off
together.

### `Monitor`

`Monitor` starts a long-running command and tells the model what it writes.

| Parameter | Default | Meaning |
| --- | --- | --- |
| `command` | | The command to start |
| `description` | | A few words naming what is watched |
| `timeout_ms` | 300000 | When the monitor stops the command; 1000 to 1800000 |
| `pattern` | every line | A regular expression that delivered lines match |

- The command starts as a background command does, with the same approvals, sandbox and `Bash`
  permission rules. `write_stdin` with its `session_id` still reads all its output.
- Lines arrive in `<monitor_event>` messages, at most one every 2 seconds, each with up to 40
  lines of up to 2000 bytes; `omitted_lines` counts the rest.
- An event starts a turn in an idle session.
- The monitor stops its command at the timeout and after 100 events.
- Lines written in the instant before the monitor takes over are in `write_stdin`'s output and
  in no event.

### `CronCreate`, `CronList`, `CronDelete`

`CronCreate` schedules a prompt for the session.

| Parameter | Default | Meaning |
| --- | --- | --- |
| `cron` | | A 5-field expression in local time: minute, hour, day of month, month, day of week |
| `prompt` | | The text to deliver |
| `recurring` | `true` | Deliver at every match, or once |

- `cron` takes `*`, numbers, ranges, steps and lists. Sunday is 0 or 7. A day of month and a day
  of week together match either.
- A due job arrives as a `<scheduled_prompt>` message and starts a turn; during a turn it waits
  for the turn to end.
- Jobs are gone when the session ends. A session holds at most 50.
- A recurring job runs one last time once it is 7 days old.
- A schedule with no time in the next year is refused.
- `CronList` lists the jobs with their next time; `CronDelete` cancels one by its id.
