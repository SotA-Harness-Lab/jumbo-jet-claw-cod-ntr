# codex-responses-api-proxy

A strict HTTP proxy on `127.0.0.1` that forwards `POST /v1/responses` to the OpenAI API with a
credential it alone holds, so that a privileged user can start it and an unprivileged one can use
the API without seeing the key. Every other request gets `403 Forbidden`.

## Usage

As the privileged user, start the proxy with the key on stdin:

```shell
cargo build -p codex-responses-api-proxy
printenv OPENAI_API_KEY | env -u OPENAI_API_KEY ./target/debug/codex-responses-api-proxy \
    --http-shutdown --server-info <SERVER_INFO_FILE>
```

As the unprivileged user, point jjcn at it:

```shell
PROXY_PORT=$(jq .port <SERVER_INFO_FILE>)
PROXY_BASE_URL="http://127.0.0.1:${PROXY_PORT}"
jjcn exec -c "model_providers.openai-proxy={ name = 'OpenAI Proxy', base_url = '${PROXY_BASE_URL}/v1', wire_api='responses' }" \
    -c model_provider="openai-proxy" \
    '<PROMPT>'
```

and stop it (an unprivileged user cannot send it `SIGTERM`):

```shell
curl --fail --silent --show-error "${PROXY_BASE_URL}/shutdown"
```

## Options

| Option | Meaning |
| --- | --- |
| `--port <PORT>` | Port on `127.0.0.1`. Default: an ephemeral port. |
| `--server-info <FILE>` | Once listening, write one line of JSON: `{ "port": <PORT>, "pid": <PID> }`. |
| `--http-shutdown` | Enable `GET /shutdown`, which exits with code `0`. Any local user can call it. |
| `--upstream-url <URL>` | Where requests are forwarded. Default `https://api.openai.com/v1/responses`. |
| `--dump-dir <DIR>` | Write each accepted request and its response as JSON files. |
| `--github-oidc` | Authenticate through GitHub Actions OIDC; see below. Needs `--oidc-audience <AUDIENCE>`, `--identity-provider-id <ID>`, `--service-account-id <ID>` and `--github-oidc-request-url <URL>`, which are rejected without it. |

- The request must be exactly `POST /v1/responses`, without a query string. Its headers are
  forwarded, with `Authorization` replaced and `Host` set to the upstream host; the response's
  status, headers and body are passed back.
- A dump is a pair of files with a shared sequence and timestamp prefix
  (`000001-1846179912345-request.json`, `000001-1846179912345-response.json`). `Authorization` and
  headers whose name contains `cookie` are redacted; a body is written as JSON when it parses,
  otherwise as UTF-8 text.
- The key must match `/^[a-zA-Z0-9_-]+$/` and, with `Bearer `, fit in 1024 bytes.

For Azure (the deployment must accept `Authorization: Bearer <key>`):

```shell
printenv AZURE_OPENAI_API_KEY | env -u AZURE_OPENAI_API_KEY ./target/debug/codex-responses-api-proxy \
  --http-shutdown \
  --server-info <SERVER_INFO_FILE> \
  --upstream-url "https://<PROJECT_NAME>.openai.azure.com/openai/deployments/<DEPLOYMENT>/responses?api-version=2025-04-01-preview"
```

Give the credential through a real pipe, as above: a Bash here-string or here-document can leave it
in a seekable temporary file. If you background the proxy, do not wrap the whole pipeline in another
shell, which could keep the credential in its environment while it waits.

## GitHub Actions OIDC

The proxy can exchange a GitHub Actions OIDC identity for short-lived OpenAI API service account
credentials, so no long-lived key is stored in GitHub secrets. The job needs
`permissions: { id-token: write, contents: read }`, and an owner of the OpenAI organization has to
configure a workload identity provider and a service account mapping: the provider's audience set
to the exact value the workflow uses, the mapping restricted to trusted repository, ref and
workflow claims.

In this mode, stdin supplies GitHub's `ACTIONS_ID_TOKEN_REQUEST_TOKEN`, **not**
the minted GitHub OIDC JWT or an OpenAI API key. The proxy needs that request
credential to request fresh subject tokens during long runs.

Supply the audience, provider ID, and service account ID as GitHub Actions
variables (they are not secrets). Start the proxy as a privileged user, as in
the API-key example:

```bash
printenv ACTIONS_ID_TOKEN_REQUEST_TOKEN | (
  exec env -u ACTIONS_ID_TOKEN_REQUEST_TOKEN \
    ./target/debug/codex-responses-api-proxy \
    --github-oidc \
    --oidc-audience "$OPENAI_WIF_AUDIENCE" \
    --identity-provider-id "$OPENAI_IDENTITY_PROVIDER_ID" \
    --service-account-id "$OPENAI_SERVICE_ACCOUNT_ID" \
    --github-oidc-request-url "$ACTIONS_ID_TOKEN_REQUEST_URL" \
    --http-shutdown --server-info /tmp/server-info.json
)
```

All four OIDC settings are required with `--github-oidc` and are rejected
without it. Pass `--github-oidc-request-url` directly from
`ACTIONS_ID_TOKEN_REQUEST_URL` supplied by the trusted GitHub runner, as shown
above. Do not set or overwrite it from workflow inputs, repository content, or
an untrusted subprocess. The proxy sends the GitHub request credential to that
URL. It requires HTTPS and refuses redirects, but it does not verify that GitHub
owns the destination. Do not substitute an OIDC issuer or discovery URL.

In OIDC mode only the default `https://api.openai.com/v1/responses` upstream is
allowed, and redirects on both token and Responses requests are disabled.
Azure and other provider URLs work in API-key mode only.

The proxy performs an initial exchange before writing server info. It keeps
the access token in process memory, renews it using a fresh GitHub JWT before
expiry, and serializes concurrent renewals. A failed renewal fails closed with
HTTP 502; it does not reuse an expired token or replay a Responses POST. It
shares the failure with waiting requests and delays further exchange attempts
by one second, doubling after each failure up to 30 seconds. A successful
exchange resets that delay. If the Responses endpoint returns 401, the proxy
passes through that response and discards only the credential used for it;
the next request can obtain a fresh one.

The proxy never returns tokens over its local HTTP API. Token endpoint error
bodies and credential-bearing URL errors are suppressed in diagnostics.

**Caller responsibilities:** run the proxy as a privileged user, as in API-key
mode. Remove `ACTIONS_ID_TOKEN_REQUEST_TOKEN` and
`ACTIONS_ID_TOKEN_REQUEST_URL` from the environment **before** launching jjcn
or any untrusted subprocess. The proxy cannot sanitize the parent GitHub
runner's environment for other steps. Never put GitHub or OpenAI bearer tokens
in arguments, the config, server-info files, `GITHUB_OUTPUT`, or
`GITHUB_ENV`. The
OIDC mode uses sensitive HTTP headers and zeroizes temporary credential
buffers; it does not make the API-key path's single static, mlocked-allocation
guarantee for tokens passing through the HTTP/JSON client.

## How the key is kept

- The process is hardened with [`codex-process-hardening`](../process-hardening/README.md).
  `jjcn responses-api-proxy` takes the same options, but its process is not hardened: keep to this
  binary where the key must stay hidden.
- The key is read from stdin into a 1024-byte stack buffer after `"Bearer "`, checked, and copied
  into a `String` that is leaked as a `&'static str`; the stack buffer is zeroed with `zeroize`.
- On Unix the memory behind the `&'static str` is locked with `mlock(2)`.
- Requests use `HeaderValue::from_static()` on it, so the key is not copied, with
  `.set_sensitive(true)`.
