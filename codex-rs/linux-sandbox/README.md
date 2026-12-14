# codex-linux-sandbox

The Linux sandbox helper: bubblewrap for filesystem and namespace isolation,
seccomp for syscall filtering. What a user of the sandbox needs is in
[docs/sandbox.md](../../docs/sandbox.md).

The crate builds the `codex-linux-sandbox` executable and exposes its logic as
`run_main()`; `jjcn` runs as the helper when its arg0 is `codex-linux-sandbox`.
`jjcn sandbox` runs a command in it by hand.

- `src/linux_run_main.rs`: the stages, through `LinuxSandboxCommand`
- `src/bwrap.rs`: the bubblewrap arguments
- `src/seccomp.rs`: `PR_SET_NO_NEW_PRIVS`, the seccomp filters and the legacy
  Landlock implementation
- `tests/suite/`: end-to-end tests

## Behavior

- Bubblewrap is the default filesystem sandbox.
- The helper uses the first `bwrap` on `PATH` outside the current working
  directory. If that one is too old for `--argv0`, the inner re-exec goes
  without `--argv0`.
- If `bwrap` is missing, the helper uses the bundled `codex-resources/bwrap`,
  and jjcn shows a startup warning. It shows one too when bubblewrap cannot
  create user namespaces.
- WSL2 works as Linux does. WSL1 cannot create user namespaces: sandboxed shell
  commands are rejected before `bwrap` is invoked.
- Filesystem-restricted execution requires bubblewrap;
  `features.use_legacy_landlock` is rejected for these policies.
- Bubblewrap preserves nested read-only and denied filesystem rules from
  `PermissionProfile`.
- Managed proxy routes require bubblewrap's network namespace, including when
  `features.use_legacy_landlock` is set.
- When bubblewrap is active, the helper applies `PR_SET_NO_NEW_PRIVS` and a
  seccomp filter in-process after establishing the filesystem view. Restricted
  network policies block network syscalls; filesystem-restricted policies with
  otherwise unrestricted networking still block `AF_VSOCK` sockets. All filter
  modes block `io_uring` to prevent bypassing socket-family restrictions.
- When bubblewrap is active, the filesystem is read-only by default via `--ro-bind / /`.
- When bubblewrap is active, writable roots are layered with `--bind <root> <root>`.
- When bubblewrap is active, protected subpaths under writable roots (for
  example `.git`,
  resolved `gitdir:`, and `.codex`) are re-applied as read-only via `--ro-bind`.
- When bubblewrap is active, overlapping split-policy
  entries are applied in path-specificity order so narrower writable children
  can reopen broader read-only or denied parents while narrower denied subpaths
  still win. For example, `/repo = write`, `/repo/a = none`, `/repo/a/b = write`
  keeps `/repo` writable, denies `/repo/a`, and reopens `/repo/a/b` as
  writable again.
- When bubblewrap is active, unreadable glob entries are expanded before
  launching the sandbox and matching files are masked in bubblewrap:

  ```text
  Prefer:   rg --files --hidden --no-ignore --glob <pattern> -- <search-root>
  Fallback: internal globset walker when rg is not installed
  Failure:  any other rg failure aborts sandbox construction
  ```

  Users can cap the scan depth per permissions profile:

  ```toml
  [permissions.workspace.filesystem]
  glob_scan_max_depth = 2

  [permissions.workspace.filesystem.":workspace_roots"]
  "**/*.env" = "none"
  ```

- When bubblewrap is active, symlink-in-path and non-existent protected paths inside
  writable roots are blocked by mounting `/dev/null` on the symlink or first
  missing component.
- When bubblewrap is active, the helper explicitly isolates the user namespace via
  `--unshare-user`. By default it also creates a PID namespace via `--unshare-pid`.
- When bubblewrap is active and network is restricted without proxy routing, the helper also
  isolates the network namespace via `--unshare-net`.
- In managed proxy mode, the helper uses `--unshare-net` plus an internal
  TCP->UDS->TCP routing bridge so tool traffic reaches only configured proxy
  endpoints.
- In managed proxy mode, after the bridge is live, seccomp allows IP sockets
  inside the isolated network namespace and blocks new standalone `AF_UNIX`
  sockets unless `dangerously_allow_all_unix_sockets` is granted. Unix socket
  pairs remain allowed for communication between related processes.
- When bubblewrap is active, it mounts a fresh `/proc` via `--proc /proc` by default.
  If that mount is denied, or with `--no-proc`, the inherited `/proc` stays and
  a PID namespace is still created, so process IDs inside the sandbox can
  differ from those `/proc` shows.
- `jjcn exec-server --linux-sandbox-pid-namespace=inherit`, for a dedicated
  environment, passes the helper `--inherit-pid-namespace`: the caller's PID
  namespace and `/proc` are reused, without `--unshare-pid` and `--as-pid-1`.
  Sandboxed commands can then signal other processes of the same user, the
  executor included. Repository config and a command's environment cannot turn
  it on. With `:minimal`, the existing `/proc` is bound read-only, and explicit
  filesystem denials are applied afterward.

## Transparent TCP

```sh
jjcn sandbox --transparent-tcp --permission-profile db -- psql -h pg.example
```

The helper includes the TCP stack. The Linux host needs distro `bwrap` on `PATH`, user and network namespaces, IPv6,
and read/write access to `/dev/net/tun`.
Use full managed SOCKS5 mode for native database ports. Transparent TCP uses
PID isolation by default and also supports exec-server's
`--linux-sandbox-pid-namespace=inherit` in dedicated environments.
Proxy configuration, executor-wide capture and HTTP CONNECT routing:
[exec-server](../exec-server/README.md#transparent-tcp).

The private DNS stub maps up to 8,192 names to stable addresses in `198.18.0.0/15`
and `fdc0:de00::/96`. The relay sends the original name and port to the attributed proxy;
literal addresses, including entries from a hosts file, are checked as IPs. Unknown
synthetic addresses are rejected. Loopback stays local. Each bridge permits 128 concurrent
connections. When the TCP stack is full, clients retry their opening SYN. The relay identifies each
native socket by both endpoints and its inode in the private namespace TCP tables. Closing that
socket cancels its pending approval connection, including when other clients use the same
destination. A client that shuts down only its write side can still receive a reply. General UDP,
QUIC, ICMP, legacy Landlock, and procfs fallback are outside this mode.

With PID isolation, the relay runs in the namespace's PID 1 process, `/proc`
must be mounted fresh (the launch aborts otherwise), and when the relay exits
the kernel kills the remaining processes in the PID namespace. With PID
inheritance, the helper checks that the relay can see socket identities in the
existing `/proc` before starting the command, and a supervisor runs the relay
and the command as separate children:

- If the relay dies first, the supervisor sends `SIGKILL` to the command's
  process group and the command itself. Descendants that left the group can
  survive.
- If the supervisor dies first, the relay and the command receive the
  parent-death `SIGKILL`. Background descendants can survive.
