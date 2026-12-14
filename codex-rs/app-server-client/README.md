# codex-app-server-client

The client side of the app server for jjcn's own programs (`codex-tui`,
`codex-exec`, `codex-acp`, `codex-cli`): one enum, `AppServerClient`, over
three ways of reaching a server.

| Variant | Server |
| --- | --- |
| `InProcess(InProcessAppServerClient)` | A `codex-app-server` runtime started inside the calling process. |
| `Remote(RemoteAppServerClient)` | A running server, over a WebSocket or a Unix socket (`RemoteAppServerEndpoint`). |
| `Cloud(CloudClient)` | A cloud thread. |

## In-process client

```rust
let mut client = InProcessAppServerClient::start(args).await?; // InProcessClientStartArgs
let response: ThreadStartResponse = client.request_typed(request).await?;
while let Some(event) = client.next_event().await { /* ... */ }
client.shutdown().await?;
```

- `start` returns after the `initialize` handshake.
- Threads record the arguments' `session_source`.
- `request` returns the JSON-RPC result; `request_typed` decodes it.
- `next_event` yields `InProcessServerEvent`: `ServerRequest`,
  `ServerNotification`, or `Lagged { skipped }` when events were dropped.
- Answer a server request with `resolve_server_request` or
  `reject_server_request`.
- `request_handle` returns a handle that sends requests from other tasks.

## Limits

- The command queue and the runtime's channels hold `channel_capacity`
  messages (`DEFAULT_IN_PROCESS_CHANNEL_CAPACITY`, 128).
- The queue behind `next_event` is unbounded and keeps notifications in order.
- `shutdown` waits up to 25 seconds for the runtime and 25 more for the worker
  task, then aborts the task.

## Remote client

`RemoteAppServerClient::connect(args)` takes `RemoteAppServerConnectArgs`,
which name the endpoint.
