# codex-network-proxy

`codex-network-proxy` is the local proxy that enforces the network policy on sandboxed commands. It
runs an HTTP proxy (default `127.0.0.1:3128`) and a SOCKS5 proxy (default `127.0.0.1:8081`), and
allows or blocks each request by host, with a "limited" mode for read-only access.

## Configuration

Inside jjcn the policy comes from the selected permissions profile of `config.toml`:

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
# allow_local_binding = false        # omitted: true for MXC, false elsewhere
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
- Patterns: an exact host; `*.example.com` for subdomains only; `**.example.com` for the apex and
  subdomains. A bare `*` is rejected. `?` matches exactly one byte, a dot included
  (`api?.example.com` matches `api1.example.com`, not `api.example.com`). Matching is on UTF-8
  bytes, ASCII case-insensitive; an internationalized domain is matched by its Punycode spelling.
- With `allow_local_binding = false`, loopback, private and link-local addresses are blocked unless
  the IP literal (or `localhost`) is allowed; a hostname that resolves to such an address is blocked
  even when allowed. The DNS lookup is best-effort and does not stop DNS rebinding. Clients that
  bypass proxies for loopback, such as Go's `net/http`, are stopped by the OS sandbox.
- Limited mode: HTTPS `CONNECT` and SOCKS5 TCP to `:443` need MITM, or they are blocked; SOCKS5 UDP
  and other SOCKS5 TCP are blocked.
- HTTPS MITM is on in limited mode, when MITM hooks are configured, or with `mitm = true`. The CA
  private key stays in the proxy's memory; spawned commands get CA bundle environment variables
  that point at public files under `$CODEX_HOME/proxy/`.
- Unix socket proxying is macOS-only. While it is enabled, all listeners are forced to loopback.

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
Direct destinations and other upstream proxies get no such header.

## Audit events

Each policy decision is a `tracing` event named `codex.network_proxy.policy_decision` with
`target=codex_otel.network_proxy`. It carries no URL, path or query.

- `event.name`, `event.timestamp` (RFC 3339 UTC, milliseconds)
- `network.policy.scope`: `domain` (host policy) or `non_domain` (mode guard, proxy state, unix
  sockets)
- `network.policy.decision`: `allow`, `deny` or `ask`
- `network.policy.source`: `baseline_policy`, `mode_guard`, `proxy_state` or `decider`
- `network.policy.reason`, `network.transport.protocol`
- `network.policy.override`: `true` only when the decider allowed a `not_allowed` host
- `server.address`, `server.port` (`unix-socket` and `0` for a blocked unix socket)
- `http.request.method` (`none` when absent), `client.address` (`unknown` when absent)
- `execution.id`
- when the embedding program supplies them: `launch.trace_id`, `launch.span_id`,
  `conversation.id`, `tool.call_id`, `executor.environment_id`, `executor.registration_id`,
  `app.version`, `auth_mode`, `originator`, `user.account_id`, `user.email`, `terminal.type`,
  `model`, `slug`

## AWS signing and secret substitution

A trusted `aws_sigv4` action pairs a `placeholder_access_key_id` with a real
`access_key_id`, `secret_access_key`, and optional `session_token`. The latter
three reference files or environment variables in the proxy process. Resolve them
at startup and replace the proxy installation to rotate them.

For local use, enable `credential_masking = true` under `[features]` in
`config.toml` and set `placeholder_access_key_id = "CODEXMASKEDWORKSPACE"` on the
proxy action. Local managed commands receive the dummy access key, secret and,
for temporary credentials, session token in their standard AWS environment.
An empty AWS environment selects a single configured pair. With multiple pairs,
set `AWS_ACCESS_KEY_ID` to the intended placeholder. An unrelated access key or
an explicit `AWS_PROFILE` keeps its own selection. Inherited copies of configured
credentials are masked in child environment values and protected shell snapshots.
File-backed credentials require filesystem permissions that prevent child access.
The AWS CLI or SDK signs with the dummy secret. After the exact
host, method and path hook authorizes the request, the proxy recognizes the
placeholder in the SigV4 credential scope and re-signs for the configured HTTPS
port (443 by default), region and service. The dummy ID selects the pair and is
visible to the workload. Unsigned requests and requests using other credentials
follow the ordinary network and hook policy with their original AWS identity.
A matched placeholder with an invalid scope or unsupported signature is denied.

Re-signing preserves the client timestamp and signed headers and substitutes the
real session token when configured. The AWS SDK signs the forwarded bytes after
header mutations. Literal payloads use a 30-second deadline and an 8 MiB default
buffer limit (16 MiB maximum). An explicit `UNSIGNED-PAYLOAD` streams without
using the signing buffer. OpenSearch Serverless requires a literal payload hash.
Masked presigned URLs, SigV4a, AWS signed streams and declared trailers are denied.

An injected header can additionally set `placeholder` to require one exact
whole-header value before substituting the secret. Missing, mismatched, or
duplicate values fail closed. This form requires HTTPS port 443 and cannot
modify routing or framing headers. Resolved secret headers and signing headers
are marked sensitive in diagnostics. Body substitution is available as `body_secret_substitution` with up to 32 `replacements`
(each containing an exact `placeholder` and a trusted `secret` source), `port`,
and `max_body_bytes`. Markers must be opaque ASCII values of 16–256 bytes.
Input and expanded output are bounded (8 MiB default, 16 MiB maximum), each
resolved credential is capped at 64 KiB, and at most 65,536 occurrences may be
replaced. Search work is capped at 256 MiB of worst-case byte comparisons;
requests may exceed this limit before reaching the body-size limit.
Compressed payloads, trailers, supplied payload-integrity headers, and AWS
streaming signatures fail closed. Markers split across HTTP body chunks are
supported; overlapping
bindings or occurrences are rejected. Replacement is byte-exact and does not
perform JSON/form escaping or regex interpretation. The caller must choose
markers appropriate for the payload encoding. Content length is recomputed,
and SigV4 runs after substitution so it hashes the actual transmitted body.
At most one signing action and one body substitution action may match a request;
combine body bindings in one action to avoid ambiguous transformation order.

All native buffering stages share eight request slots, with a five-second bounded
wait. Each lease follows the prepared body until consumed or dropped; the 16 MiB
body cap bounds retained memory even when upstream connections are slow.
