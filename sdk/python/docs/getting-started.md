# Getting Started

## 1. Install

```bash
pip install <JJCN_CHECKOUT>/sdk/python
```

Requires Python 3.10 or newer. To work inside the checkout instead, let uv
create `sdk/python/.venv` with the Python named in `.python-version`:

```bash
cd <JJCN_CHECKOUT>/sdk/python
uv sync
source .venv/bin/activate
```

## 2. Start The CLI

`Codex()` starts the `jjcn` found on `PATH`:

```python
from openai_codex import Codex

with Codex() as codex:
    print(codex.metadata.serverInfo)
```

To start a `jjcn` that is not on `PATH`, pass its path:

```python
from openai_codex import Codex, CodexConfig

config = CodexConfig(codex_bin="<JJCN_BINARY>")
with Codex(config) as codex:
    print(codex.metadata.serverInfo)
```

`<JJCN_BINARY>` is `codex-rs/target/debug/jjcn` after
`cargo build -p codex-cli --bin jjcn`.

## 3. Authenticate When Needed

The login stored in `$CODEX_HOME` (`~/.codex`) is reused. For ChatGPT browser
login:

```python
login = codex.login_chatgpt()
print(login.auth_url)
print(login.wait().success)
```

For device-code login:

```python
login = codex.login_chatgpt_device_code()
print(login.verification_url, login.user_code)
print(login.wait().success)
```

For API-key login:

```python
codex.login_api_key("<API_KEY>")
print(codex.account().account)
```

## 4. Run A Turn

```python
from openai_codex import Codex, Sandbox

with Codex() as codex:
    thread = codex.thread_start(sandbox=Sandbox.workspace_write)
    result = thread.run("Say hello in one sentence.")

    print("Thread:", thread.id)
    print("Text:", result.final_response)
    print("Items:", len(result.items))
```

`Thread.run(...)` waits for the turn to complete and returns a `TurnResult`; it
raises `RuntimeError` when the turn fails. `Thread.turn(...)` returns a
`TurnHandle` for streaming, steering, or interrupting the turn instead.

Content from another agent, tool, or application is passed as an
[`ExternalMessage`](api-reference.md#externalmessage), never as a plain string,
which counts as user input.

## 5. Choose Sandbox Access

```python
thread = codex.thread_start(sandbox=Sandbox.workspace_write)
thread.run("Make the requested changes.")
review = thread.run("Review the diff only.", sandbox=Sandbox.read_only)
```

| Preset                    | Access                                                                |
| ------------------------- | --------------------------------------------------------------------- |
| `Sandbox.read_only`       | Read files, no writes.                                                |
| `Sandbox.workspace_write` | Read files; write inside the workspace and configured writable roots. |
| `Sandbox.full_access`     | No filesystem restrictions.                                           |

Without `sandbox=`, the CLI's configured default applies. A sandbox passed to a
turn also applies to the thread's later turns.

## 6. Continue A Thread

Each `run(...)` on the same thread continues its conversation:

```python
thread = codex.thread_start()
thread.run("Summarize Rust ownership in two bullets.")
result = thread.run("Now explain it to a Python developer.")
```

To resume a stored thread later:

```python
thread = codex.thread_resume("<THREAD_ID>")
print(thread.run("Continue where we left off.").final_response)
```

## 7. Use The Async Client

```python
import asyncio

from openai_codex import AsyncCodex, Sandbox


async def main() -> None:
    async with AsyncCodex() as codex:
        thread = await codex.thread_start(sandbox=Sandbox.workspace_write)
        result = await thread.run("Say hello in one sentence.")
        print(result.final_response)


asyncio.run(main())
```

## Next Stops

- [API reference](api-reference.md)
- [FAQ](faq.md)
- [Runnable examples](../examples/README.md)
