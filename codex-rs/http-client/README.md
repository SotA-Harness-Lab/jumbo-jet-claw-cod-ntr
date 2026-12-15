# codex-http-client

The HTTP transport shared by the workspace's crates. Use its types instead of building a
`reqwest::Client`; when it lacks something, extend it instead of adding a `reqwest` dependency.

It provides the request, response and streaming types, custom CA certificates
(`CODEX_CA_CERTIFICATE`, then `SSL_CERT_FILE`), the outbound proxy policy, client pooling by route,
redirect handling, trace headers and the opt-in ChatGPT Cloudflare cookie store. Retries and SSE
are in `codex-client`.

## Build a client

Build one `HttpClientFactory` from the effective configuration and pass it to every component that
makes requests. For one known destination, build a client once and keep it:

```rust
use codex_http_client::ClientRouteClass;

let client = http_client_factory.build_client(api_url, ClientRouteClass::Api)?;
let response = client.get(api_url).send().await?;
```

`ClientRouteClass` is `Auth`, `Api`, `WebSocket` or `Other`.

For default headers and other shared settings, use `HttpClientBuilder`:

```rust
use codex_http_client::ClientRouteClass;
use codex_http_client::HttpClientBuilder;

let client = HttpClientBuilder::new()
    .default_headers(default_headers)
    .build_respecting_outbound_proxy_policy(
        &http_client_factory,
        api_url,
        ClientRouteClass::Api,
    )?;
```

| Builder method | Use |
| --- | --- |
| `build_respecting_outbound_proxy_policy` | All ordinary traffic. |
| `build_direct` | Bypasses the proxy; only for a stated need such as a local test fixture, a localhost callback, or sandbox traffic routed elsewhere. |
| `build_with_transport_default_proxy_and_custom_ca_fallback`, `build_direct_with_custom_ca_fallback` | Deprecated; not for new code. |

## Proxy policy

The factory holds an `OutboundProxyPolicy`, chosen from the `respect_system_proxy` feature, which
is off by default. Call sites never read the feature or pick a policy themselves.

| Policy | Route |
| --- | --- |
| `RespectSystemProxy` | Resolved for each complete request URL: the system settings and PAC/WPAD (macOS only), then the proxy environment variables, then a direct connection. |
| `ReqwestDefault` | reqwest's built-in proxy behaviour, for when the feature is off. |

## Several URLs or redirects

Use a long-lived `RouteAwareClientPool` when a component sends requests to more than one URL or
follows redirects:

```rust
use codex_http_client::ClientRouteClass;
use codex_http_client::RouteAwareClientPool;

let client_pool =
    RouteAwareClientPool::new(http_client_factory.clone(), ClientRouteClass::Api);
let response = client_pool.get(request_url).send().await?;
```

Under `RespectSystemProxy` the pool resolves the route of every request URL and keeps up to 16
clients, one per route. It follows redirects itself, resolves the route of every hop, and drops
sensitive headers when the origin changes.

Keep the client or pool on the component that owns the traffic. A new `HttpClient`,
`HttpClientFactory` or `RouteAwareClientPool` per request loses connection reuse.

## Sensitive request data

A client logs the request URL and the response headers at debug level. Where those may hold
credentials, use `HttpClientFactory::build_client_without_request_logging`,
`RouteAwareClientPool::new_without_request_logging` or, with ChatGPT cookies,
`RouteAwareClientPool::with_chatgpt_cloudflare_cookies_without_request_logging`.

The `Debug` output of these types redacts request URLs and proxy settings.

## Use with `HttpTransport`

Code written against the `HttpTransport` trait wraps a configured client:

```rust
use codex_http_client::ClientRouteClass;
use codex_http_client::ReqwestTransport;

let client = http_client_factory.build_client(api_url, ClientRouteClass::Api)?;
let transport = ReqwestTransport::from_http_client(client);
```
