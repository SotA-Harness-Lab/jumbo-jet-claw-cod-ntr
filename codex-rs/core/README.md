# codex-core

The engine of `ccn`: sessions, turns, tools and sandboxing. The interfaces written in Rust
(`codex-tui`, `codex-exec`, `codex-app-server`) are built on it. How users set up the sandbox is
in [docs/sandbox.md](../../docs/sandbox.md).

## What the host binary must provide

`codex-core` expects helpers from the binary it is linked into; the `codex-arg0` crate implements
them.

- All platforms: act as the `apply_patch` CLI when `arg1` is `--codex-run-as-apply-patch`.
- macOS: `/usr/bin/sandbox-exec` is present.
- Linux: run the Linux sandbox helper when `arg0` is `codex-linux-sandbox`.

## Sandbox

### macOS

Seatbelt enforces the network access and the readable and writable roots of the resolved
`SandboxPolicy`. Under a writable root, `.git` (a directory or a pointer file, and the `gitdir:`
target it names), `.agents`, `.codex` and `.aws` stay read-only. Reading user preferences
(`user-preference-read`) is allowed.

### Linux

Bubblewrap enforces the filesystem restrictions and provides the network namespace for managed
proxy routes. The helper takes `bwrap` from:

1. the first `bwrap` on `PATH` that is outside the current working directory; one too old for
   `--argv0` is still used;
2. otherwise the bundled `codex-resources/bwrap`, with a startup warning.

A startup warning is also shown when bubblewrap cannot create user namespaces. WSL2 works as
Linux. On WSL1, which has no user namespaces, commands that need bubblewrap are refused.

`features.use_legacy_landlock` selects Landlock in place of bubblewrap, except where a managed
proxy route is in use. Landlock is refused when the policy restricts filesystem writes: with full
disk write access it applies the network restrictions only.

## Local MCP OAuth credentials

When the host supplies authentication for MCP servers, set in `config.toml`:

```toml
mcp_oauth_credentials_store = "disabled"
```

Then no local MCP OAuth credential is looked up, and the headers or bearer token supplied for the
server are used. An explicit OAuth login or token save fails with a storage-disabled error.

Deleting a token leaves the local stores untouched, and installing a skill's dependencies skips
the login step. Enterprise MCP servers can still use the signed-in account's grant.

The other values are `"auto"` (the default: the keyring, or a file when there is no keyring),
`"file"` and `"keyring"`.

## Runtime authentication (experimental)

Off by default. To turn it on in `config.toml`:

```toml
[features.runtime_agent_instances]
enabled = true
mode = "dual_header"
```

| `mode`           | What is sent                                             |
| ---------------- | -------------------------------------------------------- |
| `dual_header`    | The actor credential and a fresh agent assertion.        |
| `assertion_only` | Only the assertion; the backend has to support it.       |

`runtime_agent_instances = true` turns it on with `dual_header`. The same table in
`requirements.toml` pins both values, and a `config.toml` that names another mode is rejected.
A failed registration does not fall back to requests with the credential alone.

## Tests

`CODEX_TEST_ENVIRONMENT` selects where the shared integration suite runs its commands: `local`
(the default, the host) or `docker` (Linux, in the container that
`CODEX_TEST_REMOTE_ENV_CONTAINER_NAME` names).

Choose a test's skip macro by what the test depends on:

| Macro                         | Skips when                                                    |
| ----------------------------- | ------------------------------------------------------------- |
| `skip_if_remote!`             | the environment is `docker`                                   |
| `skip_if_no_remote_env!`      | the environment is `local`                                    |
| `skip_if_claude_compat_off!`  | `CCN_CLAUDE_COMPAT=0` turns Claude Code's compatibility off   |
