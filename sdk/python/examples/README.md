# Python SDK Examples

Each example folder contains `sync.py` (`Codex`) and `async.py` (`AsyncCodex`);
`09_async_parity/` has `sync.py` only.

## Run

From `sdk/python`:

```bash
uv sync
source .venv/bin/activate
python examples/01_quickstart_constructor/sync.py
python examples/01_quickstart_constructor/async.py
```

The examples import the SDK from `sdk/python/src`, start the `jjcn` found on
`PATH`, and need a login in `$CODEX_HOME` (`~/.codex`). All but 04, 13, 15 and
16 request the model `gpt-5.4`.

To run them against a build that is not on `PATH`, put its directory first:

```bash
PATH="<JJCN_CHECKOUT>/codex-rs/target/debug:$PATH" python examples/01_quickstart_constructor/sync.py
```

## Index

| Folder                              | Shows                                                                           |
| ----------------------------------- | ------------------------------------------------------------------------------- |
| `01_quickstart_constructor/`        | First run: start a thread, run one turn.                                        |
| `02_turn_run/`                      | Every field of a turn's result.                                                 |
| `03_turn_stream_events/`            | Streaming a turn's events.                                                      |
| `04_models_and_metadata/`           | Server metadata and the models the CLI offers.                                  |
| `05_existing_thread/`               | Resuming a thread by ID.                                                        |
| `06_thread_lifecycle_and_controls/` | List, read, rename, archive, unarchive, resume, fork and compact a thread.      |
| `07_image_and_text/`                | An image data URL with text.                                                    |
| `08_local_image_and_text/`          | A local image file with text.                                                   |
| `09_async_parity/`                  | `turn(...)` followed by `run()` on the handle.                                  |
| `10_error_handling_and_retry/`      | `retry_on_overload` and typed errors.                                           |
| `11_cli_mini_app/`                  | An interactive chat loop that prints token usage.                               |
| `12_turn_params_kitchen_sink/`      | Structured output with `output_schema` and `summary`.                           |
| `13_model_select_and_turn_params/`  | Picking a model and its highest reasoning effort from `models()`; turn options. |
| `14_turn_controls/`                 | `steer()` and `interrupt()`.                                                    |
| `15_login_and_account/`             | Browser login handle, cancellation, and account state.                          |
| `16_external_message/`              | An `ExternalMessage` after the user's task is set.                              |
| `17_structured_output/`             | A final response validated with a Pydantic model, and its original text.        |
