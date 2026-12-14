# Configuration

The settings of `jjcn` are documented in [docs/config.md](../docs/config.md); MCP servers are
under [MCP servers](../docs/config.md#mcp-servers).

In this workspace, `config.toml` is the `ConfigToml` type of `config/src/config_toml.rs`, the
layers are loaded by [`config/src/loader`](config/src/loader/README.md), and the JSON Schema is
[`core/config.schema.json`](core/src/config/schema.md).
