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

`ccn responses-api-proxy` takes the same options, but its process is not
[hardened](#how-the-key-is-kept): keep to this binary where the key must stay hidden.

As the unprivileged user, point `ccn` at it:

```shell
PROXY_PORT=$(jq .port <SERVER_INFO_FILE>)
PROXY_BASE_URL="http://127.0.0.1:${PROXY_PORT}"
ccn exec -c "model_providers.openai-proxy={ name = 'OpenAI Proxy', base_url = '${PROXY_BASE_URL}/v1', wire_api='responses' }" \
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
| `--github-oidc` | Authenticate through [GitHub Actions OIDC](#github-actions-oidc). |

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
credentials, so no long-lived key is stored in GitHub secrets.

1. An owner of the OpenAI organization configures a workload identity provider and a service account
   mapping, as OpenAI's
   [GitHub Actions federation guide](https://developers.openai.com/api/docs/guides/workload-identity-federation/github-actions)
   shows. Set the provider's audience to the exact value the workflow uses, and restrict the mapping
   to trusted repository, ref and workflow claims.
2. Give the job `permissions: { id-token: write, contents: read }`, and the audience, provider ID and
   service account ID as GitHub Actions variables (they are not secrets).
3. Start the proxy as a privileged user. Stdin takes `ACTIONS_ID_TOKEN_REQUEST_TOKEN`, not a GitHub
   JWT or an OpenAI key:

```bash
printenv ACTIONS_ID_TOKEN_REQUEST_TOKEN | env -u ACTIONS_ID_TOKEN_REQUEST_TOKEN \
  ./target/debug/codex-responses-api-proxy \
    --github-oidc \
    --oidc-audience "$OPENAI_WIF_AUDIENCE" \
    --identity-provider-id "$OPENAI_IDENTITY_PROVIDER_ID" \
    --service-account-id "$OPENAI_SERVICE_ACCOUNT_ID" \
    --github-oidc-request-url "$ACTIONS_ID_TOKEN_REQUEST_URL" \
    --http-shutdown --server-info <SERVER_INFO_FILE>
```

The four options after `--github-oidc` are required with it and rejected without it. Only the default
upstream is allowed.

- Take `--github-oidc-request-url` straight from the runner's `ACTIONS_ID_TOKEN_REQUEST_URL`, never
  from workflow inputs or repository content: the proxy sends the request credential there. It
  requires HTTPS and refuses redirects, but does not check that GitHub owns the URL.
- Remove `ACTIONS_ID_TOKEN_REQUEST_TOKEN` and `ACTIONS_ID_TOKEN_REQUEST_URL` from the environment
  before starting `ccn` or any untrusted process: the proxy cannot clean the runner's environment.
- Never put a GitHub or OpenAI token in arguments, the config, `GITHUB_OUTPUT` or `GITHUB_ENV`.

The first exchange happens before the server info is written, and the token is renewed before it
expires. When a renewal fails, requests get 502 and the next attempt waits one second, doubling up
to 30. A 401 from the API is passed back and discards that token, so the next request gets a new one.

## How the key is kept

- The process is hardened with [`codex-process-hardening`](../process-hardening/README.md).
- The key is read into a stack buffer that is zeroed afterwards, and kept in a single allocation,
  locked in memory with `mlock(2)` on Unix and marked sensitive in requests.
- OIDC tokens are zeroed after use too, but pass through the HTTP and JSON client without that
  single-allocation guarantee.
