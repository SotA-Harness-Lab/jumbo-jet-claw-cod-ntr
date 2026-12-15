# codex-rs

The Cargo workspace of `jjcn`. Build and run from this directory, with the Rust toolchain that
`rust-toolchain.toml` names:

```shell
cargo build --release -p codex-cli --bin jjcn
cargo run --bin jjcn -- "<PROMPT>"
```

What else a build needs, packaging and the `just` recipes are in
[docs/install.md](../docs/install.md).

| Directory        | Crate                 | What it is                                                         |
| ---------------- | --------------------- | ------------------------------------------------------------------ |
| `cli/`           | `codex-cli`           | The `jjcn` binary and its subcommands.                             |
| `tui/`           | `codex-tui`           | The terminal interface.                                            |
| `exec/`          | `codex-exec`          | `jjcn exec`, runs without the interface.                           |
| `core/`          | `codex-core`          | Sessions, turns, tools, sandboxing.                                |
| `claude-compat/` | `codex-claude-compat` | Reading Claude Code's configuration, independent of Codex's types. |
| `app-server/`    | `codex-app-server`    | The JSON-RPC server behind `jjcn app-server`.                      |
| `protocol/`      | `codex-protocol`      | Types shared by the crates above.                                  |
| `config/`        | `codex-config`        | Loading and layering of `config.toml`.                             |

Settings are documented in [docs/config.md](../docs/config.md).
