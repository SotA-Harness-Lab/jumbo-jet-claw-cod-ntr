# Rollout Trace

Rollout tracing records what happened during a session into a local bundle, which is then reduced
into a graph a debugger or viewer can inspect: which request produced a tool call, which code cell
issued a nested call, which tool call spawned or messaged a child thread.

> **Privacy:** a trace is written only when `CODEX_ROLLOUT_TRACE_ROOT` is set, and only to that
> directory: nothing is uploaded. A bundle holds prompts, responses, tool inputs and outputs,
> terminal output and paths, so treat it as sensitive.

## Record and reduce

```bash
CODEX_ROLLOUT_TRACE_ROOT=<TRACE_ROOT> ccn --no-daemon
ccn debug trace-reduce <TRACE_BUNDLE>
```

The first command writes one bundle per root session, `<TRACE_ROOT>/trace-<TRACE_ID>-<THREAD_ID>`;
threads the session spawns share their root's bundle. `--no-daemon` keeps the session out of the
background server, which does not see the variable.

The second writes `<TRACE_BUNDLE>/state.json`, or the file given with `-o <FILE>`. A bundle still
being written can be reduced too.

**Reduce a bundle with the executable that recorded it.** The event log and payload formats are
private to one build: the same release or schema version does not make another binary compatible.

With tracing on, a thread starts or resumes only if its recorder starts. A write failure later
stops the recording and leaves a partial bundle that still reduces.

## Bundle layout

| File | Content |
| --- | --- |
| `manifest.json` | The bundle's identity: `trace_id`, `rollout_id`, `root_thread_id`. |
| `trace.jsonl` | Raw events in the order of their `seq`. |
| `payloads/*.zst` | Requests, responses, tool inputs and results, terminal output, snapshots. |
| `state.json` | The reduced trace, written by `ccn debug trace-reduce`. |

`trace_id` names the bundle, `rollout_id` the session it observed.

## Limits

Set in `config.toml`, in bytes:

```toml
[rollout_trace]
max_payload_bytes = 67108864  # default: 64 MiB for one body or separated value
max_bytes = 268435456         # default: 256 MiB for one bundle
```

`max_bytes` covers the manifest, the event log and the compressed payloads, not `state.json`. A
payload over its limit is cut and recorded with its original and retained lengths. When not even
an event fits, the log ends at the last complete event.

## Reading a reduced trace

Viewers read `state.json`, and `manifest.json` to find a bundle, for example by `root_thread_id`.
Within the recording binary, `codex_rollout_trace::replay_bundle` returns the same graph in
memory. Every change to the schema of `state.json` raises `REDUCED_TRACE_SCHEMA_VERSION`; breaking
changes are allowed.

| In `state.json` | Meaning |
| --- | --- |
| `threads`, `codex_turns` | The session's threads and their turns. |
| `conversation_items` | What the model saw, taken from requests and responses. |
| `inference_calls`, `tool_calls`, `code_cells`, `terminal_sessions`, `terminal_operations`, `compactions`, `compaction_requests` | What the runtime did. |
| `interaction_edges` | Flow between objects: spawn, task, message, result, close. |
| `raw_payloads` | References to the recorded evidence. |
| `recording_status` | `unclosed` for a live or interrupted bundle, `complete`, or `closed_with_partial_payloads` when a payload was not captured in full. |

For an inference call, `raw_request_payload_id` is the outgoing HTTP body or WebSocket message,
and `prepared_prompt_payload_id` the input before formatting: base instructions, history, tools
and output settings.

`PayloadReader::read` returns a payload's original bytes or reports an incomplete capture;
`read_prefix` returns what was kept of a cut one.

A runtime payload is evidence of what ran, not of what the model saw. A code-mode nested tool call,
for example, has JSON input and output of its own, while the model saw only the surrounding `exec`
call and its output.

## Changing the crate

The runtime only observes: it writes ordered raw events and payloads, and builds no graph. The
reducer interprets them afterwards and holds to these rules:

- raw events are replayed in `seq` order, and a payload is readable before an event refers to it;
- reduced object IDs are stable within one replay;
- a runtime event may wait until its model-visible source or target has been observed;
- conversation items come from model-facing payloads, never from runtime output.

```mermaid
flowchart LR
    Runtime["codex-core\nthreads, inference, tools,\ncode mode, terminals, agents"]
    Context["ThreadTraceContext\nrecords nothing when disabled"]
    Writer["TraceWriter"]
    Bundle["bundle\nmanifest.json, trace.jsonl, payloads/*.zst"]
    Reducer["replay_bundle"]
    State["state.json"]

    Runtime --> Context --> Writer --> Bundle --> Reducer --> State
```
