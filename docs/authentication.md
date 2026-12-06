# Authentication

jjcn signs in the way Codex does: with a ChatGPT account or with an OpenAI API key. This page says how
to sign in, where the login is kept, how to sign in on a machine without a browser, and what an
administrator can force.

Three things are worth knowing first:

- **Claude Code's login is not used.** jjcn reads Claude Code's configuration files, but it talks to the
  model providers Codex talks to. An Anthropic key, a claude.ai login and settings such as
  `apiKeyHelper` or `forceLoginMethod` are not read. See the row "Credentials and the provider" in the
  chapter "Incompatible" of [Claude Code compatibility](./claude-compat.md).
- **jjcn shares its login with Codex.** Both keep it under `CODEX_HOME` (`~/.codex` when the variable is
  not set). If you are already signed in with Codex on this machine, jjcn is signed in too, and signing
  out in one signs out the other.

## Quick start

| You have | Do this |
| --- | --- |
| A ChatGPT plan, and a browser on this machine | `jjcn login` |
| A ChatGPT plan, jjcn on a machine reached over ssh, a browser on your own computer | `jjcn login`, then [paste the address the browser ends on](#1-paste-the-address-the-browser-ends-on) |
| A ChatGPT plan, and a one-time code typed on any device | `jjcn login --device-auth` |
| An OpenAI API key | `printenv OPENAI_API_KEY \| jjcn login --with-api-key` |
| A script that runs `jjcn exec` | set `CODEX_API_KEY` for that command |

Then check the result:

```shell
jjcn login status
```

You can also start `jjcn` without signing in first. When no login is stored, it shows a sign-in screen
with the same choices; see [Signing in from the sign-in screen](#signing-in-from-the-sign-in-screen).

## Which way to choose

| | ChatGPT account | API key |
| --- | --- | --- |
| Who pays | Usage is part of the ChatGPT plan (the sign-in screen names Plus, Pro, Business and Enterprise) | The API account pays for what is used |
| How to sign in | Browser (on this machine or another), or a one-time code typed on another device | The key, piped into `jjcn login --with-api-key` |
| What is stored | Tokens that jjcn renews by itself | The key itself |
| Good for | Daily interactive work | Scripts and CI, or when you have no plan |

An API key is not checked when it is saved. `jjcn login --with-api-key` prints
`API key saved. Authentication is checked when you send a request.`, so a wrong key shows only at the
first request.

## Sign in with a ChatGPT account

```shell
jjcn login
```

What happens:

1. Any login that is already stored is removed first, and its tokens are revoked.
2. jjcn starts a small server on this machine at `http://localhost:1455` and opens your browser at the
   sign-in page. It also prints the address, so you can open it yourself if no browser appears.
3. You sign in in the browser. The browser sends the result back to `127.0.0.1:1455`. When the
   browser runs on another computer, that last page does not load there; copy its address and paste
   it into jjcn instead (see [Paste the address the browser ends on](#1-paste-the-address-the-browser-ends-on)).
4. jjcn stores the tokens and prints `Successfully logged in`.

If port 1455 is in use, jjcn first asks an older sign-in server on that port to stop, tries again for
about two seconds, and then uses port 1457. The line `Starting local login server on
http://localhost:<PORT>` shows the port that was taken.

While you work, jjcn renews the tokens by itself when the access token is within 5 minutes of its end.
When jjcn cannot read the end from the token, it renews once the last renewal is more than 8 days old.
You do not sign in again unless the renewal is refused (see [Common problems](#common-problems)).

## Sign in with an API key

The key is read from standard input, so it never appears in the command line or in the shell history:

```shell
printenv OPENAI_API_KEY | jjcn login --with-api-key
```

This works when the variable `OPENAI_API_KEY` already holds the key. To read it from a file or a
password manager, pipe that in the same way:

```shell
jjcn login --with-api-key < <API_KEY_FILE>
<COMMAND_THAT_PRINTS_THE_KEY> | jjcn login --with-api-key
```

Details:

- Spaces and line breaks around the key are removed.
- Run without a pipe, the command stops with a message that it expects the key on standard input.
- The older form `jjcn login --api-key <API_KEY>` is no longer accepted. It stops with a message that
  points to `--with-api-key`.
- Setting `OPENAI_API_KEY` in the environment does not sign you in by itself. For signing in, the
  interactive program only uses that variable to fill in the key field of the sign-in screen.

## Signing in from the sign-in screen

When `jjcn` starts and no login is stored, it offers:

1. **Sign in with ChatGPT**: the browser flow described above. With the browser on another computer,
   paste the address it ends on into this screen.
2. **Sign in with Device Code**: the one-time code flow described below.
3. **Sign in another way**: shows a second list. Choose **Use an OpenAI API key** there, then paste
   or type the key. If `OPENAI_API_KEY` is set, the field is filled in with it, and you can replace it.

A choice that an administrator has turned off is missing or marked as disabled.

## A key for one command: `CODEX_API_KEY`

`jjcn exec` reads the environment variable `CODEX_API_KEY`. When it is set and not empty, that key is
used for the run, before any stored login, and nothing is written to disk:

```shell
CODEX_API_KEY="$(<COMMAND_THAT_PRINTS_THE_KEY>)" jjcn exec "<PROMPT>"
```

In CI, set `CODEX_API_KEY` from the CI system's secret store instead of writing it in the script.

The interactive program (`jjcn` without a subcommand) and its background server do not read
`CODEX_API_KEY`. For them, sign in with `jjcn login`. See [Non-interactive mode](./exec.md) for
`jjcn exec` itself.

## Access tokens

Besides an API key, jjcn accepts a Codex access token: a personal access token (it starts with `at-`)
or an agent identity token. It needs no browser sign-in, and it counts as a ChatGPT login.

```shell
printenv CODEX_ACCESS_TOKEN | jjcn login --with-access-token
```

- `--with-access-token` reads the token from standard input and stores it, like `--with-api-key`.
  The two options cannot be used together.
- Without storing anything, set the environment variable `CODEX_ACCESS_TOKEN`. jjcn reads it when it
  looks for a login, and it comes before a stored login.

## Check the status

```shell
jjcn login status
```

| Output | Exit status |
| --- | --- |
| `Logged in using ChatGPT` | 0 |
| `API key configured - <first 8 characters>***<last 5 characters>` | 0 |
| `Logged in using access token` or `Logged in using personal access token` | 0 |
| `Not logged in` | 1 |
| `Error checking login status: <reason>` | 1 |

A key of 13 characters or fewer is shown as `***` only. The command reports the stored login, or the
token in `CODEX_ACCESS_TOKEN` when that variable is set; it does not look at `CODEX_API_KEY`.

A script can test the exit status:

```shell
jjcn login status || jjcn login --device-auth
```

## Sign out and switch accounts

```shell
jjcn logout
```

This revokes the tokens of a ChatGPT login and removes the stored login: from the file and, with
`keyring` or `auto`, also from the operating system's credential store. It prints
`Successfully logged out`, or `Not logged in` when there was nothing to remove. Inside the interactive
program, `/logout` signs out as well.

To switch to another ChatGPT account, run `jjcn login` or `jjcn login --device-auth` again: the old login
is removed before the new one starts. To switch between a ChatGPT account and an API key, sign in the
other way; the new login replaces the stored one.

`jjcn logout` does not change environment variables. If `CODEX_API_KEY` or `CODEX_ACCESS_TOKEN` is set,
unset it as well.

## Where the login is kept

The login is kept under `CODEX_HOME`, which is `~/.codex` unless you set the environment variable
`CODEX_HOME` to another directory. That directory must exist.

`cli_auth_credentials_store` in `~/.codex/config.toml` chooses the place:

```toml
cli_auth_credentials_store = "keyring"
```

| Value | Where the login is kept |
| --- | --- |
| `file` (default) | `auth.json` under `CODEX_HOME`. On Unix the file is created readable by its owner only (mode 0600) |
| `keyring` | The operating system's credential store. Signing in fails when the store cannot be used |
| `auto` | The credential store when it works, otherwise `auth.json` |
| `ephemeral` | In memory only. Nothing is saved, so a login does not outlast the process that made it |

A build from source has the version `0.0.0`, and such a build treats `keyring` and `auto` in
`config.toml` as `file`.

`auth.json` holds the API key or the tokens as plain text. Treat it like a password: do not commit it,
paste it into an issue or a chat, or put it in a container image that others can pull.

After you change `cli_auth_credentials_store`, sign in again so that the login is written to the new
place.

To keep two logins apart, for example a work account and a personal one, give each its own directory:

```shell
mkdir -p <OTHER_CODEX_HOME>
CODEX_HOME=<OTHER_CODEX_HOME> jjcn login
CODEX_HOME=<OTHER_CODEX_HOME> jjcn
```

`CODEX_HOME` also holds `config.toml` and `ccn-config.toml`, so such a directory has its own settings.

## The background server

With `jjcn --daemon`, sessions run in a background server of jjcn's own (see
[The background server](./getting-started.md#the-background-server)). The server uses the same
`CODEX_HOME` and the same `cli_auth_credentials_store` as the command line, so it works with the same
stored login. When you sign in from the sign-in screen, the request goes to the server, which stores
the login and loads it at once. A callback address pasted into the sign-in screen goes to the same
server, so pasting works with the background server too.

## A machine without a browser

On a server reached over ssh, or in a container, the browser on that machine cannot be used. There are
four ways; try them in this order.

### 1. Paste the address the browser ends on

Run `jjcn login` on the remote machine (or choose **Sign in with ChatGPT** on the sign-in screen) and
open the printed link in the browser on your own computer. After you sign in, the browser goes to an
address on the remote machine's sign-in server, which your computer cannot reach, so the page does
not load. That address carries the result of the sign-in:

```text
http://127.0.0.1:1455/auth/callback?code=<CODE>&scope=<SCOPES>&state=<STATE>
```

Copy the whole address from the browser's address bar and paste it into jjcn:

- `jjcn login` prints, below the link, `Browser on another computer? Sign in there; the browser then
  ends on a page that does not load, ...`. Paste the address there and press Enter. It reads the
  address from standard input, so this also works through `ssh <HOST> jjcn login`, which gives the
  command no terminal.
- On the sign-in screen, the line `Browser on another computer? Sign in there, then copy the address
  the browser ends on (a page that does not load) and paste it here.` stands below the link. Paste
  the address; no Enter is needed. The screen shows `Checking the pasted address…` until jjcn has
  an answer.

jjcn then finishes the sign-in exactly as if the browser had reached it: it checks that the address
belongs to this sign-in attempt, exchanges the code for tokens and stores them. Spaces and line breaks
around the address are ignored, and the part after the question mark alone
(`code=<CODE>&state=<STATE>`) is accepted too. The sign-in server keeps listening meanwhile, so when
the browser can reach it after all, whichever arrives first signs you in.

A paste that cannot sign you in leaves the attempt open, and you can paste again:

| Message | What to do |
| --- | --- |
| `That is not the address the browser ended on. ...` | Copy the address of the page that did not load, not the sign-in link or another page |
| `That address belongs to another sign-in attempt. ...` | The address comes from an older sign-in. Open the link jjcn shows now, sign in, and paste the new address |
| `That address has no authorization code. ...` | Part of the address is missing. Copy all of it, including everything after `?` |
| `Sign-in failed: <REASON>. Open the sign-in link again to retry.` on the command line, `The sign-in page returned an error (<REASON>). ...` on the sign-in screen | The sign-in page refused, for example because you cancelled. Open the link again |

When finishing the sign-in fails after the code was accepted (the token exchange or saving the login),
the attempt ends with that error, as it would for a browser on this machine: run `jjcn login` again.

### 2. A one-time code

```shell
jjcn login --device-auth
```

jjcn prints a link (`https://auth.openai.com/codex/device`) and a one-time code. Open the link in a
browser on any device, sign in, and type the code. The code is valid for 15 minutes; jjcn waits and
prints `Successfully logged in` when it is done. In the interactive program, the same flow is
**Sign in with Device Code**.

OpenAI's documentation says that this way of signing in must be turned on for an account or a
workspace: in ChatGPT's security settings for a personal account, and by an administrator in the
workspace permissions for a workspace. If it is off, use one of the other ways.

### 3. Forward the sign-in port over ssh

The browser flow needs your browser to reach port 1455 on the machine where jjcn runs. ssh can carry
that port:

```shell
ssh -L 1455:localhost:1455 <USER>@<HOST>
```

In that ssh session, run `jjcn login`, and copy the printed address into the browser on your own
machine. After you sign in, the browser's answer goes through the ssh connection to jjcn. If
jjcn reports that it started on port 1457, forward 1457 instead.

### 4. Copy the login from another machine

Sign in on a machine that has a browser, then copy the file. This needs `file` storage (the default) on
both machines:

```shell
jjcn login
ssh <USER>@<HOST> 'mkdir -p ~/.codex && umask 077 && cat > ~/.codex/auth.json' < ~/.codex/auth.json
```

For a container:

```shell
CONTAINER_HOME=$(docker exec <CONTAINER> printenv HOME)
docker exec <CONTAINER> mkdir -p "$CONTAINER_HOME/.codex"
docker cp ~/.codex/auth.json <CONTAINER>:"$CONTAINER_HOME/.codex/auth.json"
```

The copy is a full login: whoever can read it can use your account.

## Behind a company proxy

If your network replaces TLS certificates, give jjcn the company's root certificates before you sign in.
Set `CODEX_CA_CERTIFICATE` to a PEM file with one or more certificates:

```shell
export CODEX_CA_CERTIFICATE=<CA_BUNDLE_PEM>
jjcn login
```

When `CODEX_CA_CERTIFICATE` is not set, jjcn uses `SSL_CERT_FILE`. The same file is used for signing in,
for the requests to the model and for WebSocket connections.

## Another model provider

A provider other than OpenAI is set up in `config.toml`, under `[model_providers.<ID>]`, and chosen
with `model_provider = "<ID>"`. How jjcn authenticates to it depends on the provider's settings:

| Setting of the provider | What jjcn sends |
| --- | --- |
| `env_key = "<VARIABLE_NAME>"` | The key found in that environment variable. No sign-in screen is shown |
| `requires_openai_auth = true` | Your ChatGPT or API key login, as for OpenAI. Useful for a proxy in front of OpenAI |
| `[model_providers.<ID>.auth]` | A token printed by a command that you name |
| none of these, and no other credential setting | Nothing. This fits a model that runs on your own machine |

`requires_openai_auth` is `false` unless you set it. With `env_key`, the key stays in the environment:
jjcn does not store it, and `jjcn login` and `jjcn logout` do not touch it. A small example:

```toml
model_provider = "<ID>"

[model_providers.<ID>]
name = "<DISPLAY_NAME>"
base_url = "<BASE_URL>"
env_key = "<VARIABLE_NAME>"
```

The other provider settings are described in [Configuration](./config.md).

## Settings an administrator can force

Two keys in `config.toml` restrict how a user may sign in:

```toml
forced_login_method = "chatgpt"
forced_chatgpt_workspace_id = "<WORKSPACE_ID>"
```

- `forced_login_method` is `"chatgpt"` or `"api"`. With `"chatgpt"`, `jjcn login --with-api-key` stops
  with `API key login is disabled. Use ChatGPT login instead.`; with `"api"`, `jjcn login` and
  `jjcn login --device-auth` stop with `ChatGPT login is disabled. Use API key login instead.`, and
  `jjcn login --with-access-token` stops with `Access token login is disabled. Use API key login instead.`
- `forced_chatgpt_workspace_id` limits a ChatGPT login to one workspace, or to several when written as
  a list: `["<WORKSPACE_ID_1>", "<WORKSPACE_ID_2>"]`. One string with commas in it is refused. An API
  key login is not affected by this key.

When the stored login does not fit these keys, `jjcn` and `jjcn exec` remove it at the start, report
why and stop, for example
`ChatGPT login is required, but an API key is currently being used. Logging out.`

A user can edit their own `config.toml`, so to really force a setting, put it in the system's
requirements file, `/etc/codex/requirements.toml`, which users cannot override. Its keys have other
names:

```toml
allowed_login_methods = ["chatgpt"]
allowed_chatgpt_workspaces = ["<WORKSPACE_ID>"]
cli_auth_credentials_store = "keyring"
```

| Key in `requirements.toml` | Effect |
| --- | --- |
| `allowed_login_methods` | The list of ways allowed: `"chatgpt"`, `"api"` or both |
| `allowed_chatgpt_workspaces` | The workspaces a ChatGPT login may belong to |
| `cli_auth_credentials_store` | Where the login is kept, with the values of the table above |
| `chatgpt_base_url` | The address used for requests to ChatGPT |

Where both files restrict the same thing, a way of signing in must pass both, and a workspace must be
in both lists. If nothing is left that a user could sign in with, jjcn stops with
`authentication requirements do not permit any usable login method`.

## Things that are easy to miss

- `CODEX_ACCESS_TOKEN` is read by every part of jjcn, the interactive program and the background
  server included, and it comes before the stored login. Unset it when you mean to use the
  stored login.
- `CODEX_API_KEY` is read by `jjcn exec`, `jjcn review`, `jjcn mcp`, `jjcn plugin` and `jjcn doctor`,
  not by the interactive program.
- With `forced_login_method = "chatgpt"`, `CODEX_API_KEY` is ignored without a message. With
  `"api"`, `CODEX_ACCESS_TOKEN` is ignored the same way.
- When the store is `keyring` or `auto`, jjcn deletes `auth.json` once the login is written to the
  operating system's credential store. To copy a login to another machine, copy `auth.json`
  before you change the store.
- `jjcn logout` ends with status 0 also when it prints `Not logged in`. `jjcn login status` prints
  to standard error.

## Common problems

**The browser does not open, or the page cannot reach `127.0.0.1:1455`.** You are probably on a remote
machine. Copy the address of the page that did not load and paste it into jjcn (see
[Paste the address the browser ends on](#1-paste-the-address-the-browser-ends-on)), or use one of the
other ways under [A machine without a browser](#a-machine-without-a-browser).

**`Port 127.0.0.1:1457 is already in use`.** Ports 1455 and 1457 are both taken. Find what holds them
(`ss -ltnp | grep -E ':145[57]'` on Linux, `lsof -iTCP:1455 -sTCP:LISTEN` on macOS), stop it, and run
`jjcn login` again.

**`device code login is not enabled for this Codex server`.** The sign-in server answered that it does
not offer the one-time code flow. See [A one-time code](#2-a-one-time-code).

**`device auth timed out after 15 minutes`.** The code was not entered in time. Run
`jjcn login --device-auth` again for a new code.

**`Your access token could not be refreshed ... Please log out and sign in again.`** The stored tokens
can no longer be renewed: they ran out, were revoked, or were used from another copy of the login
(for example an `auth.json` copied to a second machine that renewed first). Run `jjcn logout`, then
`jjcn login`.

**The API key was saved, but requests fail.** The key is checked only when a request is sent. Run
`jjcn login status` to see which key is stored (its first 8 and last 5 characters), and sign in again
with the right one.

**`jjcn exec` uses another account than the interactive program.** `CODEX_API_KEY` is set in the
environment, and `jjcn exec` prefers it to the stored login. Unset it, or keep it only on the commands
that need it.

**Signing in fails with `keyring`.** The operating system's credential store cannot be used, which is
common on a server without a desktop session. Set `cli_auth_credentials_store = "auto"` or `"file"`.

**`credential file is read-only`, or a message about hard-linked files.** jjcn replaces `auth.json` as a
whole when it saves, and refuses a file it may not write or one that has several hard links. Make the
file writable (`chmod 600 ~/.codex/auth.json`), or remove the extra link. A symbolic link is fine: the
file it points to is the one replaced.

**TLS errors when signing in.** See [Behind a company proxy](#behind-a-company-proxy). When jjcn cannot
use the certificate file, the error text says how the file must look.

**You need more detail.** `jjcn login` appends a log to `codex-login.log` in the log directory, which is
`log` under `CODEX_HOME` (`~/.codex/log/codex-login.log`) unless `log_dir` in `config.toml` names
another one. Read it, or attach it to a bug report after checking that it holds nothing private.
