# Turns that finish their work

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/turns.md">中文</a>
</p>

jjcn keeps a turn going in two cases where it would end early. Both show a warning when they
act, and both are set in `~/.codex/ccn-config.toml`
(see [Configuration](./config.md#the-forks-own-file-ccn-configtoml)):

```toml
[harness]
output_limit_continuations = 3
continue_unfinished = 3
unfinished_judge = true
```

| Key | Default | Meaning |
| --- | --- | --- |
| `output_limit_continuations` | `3` | How many responses in a row, cut off at the output token limit, are continued. `0` turns it off. |
| `continue_unfinished` | `3` | How many times in a row a turn that stops with work left is sent back to work. `0` turns it off, the judging model included. |
| `unfinished_judge` | `true` | Whether a model reads the last answer to tell whether work was left. |

## A response cut off at the output limit

The model is asked to continue with a shorter response. Tool calls and messages the response
had completed stay, and text it had begun is kept as written. One more cut-off response after
the limit fails the turn with `Incomplete response returned, reason: max_output_tokens`.

With `responses.process_mode = "after_complete_response"` nothing of a cut-off response is
kept, and the model starts that step over.

## A turn that stops with work left

Before a turn ends, jjcn looks for three signs. When it finds one, it tells the model to
carry on or to say plainly what it needs from the user:

- **Commentary with nothing after it.** The last message announced a next step and no tool
  call followed.
- **A plan with steps left.** The turn changed the `TodoWrite` plan and it still has steps
  that are not completed. Each version of the plan sends the turn back once.
- **An answer that leaves work.** In a turn that used tools, a model judges whether the agent
  stopped with work it could do itself.

The judging model is the one `[hooks.models]` names as `default`, or the session's own, at low
effort. If it fails or takes over a minute, the turn ends.

A turn is sent back at most four times `continue_unfinished` in all; a request that calls tools
starts the count in a row again. Stop hooks run once the turn is really ending.

It is not done in Plan mode, for a subagent past its `maxTurns`, or for jjcn's own sessions
(reviews, compaction, memory consolidation, hooks). A model that sends no phase with its
messages is caught only by its plan and by the judging model.
