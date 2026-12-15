# codex-tcp-tunnel

`jjcn tcp-tunnel` connects stdin and stdout to a Cloud environment's SSH port through the gateway, for use as an OpenSSH `ProxyCommand`. It needs a ChatGPT sign-in (`jjcn login`):

```sh
ssh -o ProxyCommand='jjcn tcp-tunnel --environment-id <ENVIRONMENT_ID>' <HOST>
```

| Option | Meaning |
| --- | --- |
| `--environment-id <ID>` | Cloud environment to reach. Required unless `--target` is given. |
| `--port <PORT>` | Published SSH port of that environment (default 22). |
| `--target <IPV4:PORT>` | Legacy JWT admission; needs `--token-file`, CONNECT only. |
| `--token-file <PATH>` | One-use bearer to send instead of the sign-in's, in a file only its owner can read. It is read and deleted once the gateway is verified. |
| `--proxy-url <URL>` | Gateway origin. Only the default, `https://codex-portals.api.openai.com`, is accepted. |
| `--transport auto\|connect\|websocket` | Default `auto`. `connect` allows only HTTP/3 and HTTP/2 CONNECT; `websocket` forces the WebSocket upgrade and needs OAuth. |

## Transports

- Setup (transport, credential, admission) has one deadline of 10 seconds.
- `auto` tries QUIC/HTTP/3 first, starts TLS/HTTP/2 after 250 ms and takes the first CONNECT the verified gateway accepts. SSH bytes are never replayed on another transport.
- With an HTTPS proxy set (`HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`, the OS proxy settings) it tunnels through the proxy without trying QUIC, and verifies the gateway's TLS certificate before sending the credential.
- With OAuth, a blocked HTTP/2 CONNECT is retried once over WebSocket. Blocked means 405, 501, or 403 with `Server: Zscaler/...`; any other 401 or 403 stops setup. If TLS selects HTTP/1.1, WebSocket is used at once.
- The WebSocket upgrade is a GET to `/v1/tcp-tunnel` with the subprotocol `portals-tcp-v1`. A binary message carries up to 64 KiB, and an empty one is EOF in its direction.

Each `ssh` owns its helper process; for multiplexing use OpenSSH's ControlMaster.

## Testing

On Linux, `codex-rs/tcp-tunnel/tests/real-ssh.sh` runs an upload and a remote exit through a real OpenSSH server and an HTTP/3 tunnel. It needs OpenSSH, Python, `timeout` and the Rust test tools.
