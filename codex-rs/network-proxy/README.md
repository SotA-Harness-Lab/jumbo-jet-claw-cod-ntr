# codex-network-proxy

`codex-network-proxy` is the local proxy that enforces the network policy on sandboxed commands. It
runs an HTTP proxy (default `127.0.0.1:3128`) and a SOCKS5 proxy (default `127.0.0.1:8081`), and
allows or blocks each request by host, with a "limited" mode for read-only access.

## Configuration

Inside ccn the policy comes from the selected permissions profile of `config.toml`:

```toml
default_permissions = "workspace"

[permissions.workspace.network]
enabled = true                       # false: no listeners are bound
proxy_url = "http://127.0.0.1:3128"
enable_socks5 = true
socks_url = "http://127.0.0.1:8081"
enable_socks5_udp = true
allow_upstream_proxy = true          # honor HTTP(S)_PROXY/ALL_PROXY for upstream requests
dangerously_allow_non_loopback_proxy = false  # false: binds are clamped to loopback
mode = "full"                        # or "limited": only GET, HEAD and OPTIONS
allow_local_binding = false          # see Policy
dangerously_allow_all_unix_sockets = false    # macOS: any absolute path in `x-unix-socket`

[permissions.workspace.network.domains]
"*.example.com" = "allow"
"localhost" = "allow"
"evil.example" = "deny"

# MITM hooks match HTTPS requests after CONNECT is terminated.
[permissions.workspace.network.mitm]
version = 2                          # required for scoped hooks and credential substitution

[permissions.workspace.network.mitm.hooks.github_write]
host = "api.github.com"
methods = ["POST", "PUT"]
path_prefixes = ["/repos/<OWNER>/"]
action = ["strip_auth"]

[permissions.workspace.network.mitm.actions.strip_auth]
strip_request_headers = ["authorization"]

# macOS: proxy to a unix socket when the request carries `x-unix-socket: <PATH>`.
[permissions.workspace.network.unix_sockets]
"/tmp/example.sock" = "allow"
```

## Policy

- With no `allow` entry in `domains`, every request is blocked. `deny` always wins over `allow`.
- With `allow_local_binding = false`, loopback, private and link-local addresses are blocked unless
  the IP literal (or `localhost`) is allowed. A hostname that resolves to such an address is blocked
  even when allowed; this DNS check is best-effort and does not stop DNS rebinding.
- Limited mode: HTTPS `CONNECT` and SOCKS5 TCP to `:443` need MITM, or they are blocked; SOCKS5 UDP
  and other SOCKS5 TCP are blocked.
- HTTPS MITM is on in limited mode, when MITM hooks are configured, or with `mitm = true`. The CA
  private key stays in the proxy's memory; spawned commands get CA bundle environment variables
  that point at public files under `$CODEX_HOME/proxy/`.
- Unix socket proxying is macOS-only. While it is enabled, all listeners are forced to loopback.

| Pattern in `domains` | Matches |
| --- | --- |
| `example.com` | That host. |
| `*.example.com` | Its subdomains. |
| `**.example.com` | The host and its subdomains. |
| `api?.example.com` | Exactly one byte for `?`, a dot included: `api1.example.com`, not `api.example.com`. |

A bare `*` is rejected. Matching ignores ASCII case; write an internationalized domain in its
Punycode spelling.

A blocked request gets `403` with the header `x-proxy-error`:

- `blocked-by-allowlist`
- `blocked-by-denylist`
- `blocked-by-method-policy`
- `blocked-by-mitm-hook`
- `blocked-by-mitm-required`
- `blocked-by-policy`

## Running it alone

Put the policy in a JSON file:

```json
{
  "network": {
    "enabled": true,
    "proxy_url": "http://127.0.0.1:3128",
    "enable_socks5": false,
    "enable_socks5_udp": false,
    "allow_upstream_proxy": false,
    "allow_local_binding": false,
    "mode": "full",
    "mitm": false,
    "domains": {
      "api.example.com": "allow"
    }
  }
}
```

```bash
cargo run -p codex-network-proxy -- --config <CONFIG_FILE>
```

`network.enabled` must be `true`, and unknown policy fields are rejected. The file may carry a
top-level `metadata` value and omit `constraints`. With `--strict`, unknown fields are rejected at
every level and `constraints` is required (`StaticNetworkProxyConfig::from_slice_strict` in the
library).

Point a client at it:

```bash
export HTTP_PROXY="http://127.0.0.1:3128"
export HTTPS_PROXY="http://127.0.0.1:3128"
export WS_PROXY="http://127.0.0.1:3128"
export WSS_PROXY="http://127.0.0.1:3128"
export ALL_PROXY="socks5h://127.0.0.1:8081"   # with enable_socks5
```

## Library API

```rust
use codex_network_proxy::{NetworkProxy, NetworkDecision, NetworkPolicyRequest};

let proxy = NetworkProxy::builder()
    .state(state) // Arc<NetworkProxyState>, required
    .http_addr("127.0.0.1:8080".parse()?)
    .policy_decider(|request: NetworkPolicyRequest| async move {
        if request.command.as_deref().is_some_and(|c| c.starts_with("curl ")) {
            return NetworkDecision::Allow;
        }
        NetworkDecision::deny("policy_denied")
    })
    .build()
    .await?;

let handle = proxy.run().await?;
handle.shutdown().await?;
```

The decider (`NetworkPolicyDecider`) gets the `command` and `exec_policy_hint` the embedding
program supplies, so an approved command can be given network access. It is asked only about
`not_allowed` (a host missing from the allowlist), never about `denied` or `not_allowed_local`.

## Tool-call attribution

With `CODEX_TOOL_CALL_ATTRIBUTION_PROXY` set in the executor's environment to the HTTP(S) URL of
an upstream proxy, requests sent through that proxy carry `x-openai-internal-tool-call-id` (on a
plaintext HTTP request, or on the outer HTTPS CONNECT), which that proxy is expected to strip.
Other destinations get no such header.

## Audit events

Each policy decision is a `tracing` event named `codex.network_proxy.policy_decision` with
`target=codex_otel.network_proxy`. It carries no URL, path or query.

| Field | Value |
| --- | --- |
| `event.name`, `event.timestamp` | The name above; RFC 3339 UTC, milliseconds |
| `network.policy.scope` | `domain` (host policy) or `non_domain` (mode guard, proxy state, unix sockets) |
| `network.policy.decision` | `allow`, `deny` or `ask` |
| `network.policy.source` | `baseline_policy`, `mode_guard`, `proxy_state` or `decider` |
| `network.policy.reason`, `network.transport.protocol` | The reason and the protocol |
| `network.policy.override` | `true` only when the decider allowed a `not_allowed` host |
| `server.address`, `server.port` | The destination; `unix-socket` and `0` for a blocked unix socket |
| `http.request.method`, `client.address` | `none` and `unknown` when absent |
| `execution.id` | The execution the request belongs to |

When the embedding program supplies them, an event also has `launch.trace_id`, `launch.span_id`,
`conversation.id`, `tool.call_id`, `executor.environment_id`, `executor.registration_id`,
`app.version`, `auth_mode`, `originator`, `user.account_id`, `user.email`, `terminal.type`, `model`
and `slug`.

## AWS signing

A trusted `aws_sigv4` action pairs a `placeholder_access_key_id`, which the command sees, with a
real `access_key_id`, `secret_access_key` and optional `session_token`. These three name files or
environment variables of the proxy process and are read at startup.

In ccn, also turn on `credential_masking` under `[features]` in `config.toml`. Sandboxed local
commands then find dummy credentials in the standard AWS environment variables, and the AWS CLI or
SDK signs with them. When a request passes the hook's host, method and path, the proxy recognizes
the placeholder and signs again with the real credentials.

- With several pairs, set `AWS_ACCESS_KEY_ID` to the placeholder you want. A command that sets
  another access key or `AWS_PROFILE` keeps its own identity.
- Credentials kept in files need filesystem permissions that stop commands from reading them.
- Denied: a placeholder with an invalid scope or signature, presigned URLs, SigV4a, AWS signed
  streams and declared trailers.
- A literal payload is buffered, 8 MiB by default and 16 MiB at most, within 30 seconds. An explicit
  `UNSIGNED-PAYLOAD` streams; OpenSearch Serverless does not take one.

## Secret substitution

An injected header with a `placeholder` is replaced only when its whole value equals the
placeholder; a missing, different or duplicate value blocks the request. It needs HTTPS on port 443
and cannot change routing or framing headers.

`body_secret_substitution` replaces markers in a request body:

| Key | Meaning |
| --- | --- |
| `replacements` | Up to 32 entries with a `placeholder` (16 to 256 opaque ASCII bytes) and a `secret` source (at most 64 KiB). |
| `port` | The HTTPS port. |
| `max_body_bytes` | The limit before and after replacement: 8 MiB by default, 16 MiB at most. |

- Replacement is byte for byte, with no JSON or form escaping: choose markers that fit the encoding.
- Refused: compressed payloads, trailers, payload-integrity headers, AWS streaming signatures,
  overlapping markers, more than 65,536 occurrences, and a search of more than 256 MiB of byte
  comparisons.
- A request may match one signing action and one body substitution. Signing comes last.
- Eight requests are buffered at a time; another waits up to five seconds.
