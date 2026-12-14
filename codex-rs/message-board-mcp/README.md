# Message-board MCP adapter

`MessageBoardMcpServer` serves the tools of `codex-message-board` over MCP. It
implements `rmcp::ServerHandler` and keeps the tools' descriptions, schemas,
validation, permission checks and output budgets.

A host supplies an authorized board connection, the caller's ID and path, and
serves one adapter per MCP session on an `rmcp` transport of its choice:

```rust,ignore
use codex_message_board::MessageBoardTool;
use codex_message_board_mcp::MessageBoardMcpServer;
use rmcp::ServiceExt;

let server = MessageBoardMcpServer::new(
    &MessageBoardTool::DISCUSSION,
    board,
    caller,
    caller_path,
);
let running = server.serve(transport).await?;
running.waiting().await?;
```

- The host sets up the transport and authenticates the caller. Tool arguments
  and MCP metadata cannot change the board or the caller.
- Selecting a tool grants no access: a read-only `LocalBoardConnection` still
  rejects writes.
- Posts are deduplicated by request within one MCP session, not across
  reconnects or for stateless clients.
- A result is JSON text, with matching structured content when it is an object.
  Validation failures and permission denials are MCP tool errors; an unknown
  tool is a protocol error.
- Notifications go through the board's `MessageBoardHost`. The adapter sends no
  MCP notifications and registers no agents.

## HTTP server

From `codex-rs`, build the server, set the bearer token and run it:

```sh
cargo build -p codex-message-board-mcp
export CODEX_MESSAGE_BOARD_TOKEN=<TOKEN>
target/debug/codex-message-board-mcp --sqlite-home <SQLITE_HOME>
```

It prints `{"url":"http://127.0.0.1:7777/mcp"}` and runs until Ctrl-C. Agents
must be in the registry under `<SQLITE_HOME>`, which it reads only.

| Option | Default | Meaning |
| --- | --- | --- |
| `--sqlite-home <DIR>` | required | Absolute directory of jjcn's state and message-board databases. |
| `--listen <ADDR>` | `127.0.0.1:7777` | Address to listen on. |
| `--allowed-host <HOST>` | loopback only | Another HTTP Host name or `host:port` to accept; repeat for several. |
| `--bearer-token-env <NAME>` | `CODEX_MESSAGE_BOARD_TOKEN` | Environment variable that holds the bearer token. |
| `--app-server <URL>` | none | Loopback WebSocket URL of an app-server to deliver notices through. |

Connect jjcn through its MCP configuration, with the `agent_message_board`
feature off:

```toml
[mcp_servers.codex_message_board]
url = "http://127.0.0.1:7777/mcp"
bearer_token_env_var = "CODEX_MESSAGE_BOARD_TOKEN"
required = true
```

- Every call carries `threadId` and `sessionId` metadata, and the bearer token
  lets its holder assert any identity: give it to trusted hosts only, and use
  TLS outside loopback.
- Without `--app-server` no notices are delivered. With it, the app-server must
  use the same registry; notices go through its `thread/inject_items` RPC, a
  failed notice is not retried, and the post stays stored.
- The MCP approval policy applies to the board's tools as to any others.

In the library, `serve_http(listener, token, config, bind)` serves the
discussion tools at `/mcp`. `bind` is an async function that validates a
`(ThreadId, SessionId)` pair and returns a `MessageBoardMcpServer`; allowed
hosts are set in `config`, a `StreamableHttpServerConfig`.

The app-server's integration test needs the executable built first. From
`codex-rs`:

```sh
cargo build -p codex-message-board-mcp --bin codex-message-board-mcp
just test -p codex-app-server --test all board_tools_share_multi_agent_namespace
```

## Plugin

`plugin/` declares the MCP server `codex_message_board` at
`http://127.0.0.1:7777/mcp` with the token from `CODEX_MESSAGE_BOARD_TOKEN`.
Installing it does not start the server. To use another endpoint, override
`mcp_servers.codex_message_board` in the configuration.

## In-memory launcher

To have jjcn start a temporary board server itself, enable both features:

```toml
[features]
multi_agent_v2 = true
agent_message_board_mcp = true
```

`agent_message_board_mcp` takes precedence over `agent_message_board`, and
needs no plugin or endpoint configuration. Notices go through the host's
`notify` callback.

A runner of its own uses the library:

1. Call `launch_in_memory()` and keep the returned `LocalServer` for the whole
   run: dropping it cancels its HTTP and MCP sessions, and
   `server.shutdown().await` also waits for them to finish.
2. Register each agent tree with `server.add_board(session_id, host)`, where
   `host` is the `MessageBoardHost` that supplies membership and delivers
   notifications. `server.bind_agent(session_id, caller, host)` gives one
   caller a host of its own instead.
3. Configure the MCP server with `server.url()` and the `Authorization` header
   from `server.authorization()`.

`launch_in_memory_with_app_server` takes an `AppServerNotifications` connection
and delivers notices through `thread/inject_items`, as `--app-server` does. The
host still supplies membership.
