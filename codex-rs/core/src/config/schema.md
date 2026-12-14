# Config JSON Schema

`codex-rs/core/config.schema.json` is the JSON Schema of `config.toml`, generated from the
`ConfigToml` type and committed for editor integration.

After changing a field of `ConfigToml` or of a type nested in it, regenerate the schema:

```
just write-config-schema
```
