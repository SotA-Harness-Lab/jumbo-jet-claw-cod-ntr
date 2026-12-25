# OpenAI Codex Python SDK

Build Python applications that start threads, run turns, stream progress,
and control workspace access. The SDK starts `jjcn app-server` and talks to it
over stdio.

## Install

The SDK is installed from this repository; it is on no package index.

```bash
pip install <JJCN_CHECKOUT>/sdk/python
```

Requires Python 3.10 or newer, and `jjcn` on `PATH`.

## Quickstart

```python
from openai_codex import Codex

with Codex() as codex:
    thread = codex.thread_start()
    result = thread.run("Explain this repository in three bullets.")
    print(result.final_response)
```

To start a `jjcn` that is not on `PATH`, pass its path:

```python
from openai_codex import Codex, CodexConfig

with Codex(CodexConfig(codex_bin="<JJCN_BINARY>")) as codex:
    ...
```

`<JJCN_BINARY>` is `codex-rs/target/debug/jjcn` after
`cargo build -p codex-cli --bin jjcn`.

## Structured output

Pass a Pydantic model class to `thread.run()` to request a JSON response and
validate it locally. The original reply stays available as `final_response`.

```python
from pydantic import BaseModel

from openai_codex import Codex, Sandbox


class Review(BaseModel):
    summary: str
    issues: list[str]


with Codex() as codex:
    thread = codex.thread_start(sandbox=Sandbox.read_only)
    result = thread.run("Review the current diff.", output_type=Review)
    print(result.parsed.issues)
```

See [structured output](https://github.com/openai/codex/blob/main/sdk/python/docs/api-reference.md#structured-output)
for supported models and error handling.

## Authentication

The login stored in `$CODEX_HOME` (`~/.codex`) is reused. To log in from code:

```python
login = codex.login_chatgpt()
print(login.auth_url)
print(login.wait().success)
```

`codex.login_chatgpt_device_code()` and `codex.login_api_key("<API_KEY>")` are
the other two ways.

## Documentation

- [Getting started](docs/getting-started.md)
- [API reference](docs/api-reference.md)
- [FAQ](docs/faq.md)
- [Examples](examples/README.md)

License: [Apache License 2.0](../../LICENSE).
