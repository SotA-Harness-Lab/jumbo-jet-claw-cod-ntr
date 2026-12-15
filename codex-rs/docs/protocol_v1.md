How a client drives the core: the types are in [protocol.rs](../protocol/src/protocol.rs) and
[turn_input.rs](../protocol/src/turn_input.rs), the entry points in
[codex_thread.rs](../core/src/codex_thread.rs).

A program outside this workspace uses the [app server](../app-server/README.md) instead.

## Entities

- Model: the service that answers requests, over the Responses API.
- Thread: one conversation with its settings and history, a `CodexThread`. `ThreadManager`
  starts, resumes and forks threads; `start_thread` returns the thread with its
  `SessionConfiguredEvent`.
- Turn: a thread's work for one input, until the model returns nothing more to act on.
  A thread runs one regular turn at a time; later input steers it.
- Client: what drives the thread, such as the terminal interface, `jjcn exec` or the app server.

## Interface

A client talks to a thread through two queues.

- Submissions (client to thread): `CodexThread::submit(op)` queues an `Op` and returns the
  submission's ID. `Op` is `non_exhaustive` and has no serialized form: it is an in-process Rust
  type.
- Turn input goes through its own methods, each taking a `TurnInputRequest`:

  | Method                | Behaviour                                                  |
  | --------------------- | ---------------------------------------------------------- |
  | `start_or_steer_turn` | Starts a turn when the thread is idle, steers it otherwise. |
  | `start_turn_if_idle`  | Starts a turn, or declines when the thread is not idle.    |
  | `steer_turn`          | Steers the turn with the expected ID, or declines.         |

  Declined input is neither recorded nor queued.
- Events (thread to client): `CodexThread::next_event()` returns the next `Event`. Its `id` is
  its submission's ID and its `msg` an `EventMsg`, serialized as JSON tagged by `type`.

Some of the `Op` variants:

- `Op::Interrupt`: aborts the running turn; the thread answers with `EventMsg::TurnAborted`.
- `Op::ExecApproval`, `Op::PatchApproval`: the `ReviewDecision` for an approval request.
- `Op::ThreadSettings`: changes the thread's settings.
- `Op::Compact`: compacts the history.
- `Op::Shutdown`: ends the thread.

Some of the `EventMsg` variants:

- `TurnStarted`: a turn began, with `turn_id`, `model_context_window` and
  `collaboration_mode_kind`.
- `AgentMessageContentDelta`, `AgentMessage`: the model's text, streamed and complete.
- `PlanDelta`: streamed text of a proposed plan.
- `ExecCommandBegin`, `ExecCommandEnd`: a command started and ended.
- `ExecApprovalRequest`: a command waits for `Op::ExecApproval`.
- `RequestUserInput`: a tool asks the user questions; a question may set `isOther` to add a
  free-form choice and `multiSelect` to take several choices, and an option may carry a
  `preview` to show while it is highlighted.
- `TurnComplete`: the turn ended, with `turn_id` and `last_agent_message`, and `error` when it
  failed.
- `TurnAborted`: the turn was stopped; its reason is `Interrupted`, `Replaced`, `ReviewEnded` or
  `BudgetLimited`.
- `Error`, `Warning`: a failure of the submission, and a notice to show while the turn goes on.

`TurnStarted` and `TurnComplete` serialize as `task_started` and `task_complete`; `turn_started`
and `turn_complete` are accepted when read.

### UserInput items

A `TurnInputRequest` that carries user input holds `UserInput` items:

- `text`: plain text, with optional `text_elements` marking spans of it.
- `image`, `local_image`: an image by reference or by path.
- `audio`, `local_audio`: audio by reference or by path.
- `skill`: a skill chosen by the user (`name`, `path` to its `SKILL.md`).
- `mention`: an app or plugin chosen by the user (`name`, `path` such as `app://<CONNECTOR_ID>`
  or `plugin://<PLUGIN_NAME>@<MARKETPLACE_NAME>`).

## Example flow

One input, one command that needs approval, then the answer:

```mermaid
sequenceDiagram
    participant client as Client
    participant thread as Thread
    participant model as Model
    client->>thread: start_or_steer_turn
    thread->>client: TurnStarted
    thread->>model: request
    model->>thread: response (command)
    thread->>client: ExecApprovalRequest
    client->>thread: Op::ExecApproval
    thread->>client: ExecCommandBegin
    thread->>client: ExecCommandEnd
    thread->>model: request with the command's output
    model->>thread: response (message)
    thread->>client: AgentMessage
    thread->>client: TurnComplete
```

A client that sends `Op::Interrupt` during the turn receives `TurnAborted` in place of
`TurnComplete`.
