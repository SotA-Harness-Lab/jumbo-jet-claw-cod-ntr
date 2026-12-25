# OpenAI Codex Python SDK - API Reference

Public surface of `openai_codex`.

## Package Entry

```python
from openai_codex import (
    Codex,
    AsyncCodex,
    CodexConfig,
    ApprovalMode,
    Sandbox,
    ChatgptLoginHandle,
    DeviceCodeLoginHandle,
    AsyncChatgptLoginHandle,
    AsyncDeviceCodeLoginHandle,
    Thread,
    AsyncThread,
    TurnHandle,
    AsyncTurnHandle,
    ParsedTurnResult,
    TurnResult,
    OutputParseError,
    Input,
    InputItem,
    RunInput,
    TextInput,
    ImageInput,
    LocalImageInput,
    SkillInput,
    MentionInput,
    ExternalMessage,
)
from openai_codex.types import (
    Account,
    AccountLoginCompletedNotification,
    CancelLoginAccountResponse,
    CancelLoginAccountStatus,
    GetAccountResponse,
    InitializeResponse,
    Notification,
    Personality,
    ReasoningEffort,
    ReasoningSummary,
    ThreadItem,
    ThreadReadResponse,
    ThreadTokenUsage,
    Turn,
    TurnError,
    TurnStatus,
)
```

- Version: `openai_codex.__version__`
- Requires Python >= 3.10
- Protocol value and event types live in `openai_codex.types`

## CodexConfig

```python
CodexConfig(codex_bin=None, launch_args_override=None, config_overrides=(), cwd=None, env=None,
            client_name="codex_python_sdk", client_title="Codex Python SDK",
            client_version=openai_codex.__version__, experimental_api=True)
```

| Field                                           | Meaning                                                                                          |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `codex_bin: str \| None`                        | Executable to start. `None` starts the `jjcn` found on `PATH`.                                   |
| `launch_args_override: tuple[str, ...] \| None` | Whole command line to run in place of `<codex_bin> [--config ...] app-server --listen stdio://`. |
| `config_overrides: tuple[str, ...]`             | `key=value` entries, each passed as `--config`.                                                  |
| `cwd: str \| None`                              | Working directory of the CLI process.                                                            |
| `env: dict[str, str] \| None`                   | Variables added to the inherited environment.                                                    |
| `client_name`, `client_title`, `client_version` | Client identity sent in `initialize`.                                                            |
| `experimental_api: bool`                        | Whether `initialize` asks for the experimental API.                                              |

## Codex (sync)

```python
Codex(config: CodexConfig | None = None)
```

The constructor starts the CLI and initializes the connection. Use it as a
context manager, or call `close()`:

```python
with Codex() as codex:
    ...
```

Properties/methods:

- `metadata -> InitializeResponse`
- `close() -> None`
- `login_api_key(api_key: str) -> None`
- `login_chatgpt() -> ChatgptLoginHandle`
- `login_chatgpt_device_code() -> DeviceCodeLoginHandle`
- `account(*, refresh_token: bool = False) -> GetAccountResponse`
- `logout() -> None`
- `thread_start(*, approval_mode=ApprovalMode.auto_review, base_instructions=None, config=None, cwd=None, developer_instructions=None, ephemeral=None, model=None, model_provider=None, personality=None, sandbox: Sandbox | None = None, service_name=None, service_tier=None, session_start_source=None, thread_source=None) -> Thread`
- `thread_list(*, archived=None, cursor=None, cwd=None, limit=None, model_providers=None, search_term=None, section_id=None, sort_direction=None, sort_key=None, source_kinds=None, use_state_db_only=None) -> ThreadListResponse`
- `thread_resume(thread_id: str, *, approval_mode=None, base_instructions=None, config=None, cwd=None, developer_instructions=None, include_turns: bool | None = None, model=None, model_provider=None, personality=None, sandbox: Sandbox | None = None, service_tier=None) -> Thread`
- `thread_fork(thread_id: str, *, approval_mode=None, base_instructions=None, config=None, cwd=None, developer_instructions=None, ephemeral=None, include_turns: bool | None = None, model=None, model_provider=None, sandbox: Sandbox | None = None, service_tier=None, thread_source=None) -> Thread`
- `thread_archive(thread_id: str) -> ThreadArchiveResponse`
- `thread_unarchive(thread_id: str) -> Thread`
- `models(*, include_hidden: bool = False) -> ModelListResponse`

On `thread_resume(...)` and `thread_fork(...)`, `include_turns` says whether the
server loads turn history into its response; `None` leaves the server's default.
It does not change the model's context. Read the history with
`thread.read(include_turns=True)`.

### Approval mode

| Value                      | Behavior                                                          |
| -------------------------- | ----------------------------------------------------------------- |
| `ApprovalMode.auto_review` | Escalated permission requests go to the CLI's automatic reviewer. |
| `ApprovalMode.deny_all`    | The CLI never asks for approval.                                  |

`thread_start(...)` defaults to `auto_review`; elsewhere `None` keeps the
thread's setting. The SDK accepts the command and file-change approval requests
the CLI sends to it.

### Personality

`personality` is accepted by `thread_start(...)`, `thread_resume(...)`, `run(...)`
and `turn(...)`. `Personality.friendly` and `Personality.pragmatic` select no
style; model instructions define the tone.

`Personality.none` strips the literal `# Personality` section the next time the
CLI prepares instructions from the model catalog, such as when starting a thread
or switching models. It leaves explicitly supplied base instructions and an
existing thread's instructions as they are. `None` leaves the option unset.

`supports_personality` on the models returned by `models(...)` is always `False`.

## AsyncCodex (async parity)

```python
AsyncCodex(config: CodexConfig | None = None)
```

`AsyncCodex` starts the CLI on context entry or on the first awaited call:

```python
async with AsyncCodex() as codex:
    ...
```

Properties/methods:

- `metadata -> InitializeResponse`
- `close() -> Awaitable[None]`
- `login_api_key(api_key: str) -> Awaitable[None]`
- `login_chatgpt() -> Awaitable[AsyncChatgptLoginHandle]`
- `login_chatgpt_device_code() -> Awaitable[AsyncDeviceCodeLoginHandle]`
- `account(*, refresh_token: bool = False) -> Awaitable[GetAccountResponse]`
- `logout() -> Awaitable[None]`
- `thread_start(...) -> Awaitable[AsyncThread]`
- `thread_list(...) -> Awaitable[ThreadListResponse]`
- `thread_resume(thread_id: str, ...) -> Awaitable[AsyncThread]`
- `thread_fork(thread_id: str, ...) -> Awaitable[AsyncThread]`
- `thread_archive(thread_id: str) -> Awaitable[ThreadArchiveResponse]`
- `thread_unarchive(thread_id: str) -> Awaitable[AsyncThread]`
- `models(*, include_hidden: bool = False) -> Awaitable[ModelListResponse]`

The thread methods take the same keyword arguments as their `Codex` counterparts.

## Login handles

### ChatgptLoginHandle / AsyncChatgptLoginHandle

- `login_id: str`
- `auth_url: str`
- `wait() -> AccountLoginCompletedNotification`
- `cancel() -> CancelLoginAccountResponse`

### DeviceCodeLoginHandle / AsyncDeviceCodeLoginHandle

- `login_id: str`
- `verification_url: str`
- `user_code: str`
- `wait() -> AccountLoginCompletedNotification`
- `cancel() -> CancelLoginAccountResponse`

The async handles' methods return awaitables. `wait()` returns when its own
login attempt completes. API-key login completes in the call and returns no
handle.

## Thread / AsyncThread

- `id: str`
- `run(input: RunInput, *, approval_mode=None, cwd=None, effort=None, model=None, output_schema=None, personality=None, sandbox: Sandbox | None = None, service_tier=None, source=None, summary=None, turn_service_tier=None, output_type=None) -> TurnResult`
- `turn(input: RunInput, ...) -> TurnHandle`, with the keyword arguments of `run(...)` except `output_type`
- `read(*, include_turns: bool = False) -> ThreadReadResponse`
- `set_name(name: str) -> ThreadSetNameResponse`
- `compact() -> ThreadCompactStartResponse`

`AsyncThread` has the same methods, each returning an awaitable (`turn(...)` an
`AsyncTurnHandle`).

`run(...)` starts a turn, consumes its notifications until completion, and
returns a `TurnResult`; it raises `RuntimeError` when the turn fails:

- `id: str`
- `status: TurnStatus`
- `error: TurnError | None`
- `started_at: int | None`
- `completed_at: int | None`
- `duration_ms: int | None`
- `final_response: str | None`
- `items: list[ThreadItem]`
- `usage: ThreadTokenUsage | None`

`final_response` is `None` when the turn finishes without a final-answer or
phase-less assistant message item.

Use `turn(...)` when you need `stream()`, `steer()` or `interrupt()` before
collecting the result.

### Structured output

On both `Thread.run()` and `AsyncThread.run()`, pass a Pydantic `BaseModel`
subclass as `output_type`. A successful call returns a `ParsedTurnResult[Review]`
for `output_type=Review`. It has every field of `TurnResult`, including the
original `final_response`, plus `parsed` of type `Review`.

```python
from pydantic import BaseModel

from openai_codex import OutputParseError


class Review(BaseModel):
    summary: str
    issues: list[str]


try:
    result = await thread.run("Review the current diff.", output_type=Review)
except OutputParseError as exc:
    print(exc.result.id, exc.result.status, str(exc))
else:
    print(result.parsed.summary)
```

Use a model with a fixed set of fields and an object at the root. The SDK
requests [strict structured output](https://platform.openai.com/docs/guides/structured-outputs#supported-schemas).
It marks every field as required, removes defaults from the schema and forbids
extra keys, including in nested objects. Use a nullable type such as
`str | None` when a value can be absent. The API only supports a subset of
JSON Schema. For example, arbitrary dictionary keys are unsupported.

The schema and parser both use Python field names, even for fields with aliases.
The SDK checks JSON syntax, including invalid numbers such as `NaN`, then runs
Pydantic's strict JSON validation. Local validation applies model defaults for
omitted fields and rejects extra keys.
An interrupted turn, missing final response or invalid output raises
`OutputParseError`. Its `result` contains the original turn. For invalid JSON
or model values, `validation_error` contains the underlying error and may include
response text. Turn failures and async cancellation propagate unchanged.
The SDK never starts another turn to repair output.

Omit `output_type` to keep receiving a plain `TurnResult`. You can still pass
`output_schema` to `run()` or `turn()` to supply your own JSON Schema without
local parsing. Passing both options raises `ValueError` before the turn starts.

### Turn options

| Option                                | Behavior                                                                                                                                                                     |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `approval_mode: ApprovalMode \| None` | [Approval mode](#approval-mode) for this and subsequent turns.                                                                                                               |
| `cwd: str \| None`                    | Working directory for this and subsequent turns.                                                                                                                             |
| `effort: ReasoningEffort \| None`     | Reasoning effort for this and subsequent turns.                                                                                                                              |
| `model: str \| None`                  | Model for this and subsequent turns.                                                                                                                                         |
| `output_schema: dict \| None`         | JSON schema the final response must match.                                                                                                                                   |
| `personality: Personality \| None`    | See [personality](#personality).                                                                                                                                             |
| `sandbox: Sandbox \| None`            | See [Sandbox](#sandbox).                                                                                                                                                     |
| `service_tier: str \| None`           | Sets the thread's service tier for this and subsequent turns.                                                                                                                |
| `turn_service_tier: str \| None`      | Overrides the tier for a newly started turn only. `None` inherits the thread setting; `"default"` selects standard speed. Ignored when input joins an active turn.           |
| `source: str \| None`                 | Labels the caller that initiated a new turn, such as `"review_ui"`. This is metadata; it does not schedule work or grant authority. Ignored when input joins an active turn. |
| `summary: ReasoningSummary \| None`   | Reasoning summary mode.                                                                                                                                                      |

`ExternalMessage`, `turn_service_tier`, `source`, and `include_turns` on
resume/fork need a CLI of version 0.151.0 or newer. For a CLI that reports
`0.0.0` (a build from source), the SDK checks the fields against the output of
`<codex_bin> app-server generate-json-schema --experimental` instead.

Otherwise, and always with `launch_args_override` and version `0.0.0`, it raises
`CodexError` before sending the request.

## Sandbox

```python
from openai_codex import Codex, Sandbox

with Codex() as codex:
    thread = codex.thread_start(sandbox=Sandbox.workspace_write)
    result = thread.run("Review the diff only.", sandbox=Sandbox.read_only)
```

| Preset                    | Access                                                                |
| ------------------------- | --------------------------------------------------------------------- |
| `Sandbox.read_only`       | Read files, no writes.                                                |
| `Sandbox.workspace_write` | Read files; write inside the workspace and configured writable roots. |
| `Sandbox.full_access`     | No filesystem restrictions.                                           |

Without `sandbox=`, the CLI's configured default applies. A sandbox passed to
`run(...)` or `turn(...)` applies to that turn and subsequent turns.

## TurnHandle / AsyncTurnHandle

- `id: str`
- `thread_id: str`
- `steer(input: str | Input) -> TurnSteerResponse`
- `interrupt() -> TurnInterruptResponse`
- `stream() -> Iterator[Notification]`
- `run() -> TurnResult`

`AsyncTurnHandle` has the same methods; they return awaitables, and `stream()`
an `AsyncIterator[Notification]`.

- `stream()` and `run()` consume only notifications for their own turn ID.
- One client can stream multiple active turns concurrently.
- A handle from `thread.turn(...)` receives events from when the call sends its
  request.

## Inputs

```python
@dataclass class TextInput: text: str
@dataclass class ImageInput: url: str
@dataclass class LocalImageInput: path: str
@dataclass class SkillInput: name: str; path: str
@dataclass class MentionInput: name: str; path: str

InputItem = TextInput | ImageInput | LocalImageInput | SkillInput | MentionInput
Input = list[InputItem] | InputItem
RunInput = Input | str | ExternalMessage
```

Use `ImageInput` with a base64-encoded `data:image/...` URL; for a remote image,
download it and pass its local path with `LocalImageInput`.

A plain `str` is shorthand for `TextInput(...)` in `thread.run("...")`,
`thread.turn("...")`, and `turn.steer("...")`.

### ExternalMessage

`ExternalMessage` supplies **untrusted content** from another agent, tool, or
application. It reaches the model with tool-level authority, below user and
developer instructions, and establishes no user authorization or approval.

```python
from openai_codex import ExternalMessage

message = ExternalMessage(
    tool_name="notifications",
    namespace="slack",
    content="Deployment notification: the staging checks failed.",
)
result = thread.run(message)
```

| Field                           | Meaning                                                                                                                                                                  |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `tool_name: str`                | Required, nonempty name of the tool or application delivering the message.                                                                                               |
| `content`                       | Required text, or a sequence of structured content dictionaries or generated `FunctionCallOutputContentItem` models. Structured image content requires inline data URLs. |
| `namespace: str \| None = None` | Optional namespace for the tool name.                                                                                                                                    |

Pass one `ExternalMessage` as the complete input to `run(...)` or `turn(...)`,
never inside an input list. It starts a turn when the thread is idle or joins
an active regular turn.

It appears in saved history and item notifications as a `functionCallOutput`
item. Tool names and namespaces identify the source; they are not proof of its
identity or permission to act.

When a message joins an active turn, the new handle receives the items already
completed and the latest usage, then live notifications. Token deltas already
consumed are not replayed. Both handles collect the complete result, and closing
one stream leaves the other active.

`TurnHandle.steer(...)` accepts user input only; deliver an external message to
an active turn through `thread.turn(message)`.

See the [external message examples](../examples/16_external_message) for a user
request followed by an external notification.

## Notifications

`stream()` yields `Notification(method: str, payload)`. A known method has a
typed payload from `openai_codex.types`; an unknown method, or a payload that
fails validation, has an `UnknownNotification` whose raw data is in `.params`.

Generated `HookMetadata` wraps one of four handler variants (command, MCP tool,
prompt, agent): read it through `.root`, check `handler_type`, then read that
variant's fields. Only a `"command"` handler has a `command` field.

## Retry + errors

```python
from openai_codex import (
    retry_on_overload,
    is_retryable_error,
    CodexError,
    TransportClosedError,
    JsonRpcError,
    CodexRpcError,
    ParseError,
    InvalidRequestError,
    MethodNotFoundError,
    InvalidParamsError,
    InternalRpcError,
    ServerBusyError,
    RetryLimitExceededError,
)
```

- `retry_on_overload(op, *, max_attempts=3, initial_delay_s=0.25, max_delay_s=2.0, jitter_ratio=0.2)`
  calls `op()` again after an overload error, with exponential backoff and jitter.
- `is_retryable_error(exc)` is true for `ServerBusyError` and other overload errors.

| Error                     | Raised when                                                           |
| ------------------------- | --------------------------------------------------------------------- |
| `CodexError`              | Base class of the SDK's errors.                                       |
| `TransportClosedError`    | The connection to the CLI closes unexpectedly.                        |
| `JsonRpcError`            | The CLI answers with a JSON-RPC error; has `code`, `message`, `data`. |
| `CodexRpcError`           | Base class of the typed JSON-RPC errors below.                        |
| `ParseError`              | A request or response cannot be parsed.                               |
| `InvalidRequestError`     | The CLI rejects the request's shape.                                  |
| `MethodNotFoundError`     | The CLI does not have the method.                                     |
| `InvalidParamsError`      | A method receives invalid parameters.                                 |
| `InternalRpcError`        | The CLI reports an internal failure.                                  |
| `ServerBusyError`         | The server is overloaded.                                             |
| `RetryLimitExceededError` | The server used up its own retries; a `ServerBusyError`.              |

## Example

```python
from openai_codex import Codex

with Codex() as codex:
    thread = codex.thread_start(model="gpt-5.4", config={"model_reasoning_effort": "high"})
    result = thread.run("Say hello in one sentence.")
    print(result.final_response)
```
