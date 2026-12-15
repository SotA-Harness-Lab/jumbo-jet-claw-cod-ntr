# Authentication

jjcn signs in as Codex does, with a ChatGPT account or an OpenAI API key, and shares the login with
Codex. Claude Code's login, an Anthropic key and settings such as `apiKeyHelper` are not used.

## Sign in

| You have | Do this |
| --- | --- |
| A ChatGPT plan, and a browser on this machine | `jjcn login` |
| A ChatGPT plan, jjcn reached over ssh | `jjcn login`, then [paste the address the browser ends on](#a-machine-without-a-browser) |
| A ChatGPT plan, and any device to type a one-time code on | `jjcn login --device-auth` |
| An OpenAI API key | `printenv OPENAI_API_KEY \| jjcn login --with-api-key` |
| A Codex access token | `printenv CODEX_ACCESS_TOKEN \| jjcn login --with-access-token` |
| A script that runs `jjcn exec` | set `CODEX_API_KEY` for that command |

Started without a login, `jjcn` shows a sign-in screen with the same choices; the API key is under
**Sign in another way**.

`jjcn login` removes the stored login and revokes its tokens before it starts, so running it again
switches accounts. It serves the browser's answer on `localhost:1455`, or on 1457 when 1455 is
taken, and prints the port. jjcn renews the tokens by itself.

The API key is read from standard input, so any command or file can supply it:

```shell
jjcn login --with-api-key < <API_KEY_FILE>
```

A key is not checked when it is saved: a wrong one shows at the first request. `OPENAI_API_KEY` in
the environment does not sign you in; it only prefills the key field of the sign-in screen.

## Status and signing out

```shell
jjcn login status
jjcn logout
```

`jjcn login status` prints to standard error and exits 0 when a login is stored, 1 when not:

| Output | Exit status |
| --- | --- |
| `Logged in using ChatGPT` | 0 |
| `API key configured - <first 8 characters>***<last 5 characters>` | 0 |
| `Logged in using access token`, `Logged in using personal access token` | 0 |
| `Not logged in` | 1 |
| `Error checking login status: <REASON>` | 1 |

`jjcn logout` (in the interface, `/logout`) revokes the tokens of a ChatGPT login and removes the
stored login. It exits 0 also when it prints `Not logged in`, and leaves environment variables
alone.

## Environment variables

| Variable | Read by | Effect |
| --- | --- | --- |
| `CODEX_API_KEY` | `jjcn exec`, `review`, `mcp`, `plugin`, `doctor`; not the terminal interface or its background server | This API key is used before the stored login. Nothing is saved |
| `CODEX_ACCESS_TOKEN` | Every part of jjcn | This access token is used before the stored login. Nothing is saved |
| `CODEX_HOME` | Every part of jjcn | The directory that holds the login and the settings, in place of `~/.codex`. It must exist |
| `CODEX_CA_CERTIFICATE` | Every part of jjcn | A PEM file of root certificates, for a network that replaces TLS certificates. `SSL_CERT_FILE` is used when it is not set |

```shell
CODEX_API_KEY="$(<COMMAND_THAT_PRINTS_THE_KEY>)" jjcn exec "<PROMPT>"
```

To keep two logins apart, give each its own directory, which then has its own settings too:

```shell
mkdir -p <OTHER_CODEX_HOME>
CODEX_HOME=<OTHER_CODEX_HOME> jjcn login
```

## Where the login is kept

In `auth.json` under `CODEX_HOME`, as plain text, readable by its owner only (mode 0600). Treat it
like a password. Whoever can read it can use your account.

`cli_auth_credentials_store` in `config.toml` chooses another place:

| Value | Where the login is kept |
| --- | --- |
| `file` (default) | `auth.json` |
| `keyring` | The operating system's credential store. Signing in fails when the store cannot be used |
| `auto` | The credential store when it works, otherwise `auth.json` |
| `ephemeral` | In memory only, for the process that signed in |

A build from source treats `keyring` and `auto` in `config.toml` as `file`; set in
`requirements.toml` ([below](#settings-an-administrator-can-force)), they apply. After a change,
sign in again.

## A machine without a browser

**Paste the address.** Run `jjcn login` on the remote machine and open the printed link in the
browser on your own computer. After you sign in, the browser ends on a page that does not load:

```text
http://127.0.0.1:1455/auth/callback?code=<CODE>&scope=<SCOPES>&state=<STATE>
```

Copy that whole address from the address bar, paste it into jjcn and press Enter. This also works
through `ssh <HOST> jjcn login`, and on the sign-in screen, without Enter. A paste that is refused can be repeated:

| Message | What to do |
| --- | --- |
| `That is not the address the browser ended on. ...` | Copy the address of the page that did not load, not the sign-in link |
| `That address belongs to another sign-in attempt. ...` | Open the link jjcn shows now, sign in, and paste the new address |
| `That address has no authorization code. ...` | Copy all of it, including everything after `?` |
| `Sign-in failed: <REASON>. ...`, `The sign-in page returned an error (<REASON>). ...` | The sign-in page refused. Open the link again |

**A one-time code.** `jjcn login --device-auth` prints a link and a code that is valid for 15
minutes. Open the link on any device, sign in and type the code. On the sign-in screen this is
**Sign in with Device Code**.

The account or workspace must allow one-time codes: ChatGPT's security settings for a personal
account, the workspace permissions for a workspace.

**Forward the port.** Connect with `ssh -L 1455:localhost:1455 <USER>@<HOST>`, run `jjcn login`
there and open the printed link in your own browser. Forward 1457 when jjcn reports that port.

**Copy the login.** Sign in on a machine with a browser, then copy the file (`file` storage on both
machines):

```shell
ssh <USER>@<HOST> 'mkdir -p ~/.codex && umask 077 && cat > ~/.codex/auth.json' < ~/.codex/auth.json
```

For a container, `docker cp ~/.codex/auth.json <CONTAINER>:<CONTAINER_HOME>/.codex/auth.json`, once
`.codex` exists there.

## Another model provider

A provider set up under `[model_providers.<ID>]` in `config.toml` and chosen with
`model_provider = "<ID>"` authenticates by its own settings ([Configuration](./config.md#model-providers)):

| Setting of the provider | What jjcn sends |
| --- | --- |
| `env_key = "<VARIABLE_NAME>"` | The key in that environment variable. No sign-in screen; `jjcn login` and `jjcn logout` do not touch it |
| `requires_openai_auth = true` | Your ChatGPT or API key login, as for OpenAI. For a proxy in front of OpenAI |
| `[model_providers.<ID>.auth]` | A token printed by a command that you name |
| no credential setting | Nothing, as for a model on your own machine |

## Settings an administrator can force

In `config.toml`, which a user can edit:

```toml
forced_login_method = "chatgpt"                  # or "api"
forced_chatgpt_workspace_id = "<WORKSPACE_ID>"   # or a list of ids
```

In `/etc/codex/requirements.toml`, which a user cannot override:

| Key | Effect |
| --- | --- |
| `allowed_login_methods` | The ways allowed: `["chatgpt"]`, `["api"]` or both |
| `allowed_chatgpt_workspaces` | The workspaces a ChatGPT login may belong to |
| `cli_auth_credentials_store` | Where the login is kept, with the values above |
| `chatgpt_base_url` | The address used for requests to ChatGPT |

A login must pass both files. A sign-in command for a way that is not allowed stops with a message
such as `API key login is disabled. Use ChatGPT login instead.`

`CODEX_API_KEY` or `CODEX_ACCESS_TOKEN` of such a way is ignored without a message. A stored login
that does not fit is removed when `jjcn` or `jjcn exec` starts, with a message that ends in
`Logging out.`

## Common problems

| Symptom | What to do |
| --- | --- |
| The browser does not open, or the page cannot reach `127.0.0.1:1455` | See [A machine without a browser](#a-machine-without-a-browser) |
| `Port 127.0.0.1:1457 is already in use` | Ports 1455 and 1457 are both taken. Find what holds them (`ss -ltnp` on Linux, `lsof -iTCP:1455 -sTCP:LISTEN` on macOS) and stop it |
| `device code login is not enabled for this Codex server` | The sign-in server does not offer the one-time code. Sign in another way |
| `device auth timed out after 15 minutes` | Run `jjcn login --device-auth` again |
| `Your access token could not be refreshed ...` | The tokens ran out, were revoked, or were renewed first by another copy of `auth.json`. Run `jjcn logout`, then `jjcn login` |
| The API key was saved, but requests fail | `jjcn login status` shows which key is stored. Sign in again with the right one |
| `jjcn exec` uses another account than the interface | `CODEX_API_KEY` is set. Unset it |
| `credential file is read-only`, or a message about hard-linked files | Make `auth.json` writable (`chmod 600 ~/.codex/auth.json`) or remove the extra hard link. A symbolic link is fine |
| TLS errors | Set `CODEX_CA_CERTIFICATE` to your company's root certificates |

`jjcn login` appends to `codex-login.log` in the log directory: `~/.codex/log`, or `log_dir` of
`config.toml`.
