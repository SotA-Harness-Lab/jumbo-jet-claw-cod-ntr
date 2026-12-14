# Workload identity assertions

This crate exchanges an assertion for a short-lived OpenAI access token. It
keeps the token in memory and acquires a new assertion for every refresh. The
login crate picks the source of the assertion from the process environment.

## From a file

```sh
export OPENAI_FEDERATION_RULE_ID="<FEDERATION_RULE_ID>"
export OPENAI_IDENTITY_TOKEN_FILE="<ABSOLUTE_PATH_OF_TOKEN_FILE>"
```

The file is opened again for every exchange.

## From the SPIFFE Workload API (Unix)

Set these for the process that owns the credentials:

```sh
export OPENAI_FEDERATION_RULE_ID="<FEDERATION_RULE_ID>"
export OPENAI_IDENTITY_TOKEN_SOURCE="spiffe"
export SPIFFE_ENDPOINT_SOCKET="unix://<AGENT_SOCKET_PATH>"
export OPENAI_SPIFFE_AUDIENCE="<AUDIENCE_THE_FEDERATION_RULE_ACCEPTS>"
export OPENAI_SPIFFE_ID="<SPIFFE_ID>"
```

- `OPENAI_SPIFFE_ID` may be left out when the agent returns exactly one
  JWT-SVID.
- `OPENAI_IDENTITY_TOKEN_FILE` must be unset.
- `SPIFFE_ENDPOINT_SOCKET` alone does not turn workload identity on, and TCP
  endpoints are not supported.
- With a remote app-server, the socket must be on the host that owns
  authentication.

jjcn calls the `FetchJWTSVID` RPC, with connecting and the request together
limited to ten seconds, and connects again for each acquisition. Verifying the
signature and lifetime is left to the token endpoint. An agent may hand out the
same JWT-SVID twice: where assertion replay protection is on, configure the
issuer for that.

## Variables

| Variable | Meaning |
| --- | --- |
| `OPENAI_FEDERATION_RULE_ID` | The federation rule; required. |
| `OPENAI_IDENTITY_TOKEN_SOURCE` | `file` (default) or `spiffe`. |
| `OPENAI_IDENTITY_TOKEN_FILE` | Absolute path of the assertion file, for `file`. |
| `SPIFFE_ENDPOINT_SOCKET` | The agent's Unix socket, for `spiffe`. |
| `OPENAI_SPIFFE_AUDIENCE` | Audience of the JWT-SVID, for `spiffe`. |
| `OPENAI_SPIFFE_ID` | The SPIFFE ID to ask for; optional. |
| `OPENAI_WORKLOAD_IDENTITY_CONTEXT` | Optional context sent with the exchange. |

The `OPENAI_` variables above are removed from the environment of commands the
model runs; `SPIFFE_ENDPOINT_SOCKET` is passed on. Which processes may acquire
the identity is decided by the agent's workload-attestation policy: sandboxed
tools get no extra permission on the socket.
