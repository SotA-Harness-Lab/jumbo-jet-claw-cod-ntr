# codex-exec-server

`codex-exec-server` is the library behind `jjcn exec-server` and the standalone
`codex-exec-server` executable: a JSON-RPC server that starts and controls
subprocesses (through `codex-utils-pty`) and serves filesystem requests.

This crate holds the transport, the handlers and the Rust client
(`ExecServerClient`); the message types are in `codex-exec-server-protocol`, and
`codex-exec-server-cli` holds the startup the two executables share. Build the
standalone one with:

```sh
cargo build -p codex-exec-server-cli --bin codex-exec-server
```

Packages place it in `bin/` beside the entrypoint, with platform sandbox
resources in `codex-resources/`.

## Running

```sh
jjcn exec-server [--listen <URL>]
jjcn exec-server --remote <URL> --environment-id <ID> [--name <NAME>]
jjcn exec-server forward --connect ws://<HOST>:<PORT> --remote <URL> --environment-id <ID>
```

`codex-exec-server` takes the same arguments and `-c` config overrides.

| Option | Meaning |
| --- | --- |
| `--listen <URL>` | `ws://IP:PORT` (default `ws://127.0.0.1:0`), `stdio`, `stdio://` or `stdio-mux`. With `--remote`: only `ws://IP:PORT`, Noise transport, no `forward`. |
| `--concurrent-requests <COUNT>` | Requests processed at once on a connection (default `32`). |
| `--strict-config` | Fail on fields of `config.toml` that are not recognized. |
| `--remote <URL>` | Register as a remote environment at this registry; needs `--environment-id <ID>`. |
| `--name <NAME>` | Human-readable environment name. |
| `--remote-transport noise\|direct` | Default `noise`; `direct` needs `--aws-sigv4` and cannot be used with `forward`. |
| `--use-agent-identity-auth` | Register with the Agent Identity JWT in `CODEX_ACCESS_TOKEN`. |
| `--registration-bearer-stdin` | Read one newline-terminated registration bearer from stdin; the registry URL must be HTTPS or HTTP loopback. |
| `--executor-credential-stdin` | Read rotating executor credentials from stdin; exit when the pipe closes. |
| `--chatgpt-token-stdin` | Read a ChatGPT access token from stdin; HTTPS registry only, not with `forward`. `--chatgpt-account-id <ID>` must match the token's account claim when it has one. |
| `--aws-sigv4` | Sign Direct registration and the WebSocket handshake with SigV4. `--aws-profile <PROFILE>` and `--aws-region <REGION>` default to the AWS SDK's chains, `--aws-service <SERVICE>` to `execute-api`. |
| `--exit-on-stdin-close` | Exit when the parent's stdin pipe closes (`CODEX_EXEC_SERVER_EXIT_ON_STDIN_CLOSE`). |
| `--linux-sandbox-pid-namespace isolate\|inherit` | Default `isolate`. `inherit` lets commands signal other processes of the same user. |
| `--linux-sandbox-transparent-tcp`, `--tcp-upstream-proxy <HOST:PORT>` | See [Transparent TCP](#transparent-tcp). |
| `--proxy-private-ips-via-upstream` | See [Upstream proxy](#upstream-proxy). |

## Authentication

A WebSocket listener is unauthenticated unless started with `--ws-auth`:

| Option | Meaning |
| --- | --- |
| `--ws-auth capability-token` | With `--ws-token-file <PATH>` or `--ws-token-sha256 <HEX>`. |
| `--ws-auth signed-bearer-token` | With `--ws-shared-secret-file <PATH>`; optional `--ws-issuer <ISSUER>`, `--ws-audience <AUDIENCE>`, `--ws-max-clock-skew-seconds <SECONDS>`. |

Clients send `Authorization: Bearer <TOKEN>` on each connection. The token is
checked when the connection is made, so put remote access behind TLS. These
flags cannot be combined with `--remote` or `forward`.

App-server clients give the token as `environment/add.authBearerToken`, or as
`auth_bearer_token` in a URL entry of `environments.toml`. A token is sent only
to `wss://` or a loopback destination, and is reused on reconnect without
refresh.

## Remote mode

`--remote` registers the exec-server with the environment registry, then
connects to the rendezvous WebSocket the registry returns. Registration uses,
in this order of precedence: `--executor-credential-stdin`,
`--chatgpt-token-stdin`, `--aws-sigv4`, `--registration-bearer-stdin`, and
otherwise the sign-in state of `jjcn login`, `CODEX_API_KEY` (sent as a bearer
token) or `--use-agent-identity-auth`.

`forward` registers the same way, but opens one WebSocket connection to the
destination exec-server for each harness stream and passes message payloads
through unchanged. The destination owns sessions and processes; when either
side disconnects, the other is closed and the stream is reset. The forwarder
replays nothing.

With `--remote-transport direct` (AWS-hosted registries) the executor registers
`direct_jsonrpc_v1` at `/cloud/environment/<ENVIRONMENT_ID>/direct/register` and
carries plain JSON-RPC over the signed WebSocket:

```sh
jjcn exec-server \
  --remote <URL> \
  --environment-id <ID> \
  --remote-transport direct \
  --aws-sigv4 \
  --aws-profile <PROFILE> \
  --aws-region <REGION> \
  --aws-service <SERVICE>
```

A Direct registration URL must stay usable across disconnects: the executor
registers again only when the handshake returns `409`. On `408`, `429` and
`5xx` it retries with backoff on the same registration; any other `4xx` stops
it. A failed registration is returned as an error and not retried.

Wire framing:

- local and Direct WebSocket: one JSON-RPC message per WebSocket message
- Noise WebSocket: binary protobuf relay frames carrying encrypted payloads

## Relay message format

In remote mode, the harness and environment communicate through rendezvous using
`codex.exec_server.relay.v1.RelayMessageFrame`; the checked-in schema is in
`src/proto/codex.exec_server.relay.v1.proto`. The relay frame carries stream
identity plus endpoint-owned reliability metadata:

```text
version
stream_id
traceparent       // optional W3C parent on the first frame of a traced request
tracestate        // optional W3C vendor state paired with traceparent
body              // handshake | data | ack_frame | resume | reset | heartbeat
ack               // highest contiguous peer segment seq received
ack_bits          // bitset for peer segment seqs after ack
seq               // data only: segment sequence number
segment_index     // data only: 0-based index within message
segment_count     // data only: number of segments in message
payload           // handshake bytes or encrypted data record
next_seq          // resume only: next sender seq
reason            // reset only: reset reason
```

`stream_id` identifies one virtual harness/environment JSON-RPC session on the
environment websocket. The harness generates a UUIDv4 `stream_id`; the environment
demuxes frames by `stream_id` and runs an independent `ConnectionProcessor` per
stream.

Use segment-level sequence numbers for reliability:

```text
seq = 0, 1, 2, 3, ...
```

Use contiguous segment sequence ranges to identify and stitch a segmented
application message:

```text
message_start_seq = seq - segment_index
segment_index = 0
segment_count = 1
```

`message_start_seq` is derived by the receiver, not sent on the wire. For
unsplit messages, `message_start_seq == seq`, `segment_index == 0`, and
`segment_count == 1`.

Use cumulative `ack` plus fixed-size `ack_bits` instead of variable ack ranges:

```text
ack = highest contiguous received segment seq
bit i in ack_bits acknowledges seq = ack + 1 + i
```

Send `ack` and `ack_bits` redundantly on every outbound frame. Acks are not
themselves acked. Acks, retries, duplicate suppression, segmentation, and
reassembly are endpoint responsibilities; rendezvous only routes relay frames
by `stream_id`.

## Lifecycle

Each connection follows this sequence:

1. Send `initialize`.
2. Wait for the `initialize` response.
3. Send `initialized`.
4. Call process or filesystem RPCs.

Filesystem mutations on the same connection run in arrival order, including
`fs/open` in `replace` mode and individual `fs/writeBlock` requests. Reads and
`fs/close` can still run concurrently. Wait for a write to finish before reading
back its contents.

If the server receives any notification other than `initialized`, it replies
with an error using request id `-1`.

If the connection closes, the session and its processes are kept for 80 seconds.
To take it up again, send its id as `resumeSessionId` in `initialize`; otherwise
its processes are terminated. `process/read` returns the output missed meanwhile.

## Command metadata

`process/start` takes an optional `metadata` object. Its `threadId` reaches the
child's environment as `CODEX_THREAD_ID` and its `toolCallId` as
`CODEX_TOOL_CALL_ID`, overriding inherited values, policy settings and shell
snapshots. When `metadata` is present, a field it omits is unset; without
`metadata` the call ID is unset. A call ID containing NUL is omitted.

The labels are for correlation, not authorization: the command and its
descendants can change or remove them.

## API

### `initialize`

Initial handshake request.

Request params:

```json
{
  "clientName": "my-client"
}
```

Response:

```json
{
  "sessionId": "00000000-0000-4000-8000-000000000001",
  "environmentInfo": {
    "shell": { "name": "bash", "path": "/bin/bash" },
    "executorVersion": "1.2.3-alpha.4",
    "providerId": "sha256:fb4f62da3e84f6864dcec8ede7bc66f1c96ecaeaf55f8a786b85df994057c8ac",
    "cwd": "file:///workspace"
  }
}
```

`environmentInfo` contains the same executor metadata returned by
`environment/info`, so clients can use it without a second request.

`executorVersion` is the executor's package release version, or `0.0.0` when
unknown. The optional `providerId` is `codex_build_info::build_id(commit, target)`:
an opaque key for the build configuration, not for the executable's bytes.

### `initialized`

Handshake acknowledgement notification sent by the client after a successful
`initialize` response.

Params are ignored.

### `plugin/reconcile`

Executors registered with `--remote` using local ChatGPT auth advertise
`environmentInfo.capabilities.pluginReconcile` when plugins are enabled, required
managed configuration is loaded, and Plugin Service authentication is configured.
Reconciliation uses account settings and ignores the launch directory's project config.
Startup and DiscoveryV2 do not fetch plugins.

The RPC accepts no credentials. Inventory and signing-key requests use
the configured residency requirement and registration account. On managed CaaS
containers, the proxy can supply credentials for the local placeholder.
By default, Plugin Service receives the ChatGPT bearer and account ID.
When runtime authentication applies, `dual_header` adds a signed assertion and
`assertion_only` replaces the bearer with the assertion. A failed assertion
never falls back to the bearer. Bundle downloads omit these credentials.

Both outbound and inbound Noise connections use the registration account.
Restart and register again after switching accounts.
Standalone stdio and WebSocket listeners and other registration credentials
do not expose this RPC. Forwarding delegates to the destination server.

An executor registration serializes reconciliation across its connections.
App-server coordinates its remote writers independently. Both stage a complete
plugin directory with its receipt, move the old entry aside, and publish only
if the destination is still absent. Cleanup touches only the detached entry.
A reader can briefly miss a plugin. A crash during replacement can leave it
missing until a later successful reconcile. Concurrent updates can leave an
older version active. Older clients that prune live versions can still race.

Send `{}`. The executor reads the full installed inventory for the account and
product. An explicit `release.requires_executor: false` leaves cached files
untouched. If the flag is true or omitted, the shared reconciler reuses a
matching remote ID and version or downloads and verifies the bundle. Release
metadata can omit an implicit `.mcp.json`.

Both servers assume local and image-baked plugins have distinct `name@marketplace`
IDs from remote plugins. For an eligible release with a matching ID and no
receipt, they write the receipt if the version matches and download the bundle
if it differs. In remote marketplaces, both servers prune unlisted bundles with
valid or malformed receipts and preserve unlisted bundles without receipts.
Config and hook trust are left alone.
The result is `{ "changed": true, "failedRemotePluginIds": [] }`. A listing
error fails the RPC before changing installed bundles. Bundle failures are reported by ID.
For the same marketplace and plugin name, the last successfully prepared
executor bundle in service order wins. A required bundle with a malformed
receipt is reinstalled even if the version matches.

On explicit refresh, invalidate DiscoveryV2 after `Environment::reconcile_plugins()`
even if it returns `changed: false`.
Discovery continues while inventory and bundles are downloaded and staged.
It waits across sessions while the executor commits cache changes. Use concurrent
request dispatch for unrelated work on the same connection during reconciliation.

### `process/start`

Starts a new managed process.

Request params:

```json
{
  "processId": "proc-1",
  "argv": ["bash", "-lc", "printf 'hello\\n'"],
  "cwd": "file:///absolute/working/directory",
  "env": {
    "PATH": "/usr/bin:/bin"
  },
  "tty": true,
  "pipeStdin": false,
  "arg0": null
}
```

Field definitions:

- `processId`: caller-chosen stable id for this process within the connection.
- `argv`: command vector. It must be non-empty.
- `cwd`: `file:` URI for the child process working directory.
- `env`: environment variables passed to the child process.
- `tty`: when `true`, spawn a PTY-backed interactive process.
- `pipeStdin`: when `true`, keep non-PTY stdin writable via `process/write`.
- `arg0`: optional argv0 override forwarded to `codex-utils-pty`.
- Optional: `metadata` ([Command metadata](#command-metadata)), `envPolicy`,
  `shellSnapshot`, `sandbox`, `enforceManagedNetwork`, `managedNetwork`,
  `networkProxy`.

Response:

```json
{
  "processId": "proc-1"
}
```

Behavior notes:

- Reusing an existing `processId` is rejected.
- PTY-backed processes accept later writes through `process/write`.
- Non-PTY processes reject writes unless `pipeStdin` is `true`.
- Output is streamed asynchronously via `process/output`.
- Exit is reported asynchronously via `process/exited`.

### `process/read`

Reads buffered output and terminal state for a managed process.

Request params:

```json
{
  "processId": "proc-1",
  "afterSeq": null,
  "maxBytes": 65536,
  "waitMs": 1000
}
```

Field definitions:

- `processId`: managed process id returned by `process/start`.
- `afterSeq`: optional sequence number cursor; when present, only newer chunks
  are returned.
- `maxBytes`: optional response byte budget.
- `waitMs`: optional long-poll timeout in milliseconds.

Response:

```json
{
  "chunks": [],
  "nextSeq": 1,
  "exited": false,
  "exitCode": null,
  "closed": false,
  "failure": null,
  "sandboxDenied": false
}
```

### `process/write`

Writes raw bytes to a running process stdin.

Request params:

```json
{
  "processId": "proc-1",
  "chunk": "aGVsbG8K",
  "writeId": "write-1"
}
```

`chunk` is base64-encoded raw bytes. In the example above it is `hello\n`.
`writeId` is a non-empty id the caller chooses: a write repeated with an id
already accepted (the last 4096 are kept for each process) is not written again.

Response:

```json
{
  "status": "accepted"
}
```

`status` is one of:

- `accepted`
- `unknownProcess`
- `starting`: the process has not finished starting
- `stdinClosed`: a non-PTY process started without `pipeStdin`

On one connection, writes to the same process run in arrival order, even with
concurrent dispatch.

### `process/signal`

Sends a signal to a managed process. `signal` is `interrupt`.

```json
{
  "processId": "proc-1",
  "signal": "interrupt"
}
```

The response is `{}`.

### `process/terminate`

Terminates a running managed process immediately by default. On Unix, set
`graceful` to `true` to send the process group `SIGTERM` and give it 50 ms to
clean up before sending `SIGKILL`. The server can handle other requests during
that wait, even with sequential dispatch. It replies after the final kill
attempt.

Request params:

```json
{
  "processId": "proc-1"
}
```

Response:

```json
{
  "running": true
}
```

If the process is unknown or has exited, the server responds with:

```json
{
  "running": false
}
```

## Notifications

### `process/output`

Streaming output chunk from a running process.

Params:

```json
{
  "processId": "proc-1",
  "seq": 1,
  "stream": "stdout",
  "chunk": "aGVsbG8K"
}
```

Fields:

- `processId`: process identifier
- `seq`: per-process output sequence number
- `stream`: `"stdout"`, `"stderr"`, or `"pty"`
- `chunk`: base64-encoded output bytes

### `process/exited`

Final process exit notification.

Params:

```json
{
  "processId": "proc-1",
  "seq": 2,
  "exitCode": 0,
  "sandboxDenied": false
}
```

`sandboxDenied` is optional; when it is absent, `process/read` returns it.

### `process/closed`

Notification emitted after process output is closed and the process handle is
removed.

Params:

```json
{
  "processId": "proc-1",
  "seq": 3
}
```

## Filesystem RPCs

Filesystem methods require valid `file:` URI strings and return JSON-RPC errors
for invalid or unavailable paths. Native absolute path strings are rejected;
callers must convert them to `file:` URIs before sending requests:

- `fs/readFile`
- `fs/open`, `fs/readBlock`, `fs/writeBlock`, and `fs/close` (file handles;
  reads also back `ExecutorFileSystem::read_file_stream`)
- `fs/writeFile`
- `fs/createDirectory`
- `fs/getMetadataBatch` (requires `fsMetadataBatch`, returns metadata or an error for each input path in the same order)
- `fs/getMetadata`
- `fs/canonicalize`
- `fs/readDirectory`
- `fs/walk`
- `fs/remove`
- `fs/copy`
- `fs/watchMissing`, with the notification `fs/missingChanged`

`fs/open.mode` is `read` (default) or `replace` (create or truncate for writing).
Writable handles require `fileWriteStreaming`; `fs/writeBlock` writes a nonempty
base64 `chunk` of up to 1 MiB at an explicit `offset`.

`fs/writeFile` requires a regular file. On Unix, `fs/copy` checks for an
existing FIFO destination before starting a file copy.

Path-based filesystem requests accept an optional `sandbox` object. When its
`permissions` restrict the operation, it runs in a sandboxed
helper process launched from the `jjcn` executable, which takes its
requests and gives its responses over stdin and stdout.

## Other methods

- `environment/info`, `environment/status`
- `environmentConfig/read`
- `capabilityRoots/discoverV1`, `capabilities/discoverV2`
- `network/policyRequest`, `network/policyDecision`
- `http/request`, with the notification `http/request/bodyDelta`

Their params and responses are in `codex-exec-server-protocol`
(`../exec-server-protocol/src/protocol.rs`).

## Errors

The server returns JSON-RPC errors with these codes:

- `-32600`: invalid request
- `-32601`: method not found
- `-32602`: invalid params
- `-32603`: internal error

## Rust surface

The crate exports, among others:

- `ExecServerClient`, `ExecServerError`, `ExecServerClientConnectOptions`,
  `RemoteExecServerConnectArgs`
- the protocol's request and response structs
- `DEFAULT_LISTEN_URL` and `ExecServerListenUrlParseError`
- `ExecServerRuntimeOptions`
- `run_main()`, which runs the listener; the caller passes
  `ExecServerRuntimeOptions` and an `HttpClientFactory`
- `RemoteEnvironmentConfig` and `run_remote_environment()` for remote mode;
  `RemoteEnvironmentConfig::new(...)` takes the auth provider and the
  `HttpClientFactory` used for registration

## Upstream proxy

`--proxy-private-ips-via-upstream` (or
`CODEX_EXEC_SERVER_PROXY_PRIVATE_IPS_VIA_UPSTREAM=true`) lets permitted private
IP destinations go through an inherited upstream proxy. Without a valid proxy
setting for the request's protocol, or with `allow_upstream_proxy=false`, the
connection is direct; loopback always stays local. A connection that fails
after an upstream proxy was chosen is an error and is not retried directly.

## Transparent TCP

In managed `requirements.toml`, set `enabled = true` and `transparent_tcp = true`
in one network policy table (`[permissions.network]`, `[network_proxy]` or
`[experimental_network]`), with managed SOCKS5 enabled. The executor must run
on Linux and advertise `networkProxyTransparentTcp`; if the sandbox cannot open
or configure `/dev/net/tun`, the launch fails before the command runs. To turn
it on when the executor starts:

```sh
jjcn exec-server --linux-sandbox-transparent-tcp --tcp-upstream-proxy <HOST>:<PORT>
```

`--tcp-upstream-proxy` names the plaintext HTTP CONNECT proxy that raw TCP from
the SOCKS listener must go through; a failed CONNECT is never retried directly.
The upstream resolves hostnames and must enforce policy on the address it
dials. Named tunnels are refused if local binding is disabled or an IP deny or
review rule requires local resolution. Private IP literals also need
`--proxy-private-ips-via-upstream`; loopback, link-local addresses and the
upstream itself are rejected. Host requirements:
[linux-sandbox](../linux-sandbox/README.md#transparent-tcp).

## Example session

Initialize:

```json
{"id":1,"method":"initialize","params":{"clientName":"example-client"}}
{"id":1,"result":{"sessionId":"00000000-0000-4000-8000-000000000001","environmentInfo":{"shell":{"name":"bash","path":"/bin/bash"},"cwd":"file:///tmp"}}}
{"method":"initialized","params":{}}
```

Start a process:

```json
{"id":2,"method":"process/start","params":{"processId":"proc-1","argv":["bash","-lc","printf 'ready\\n'; while IFS= read -r line; do printf 'echo:%s\\n' \"$line\"; done"],"cwd":"file:///tmp","env":{"PATH":"/usr/bin:/bin"},"tty":true,"pipeStdin":false,"arg0":null}}
{"id":2,"result":{"processId":"proc-1"}}
{"method":"process/output","params":{"processId":"proc-1","seq":1,"stream":"stdout","chunk":"cmVhZHkK"}}
```

Write to the process:

```json
{"id":3,"method":"process/write","params":{"processId":"proc-1","chunk":"aGVsbG8K","writeId":"write-1"}}
{"id":3,"result":{"status":"accepted"}}
{"method":"process/output","params":{"processId":"proc-1","seq":2,"stream":"stdout","chunk":"ZWNobzpoZWxsbwo="}}
```

Terminate it:

```json
{"id":4,"method":"process/terminate","params":{"processId":"proc-1"}}
{"id":4,"result":{"running":true}}
{"method":"process/exited","params":{"processId":"proc-1","seq":3,"exitCode":0,"sandboxDenied":false}}
{"method":"process/closed","params":{"processId":"proc-1","seq":4}}
```
