# codex-linux-sandbox

The Linux sandbox helper: bubblewrap for filesystem and namespace isolation,
seccomp for syscall filtering. What a user of the sandbox needs is in
[docs/sandbox.md](../../docs/sandbox.md).

The crate builds the `codex-linux-sandbox` executable and exposes its logic as
`run_main()`; `ccn` runs as the helper when its arg0 is `codex-linux-sandbox`.
`ccn sandbox` runs a command in it by hand.

- `src/linux_run_main.rs`: the stages, through `LinuxSandboxCommand`
- `src/bwrap.rs`: the bubblewrap arguments
- `src/seccomp.rs`: `PR_SET_NO_NEW_PRIVS`, the seccomp filters and the legacy
  Landlock implementation
- `tests/suite/`: end-to-end tests

## Which bwrap runs

- The first `bwrap` on `PATH` outside the current working directory. If it is
  too old for `--argv0`, the inner re-exec goes without `--argv0`.
- Otherwise the bundled `codex-resources/bwrap`, with a startup warning.

ccn also warns at startup when bubblewrap cannot create user namespaces. WSL2
works as Linux does; on WSL1 sandboxed shell commands are rejected before
`bwrap` is invoked.

`features.use_legacy_landlock` is rejected for a policy that restricts filesystem
writes, and a managed proxy route uses bubblewrap even when it is set.

## Filesystem

- `--ro-bind / /` makes everything read-only, and `--bind <ROOT> <ROOT>` layers
  the writable roots on top.
- Protected paths under a writable root (`.git`, its resolved `gitdir:`,
  `.agents`, `.codex`, `.aws`) are bound read-only again. A symlink in such a
  path, or its first missing component, gets `/dev/null` mounted on it.
- Overlapping entries apply from the least specific path to the most specific:
  with `/repo = write`, `/repo/a = deny`, `/repo/a/b = write`, `/repo/a` is
  denied and `/repo/a/b` writable.
- Glob entries that deny reading are expanded before the launch by walking the
  pattern's fixed directory, hidden and ignored files included, and each matching
  file is masked. The launch is aborted when the walk fails or finds more than
  8,192 paths, or when a pattern starts at `/`. A permission profile can cap the
  depth:

  ```toml
  [permissions.workspace.filesystem]
  glob_scan_max_depth = 2

  [permissions.workspace.filesystem.":workspace_roots"]
  "**/*.env" = "deny"
  ```

## Namespaces and system calls

- The user namespace is always separate (`--unshare-user`), the PID namespace by
  default (`--unshare-pid`), the network namespace when the network is
  restricted or goes through the managed proxy (`--unshare-net`).
- Behind the managed proxy, a TCP to Unix socket to TCP bridge leads only to the
  configured proxy endpoints. New standalone `AF_UNIX` sockets are blocked
  unless `dangerously_allow_all_unix_sockets` is granted; socket pairs stay
  allowed.
- `PR_SET_NO_NEW_PRIVS` and the seccomp filter are applied once the filesystem
  view is in place. A restricted network blocks network syscalls, a restricted
  filesystem with an open network still blocks `AF_VSOCK`, and every filter
  blocks `io_uring`.
- `/proc` is mounted fresh. If that mount is denied, or with `--no-proc`, the
  inherited `/proc` stays, so process IDs inside the sandbox can differ from
  those `/proc` shows.

`ccn exec-server --linux-sandbox-pid-namespace=inherit`, for a dedicated
environment, reuses the caller's PID namespace and `/proc`. Sandboxed commands
can then signal other processes of the same user, the executor included.
Repository config and a command's environment cannot turn it on.

## Transparent TCP

```sh
ccn sandbox --transparent-tcp --permission-profile db -- psql -h pg.example
```

It sends a command's TCP connections through the managed proxy, for programs
that know no proxy. The host needs a `bwrap` on `PATH`, user and network
namespaces, IPv6, and read/write access to `/dev/net/tun`. Native database ports
need the full managed SOCKS5 mode. Setting it up for an executor:
[exec-server](../exec-server/README.md#transparent-tcp).

- Names: a private DNS stub maps up to 8,192 names to stable addresses in
  `198.18.0.0/15` and `fdc0:de00::/96`, and the proxy gets the original name and
  port. A literal address, one from a hosts file included, is checked as an IP.
- Loopback stays local. Each bridge carries up to 128 connections at once.
- Not covered: general UDP, QUIC, ICMP and legacy Landlock.

With PID isolation, the launch aborts when a fresh `/proc` cannot be mounted,
and when the relay exits the kernel kills the remaining processes in the
namespace. With an inherited PID namespace, descendants can outlive the sandbox:

- If the relay dies, the command and its process group get `SIGKILL`;
  descendants that left the group can survive.
- If the supervisor dies, the relay and the command get `SIGKILL`; background
  descendants can survive.
