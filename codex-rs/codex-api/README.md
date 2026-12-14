# codex-api

Typed clients for the model provider's APIs, built on the transport and retry policy of `codex-client`.

The HTTP clients are created with `new(transport, provider, auth)`: an `HttpTransport`, a `Provider` (base URL, headers, query parameters, retry settings, stream idle timeout) and a `SharedAuthProvider` that supplies the auth headers. The WebSocket clients take no transport: `ResponsesWebsocketClient::new(provider, auth)`, `RealtimeWebsocketClient::new(provider, http_client_factory)`. Refreshing credentials is the caller's job.

| Client | Calls |
| --- | --- |
| `ResponsesClient` | `stream_request(ResponsesApiRequest, ResponsesOptions)` posts to `/responses` and returns a `ResponseStream` of `ResponseEvent`. |
| `ResponsesWebsocketClient` | The same requests over a WebSocket connection. |
| `MemoriesClient` | `summarize_input(&MemorySummarizeInput, extra_headers)` posts to `memories/trace_summarize` and returns `Vec<MemorySummarizeOutput>`. |
| `ModelsClient` | `list_models` |
| `ImagesClient` | `generate`, `edit` |
| `SearchClient` | `search` |
| `RealtimeCallClient`, `RealtimeWebsocketClient` | Realtime calls and their event stream. |

- `ResponsesApiRequest` is the request body: `model`, `input`, `tools`, `parallel_tool_calls`, `reasoning`, `text` and the other fields of the Responses API.
- `ResponsesOptions` holds what goes beside the body: `session_id`, `thread_id`, `session_source`, `extra_headers`, `compression`, `tool_results`, `turn_state`.
- `MemorySummarizeInput` has `model`, `raw_memories` (serialized as `traces`; each `RawMemory` has `id`, `metadata.source_path` and `items`) and an optional `reasoning`.
- The SSE parser also emits the rate-limit snapshots found in the response headers, and `map_api_error` maps an `ApiError` to the protocol's error type.
