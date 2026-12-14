# codex-protocol

The types shared between `codex-core` and its clients. `src/protocol.rs` holds the submissions and
events (`Op`, `EventMsg`) that `codex-tui` and `codex-exec` exchange with the core. On the items,
permissions and model types `codex-app-server-protocol` builds the `jjcn app-server` API. See
[docs/protocol_v1.md](../docs/protocol_v1.md).

Keep dependencies few and logic out of this crate: behaviour for these types goes into an
`Ext`-style trait in the crate that needs it.
