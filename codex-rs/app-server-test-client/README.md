# App Server Test Client

A command-line client for exercising `jjcn app-server` by hand.

## Quickstart

Run from `<reporoot>/codex-rs`.

```bash
# 1) Build the debug binary
cargo build -p codex-cli --bin jjcn

# 2) Start a websocket app-server in the background
cargo run -p codex-app-server-test-client -- \
  --codex-bin ./target/debug/jjcn \
  serve --listen ws://127.0.0.1:4222 --kill

# 3) Call it
cargo run -p codex-app-server-test-client -- model-list
```

`serve` writes the server's log to
`/tmp/codex-app-server-test-client/app-server.log`; `--kill` first kills any
process listening on the same port.

## Options

| Option | Effect |
| --- | --- |
| `--codex-bin <PATH>` (`CODEX_BIN`) | Spawn `<PATH> app-server` as a child and talk to it over stdio. `serve` without it starts the `codex` on `PATH`. |
| `--url <URL>` (`CODEX_APP_SERVER_URL`) | Connect to a running websocket server. Without either option: `ws://127.0.0.1:4222`. |
| `-c`, `--config <key=value>` | Passed on to the spawned CLI. Repeatable. |
| `--dynamic-tools <JSON-or-@FILE>` | Dynamic tool specs for `send-message-v2` (which then needs `--experimental-api`), `send-follow-up-v2` and the approval commands. |

## Commands

| Command | Does |
| --- | --- |
| `serve [--listen <URL>] [--kill]` | Starts `jjcn app-server` on a websocket in the background. |
| `send-message <MESSAGE>`, `send-message-v2 [--experimental-api] <MESSAGE>` | Sends one user message and streams the turn. |
| `send-follow-up-v2 <FIRST> <FOLLOW_UP>` | Sends two turns in one thread. |
| `resume-message-v2 <THREAD_ID> <MESSAGE>` | Resumes a thread, then sends a message. |
| `thread-resume <THREAD_ID>` | Resumes a thread and prints its events until interrupted. |
| `watch` | Initializes a connection and prints every inbound message until interrupted. |
| `thread-list [--limit <N>]` | Lists stored threads (20 by default). |
| `model-list` | Lists models. |
| `get-account-rate-limits` | Reads the account's rate limits. |
| `trigger-cmd-approval [<PROMPT>]`, `trigger-patch-approval [<PROMPT>]`, `no-trigger-cmd-approval` | Start a turn that should, or should not, ask for an approval. |
| `thread-increment-elicitation <THREAD_ID>`, `thread-decrement-elicitation <THREAD_ID>` | Change the thread's out-of-band elicitation counter. |
| `live-elicitation-timeout-pause` | Checks that a paused elicitation keeps a 10 s command timeout from killing a 15 s script. Needs a POSIX shell. |
| `test-login [--device-code]` | Runs a ChatGPT login. |
| `test-login --amazon-bedrock --api-key <BEDROCK_API_KEY> --region <REGION>` | Logs in with an Amazon Bedrock API key. |
| `test-logout` | Sends `account/logout` and waits for `account/updated`. |

When a turn asks a question (`item/tool/requestUserInput`), type an option's
number, or `o` for a free-form answer where offered.

## Login and logout

Login replaces the primary credential, and the Bedrock login also sets
`model_provider = "amazon-bedrock"`; logout removes the credential. Test them
in a `CODEX_HOME` of their own:

```bash
export CODEX_HOME="$(mktemp -d)"
printf 'cli_auth_credentials_store = "file"\n' > "$CODEX_HOME/config.toml"

cargo run -p codex-app-server-test-client -- \
  --codex-bin ./target/debug/jjcn \
  test-login --amazon-bedrock --api-key "<BEDROCK_API_KEY>" --region <REGION>
```

The client prints `<redacted>` for `apiKey` in its request log.

## Rejoining a thread during a turn

```bash
cargo run -p codex-app-server-test-client -- send-message-v2 "seed thread for rejoin test"
cargo run -p codex-app-server-test-client -- thread-list --limit 5

# Terminal A
cargo run -p codex-app-server-test-client -- \
  resume-message-v2 <THREAD_ID> "respond with thorough docs on the rust core"

# Terminal B, while A is still streaming
cargo run -p codex-app-server-test-client -- thread-resume <THREAD_ID>
```
