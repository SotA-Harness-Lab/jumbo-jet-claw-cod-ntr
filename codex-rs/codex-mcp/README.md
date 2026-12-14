# codex-mcp

This crate manages jjcn's MCP connections, tool calls, and their captured authority.

## Sandbox request metadata

An MCP server advertises the experimental `codex/sandbox-state` capability to
receive sandbox metadata on tool calls. The deprecated capability name
`codex/sandbox-state-meta` opts into the same contract.

jjcn then puts these entries into the request's `_meta` object:

| Key                        | Value                                                                                                        |
| -------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `codex/sandbox-state`      | Opaque policy to pass to `jjcn sandbox --sandbox-state-json`.                                                |
| `codex/sandbox-state-meta` | An identical copy of that policy under the deprecated name.                                                  |
| `codex/sandbox-launcher`   | An object with `codexExecutable`, the absolute path of a verified `jjcn` on the MCP server's host, if known. |

To run a command in the sandbox, invoke the launcher:

```sh
<codexExecutable> sandbox --sandbox-state-json '<STATE_JSON>' -- <COMMAND>...
```

- Pass the state value whole, as one argument, as it was received: do not
  deserialize and rebuild it, or unknown policy fields are lost.
- The launcher is sent only to local stdio servers. It is left out for HTTP
  endpoints (loopback included) and remote executors, and when the path is
  unknown, is not UTF-8 or fails the probe for `--sandbox-state-json`.
- A missing launcher does not permit a PATH search or an unsandboxed run: a
  server that needs one fails, or requires an explicit opt-out from its operator.
- State and launcher describe the call that carried them. Keep both for a
  long-lived subprocess or a cached result, and refuse to reuse either under a
  changed state or launcher.
- Tool arguments supplied by the model are not authority.

The wire types are in [`sandbox_metadata.rs`](src/sandbox_metadata.rs);
[`binding.rs`](src/binding.rs) selects the execution environment.
