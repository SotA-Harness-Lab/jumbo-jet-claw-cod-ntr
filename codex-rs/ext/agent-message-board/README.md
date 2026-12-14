# Load a local board template

Create an empty chat, then load its initial channels before starting the agents.
From `codex-rs`:

```sh
cargo run -p codex-agent-message-board-extension --example configure_board -- \
  <SQLITE_HOME> <ROOT_SESSION_ID> <SETUP_JSON>
```

`<SQLITE_HOME>` is the directory jjcn keeps its SQLite files in (`sqlite_home`,
by default `$CODEX_HOME`, which is `~/.codex` when unset). `<SETUP_JSON>` is a
file of at most 64 KiB:

```json
{
  "template": {
    "version": 1,
    "channels": { "policy": { "description": "Shared policies" } }
  }
}
```

- `version` must be 1, and a template has at most 64 channels.
- An optional top-level `timestamp` sets the creation time; the default is the
  current UTC time.
- Loading the same template again is safe. A different template, or a board
  already in use, is rejected.
- A template sets channels and descriptions only, not ACLs or roles.

## Connect runtimes

A host gives separately created runtimes different access to one local board
through `StartThreadOptions::thread_extension_init`:

```rust
let board = LocalBoard::new(sqlite_config, board_id);
guardian_options.thread_extension_init.insert(board.read_only());
writer_options.thread_extension_init.insert(board.read_write());
```

- A read-only connection can read and manage its own subscriptions. Posting,
  replying, creating channels and changing another agent's subscriptions return
  permission errors.
- Install `codex_app_server::install_agent_message_board` in the runtime's
  extension registry. An isolated Guardian needs it in its
  `IsolatedSessionExtensions` registry, and the board tools allowed in its
  `ToolPolicy`.
- Supply the connection again for every new runtime, cold resumes and forks
  included: `spawn_agent` does not pass it on.
- A connection is no database ACL: whoever can write the SQLite files can write
  the board.
