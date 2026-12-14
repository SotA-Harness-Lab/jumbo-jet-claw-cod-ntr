# FAQ

## Which CLI does the SDK start?

The `jjcn` found on `PATH`, as `jjcn app-server --listen stdio://`. With
`CodexConfig.codex_bin` set, the executable at that path instead.

## Thread vs turn

- A `Thread` is conversation state.
- A turn is one model execution inside that thread.
- Multi-turn chat means multiple turns on the same `Thread`.

## `run()` vs `stream()`

- `Thread.run(...)` starts a turn and returns `TurnResult`.
- `TurnHandle.run()` collects the same `TurnResult` for a turn started with `Thread.turn(...)`.
- `TurnHandle.stream()` yields each `Notification` of the turn as it arrives.

Choose `run()` for most apps. Choose `stream()` for progress UIs, custom timeout logic, or custom parsing.

## Sync vs async clients

`AsyncCodex` has the same methods as `Codex`, awaited. `Codex()` starts the CLI
in its constructor; `AsyncCodex` starts it on `async with` entry or on the
first awaited call.

## How do I pass untrusted external content?

Pass an `ExternalMessage` as the whole input of `thread.run(...)` or
`thread.turn(...)`:

```python
from openai_codex import ExternalMessage

result = thread.run(ExternalMessage(
    tool_name="notifications",
    namespace="slack",
    content="Deployment notification: the staging checks failed.",
))
```

The content has tool-level authority, below user and developer instructions,
and authorizes nothing. See the [API reference](api-reference.md#externalmessage)
and the [runnable example](../examples/16_external_message).

## Why does `ExternalMessage` or a turn option raise `CodexError`?

`ExternalMessage`, `turn_service_tier`, `source`, and `include_turns` on
resume and fork need a CLI of version 0.151.0 or newer. A CLI that reports
`0.0.0` (a build from source) passes when its schema has the field. The SDK raises `CodexError` before sending the request to any other
CLI.

## Does `include_turns=False` remove the conversation's context?

No. On `thread_resume(...)` and `thread_fork(...)`, it only keeps the turn
history out of the server's response. Retrieve saved history with
`thread.read(include_turns=True)`.

## How do I change the service tier for just one turn?

Pass `turn_service_tier=` to `thread.run(...)` or `thread.turn(...)`.
`service_tier=` changes the thread's setting for later turns too.

## Why does the constructor fail?

`Codex()` starts the CLI and calls `initialize` in `__init__`. Common causes:

- `codex_bin` points to a missing file (`FileNotFoundError`)
- `codex_bin` is not set and `jjcn` is not on `PATH` (`FileNotFoundError`)
- the CLI exits or does not answer `initialize` with its name and version

## Why does a turn "hang"?

A turn is complete only when `turn/completed` arrives for that turn ID. With
`stream()`, keep consuming notifications until then; `run()` does so itself.

## How do I retry safely?

Wrap the call in `retry_on_overload(...)`, which retries only `ServerBusyError`
and other overload errors. `InvalidParamsError` and `MethodNotFoundError` do
not go away on a retry: fix the input, or use a CLI that has the method.

## Common pitfalls

- Starting a new thread for every prompt when you wanted continuity.
- Forgetting to `close()` (or not using context managers).
- Reading a turn's items from `turn/completed` instead of `TurnResult.items`.
- Putting an `ExternalMessage` into an input list; it must be the whole input.
