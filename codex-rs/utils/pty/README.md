# codex-utils-pty

Helpers for spawning interactive processes under a PTY (pseudo terminal) or regular pipes. Both backends return the same types, so callers can switch between them.

## API surface

- `spawn_pty_process(program, args, cwd, env, arg0, size, inherited_fds)` → `SpawnedProcess`
- `spawn_pipe_process(program, args, cwd, env, arg0, inherited_fds)` → `SpawnedProcess`
- `spawn_pipe_process_no_stdin(program, args, cwd, env, arg0, inherited_fds)` → `SpawnedProcess`
- `inherited_fds` lists extra descriptors the child gets: a `ChildFds` for the PTY backend, a `&[i32]` for pipes.
- `combine_output_receivers(stdout_rx, stderr_rx)` → `broadcast::Receiver<Vec<u8>>`
- `TerminalSize { rows, cols }` selects PTY dimensions in character cells (default 24 by 80).
- `ProcessHandle` exposes:
  - `writer_sender()` → `mpsc::Sender<Vec<u8>>` (stdin)
  - `resize(TerminalSize)`
  - `close_stdin()`
  - `has_exited()`, `exit_code()`, `signal(ProcessSignal)`, `request_terminate()`, `terminate()`
- `SpawnedProcess` bundles `session`, `stdout_rx`, `stderr_rx`, and `exit_rx` (oneshot exit code).

## Usage examples

```rust
use std::collections::HashMap;
use std::path::Path;
use codex_utils_pty::ChildFds;
use codex_utils_pty::combine_output_receivers;
use codex_utils_pty::spawn_pty_process;
use codex_utils_pty::TerminalSize;

# tokio_test::block_on(async {
let env_map: HashMap<String, String> = std::env::vars().collect();
let spawned = spawn_pty_process(
    "bash",
    &["-lc".into(), "echo hello".into()],
    Path::new("."),
    &env_map,
    &None,
    TerminalSize::default(),
    ChildFds::Inherited(&[]),
).await?;

let writer = spawned.session.writer_sender();
writer.send(b"exit\n".to_vec()).await?;

// Collect output until the process exits.
let mut output_rx = combine_output_receivers(spawned.stdout_rx, spawned.stderr_rx);
let mut collected = Vec::new();
while let Ok(chunk) = output_rx.try_recv() {
    collected.extend_from_slice(&chunk);
}
let exit_code = spawned.exit_rx.await.unwrap_or(-1);
# let _ = (collected, exit_code);
# anyhow::Ok(())
# });
```

Use `spawn_pipe_process` for a subprocess without a TTY.
Use `spawn_pipe_process_no_stdin` to close stdin: commands that read it see EOF at once.

## Tests

```
just test -p codex-utils-pty --no-capture
```
