# ThreadManager Sample

One-shot binary that starts a thread with `ThreadManager` from `codex-core-api`,
submits one user turn, and prints the turn's notifications as newline-delimited
JSON.

```sh
cargo run -p codex-thread-manager-sample -- "<PROMPT>"
```

Use `--model` to override the configured default model:

```sh
cargo run -p codex-thread-manager-sample -- --model <MODEL> "<PROMPT>"
```

Without a prompt argument, the prompt is read from piped stdin:

```sh
printf '<PROMPT>\n' | cargo run -p codex-thread-manager-sample
```

Authentication comes from the credential storage under `CODEX_HOME`
(`cli_auth_credentials_store`, `mcp_oauth_credentials_store`,
`features.secret_auth_storage`), within the managed requirements for login
methods and workspaces. The other settings are built into the sample.
