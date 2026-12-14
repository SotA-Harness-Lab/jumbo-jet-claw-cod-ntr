# codex-app-server-daemon

Keeps one app server running in the background for a `CODEX_HOME`, behind
`jjcn app-server daemon`. A jjcn session uses it only on request: `jjcn --daemon`,
`jjcn agents`, `jjcn remote-control`.

> Experimental: commands and their JSON may change.

## Commands

```sh
jjcn app-server daemon start
```

| Command | Effect |
| --- | --- |
| `start` | Starts the server unless it runs. Returns once it answers `initialize` on the control socket. |
| `restart` | Stops the server and starts it again. |
| `stop` | Asks the server to exit, and kills it after `shutdownGraceSeconds`. |
| `version` | Reports the CLI's version and the running server's. |
| `enable-remote-control`, `disable-remote-control` | Saves the setting for later starts, and restarts a running server. |
| `bootstrap [--remote-control]` | Installs the package if missing, saves the remote-control setting (off without the flag) and starts the server. |
| `update --from-cli [--yes]` | Replaces the daemon's package with the invoking CLI's and pins it. A running server restarts, which may interrupt active or queued work. |

On success each command prints one JSON object to stdout: `status`, and the
paths and versions that apply. `start`, `restart`, `stop`,
`bootstrap` and the remote-control commands run one at a time per `CODEX_HOME`.

`jjcn remote-control start` turns remote control on, saves it and starts the
daemon. `jjcn remote-control stop` stops the daemon and keeps the setting.
`jjcn remote-control --no-daemon` runs a server in the foreground.

## Package

The daemon runs its own copy of the CLI,
`$CODEX_HOME/packages/jjcn-app-server-daemon/current/bin/codex`. `start`,
`restart` and `bootstrap` copy the invoking CLI's package there when none is
installed, without asking. The CLI must come from a complete package (a
directory with `codex-package.json`), not a bare executable.

Upgrading the CLI leaves the daemon's package as it is: run
`update --from-cli`. Without `--yes` it asks before copying. `update` without
`--from-cli` and the scheduled updater install nothing, since jjcn has no
installer to download.

Managed `requirements.toml` can forbid updates:

```toml
[features]
daemon_updates = false
```

## Settings

`$CODEX_HOME/jjcn-app-server-daemon/settings.json`:

```json
{
  "remoteControlEnabled": false,
  "shutdownGraceSeconds": 60,
  "updater": { "autoUpdateEnabled": true, "updateIntervalMinutes": 60 }
}
```

| Key | Default | Meaning |
| --- | --- | --- |
| `remoteControlEnabled` | `false` | Start the server with remote control. |
| `shutdownGraceSeconds` | `60` | Seconds a stopping server gets before it is killed, 0 to 300. Applies to every stop and restart. |
| `updater.autoUpdateEnabled` | `true` | Run the scheduled updater. |
| `updater.updateIntervalMinutes` | `60` | Minutes between its checks; the first comes after 5 minutes. |

## Files

Under `$CODEX_HOME/jjcn-app-server-daemon/`:

| File | Holds |
| --- | --- |
| `settings.json` | The settings above. |
| `daemon.pid`, `daemon-updater.pid` | The server's and the updater's process records. |
| `daemon.stderr.log` | The server's stderr. |
| `daemon.lock` | The lock that serializes commands. |
| `loaded-threads.json` | The threads to load again after a restart. |

The control socket is
`$CODEX_HOME/jjcn-app-server-control/app-server-control.sock`.

## Limits

- Clients share the environment the daemon was started with. A new terminal's
  variables do not reach it.
- A session with `CODEX_EXEC_SERVER_URL` set does not join the daemon.
