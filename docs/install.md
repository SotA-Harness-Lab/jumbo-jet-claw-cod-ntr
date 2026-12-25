# Installing and building

jjcn has no release: you build it from source, on macOS or Linux. Windows is not supported (WSL2
counts as Linux).

## What you need

| Requirement | Details |
| --- | --- |
| Rust | Through [rustup](https://rustup.rs), which installs the toolchain named in `codex-rs/rust-toolchain.toml` on the first build. |
| Git | To clone the repository. |
| Linux: bubblewrap | The sandbox runs `bwrap` from your `PATH`: install your system's `bubblewrap` package. A package carries a copy of its own. |
| poppler-utils | Optional, at run time: the `Read` tool needs it for PDFs. |
| ripgrep (`rg`) | Only to make a package by hand. |
| Python 3 | Only to make a package by hand. |
| libcap's headers | Linux, only to make a package by hand without `--bwrap-bin`. |
| podman or docker | Only for the container build. |

## Build

```shell
git clone https://github.com/SotA-Harness-Lab/jumbo-jet-claw-cod-ntr.git
cd jumbo-jet-claw-cod-ntr/codex-rs
eval "$(bash ../scripts/fetch-rusty-v8.sh)"
cargo build --release -p codex-cli --bin jjcn
cargo build --release -p codex-code-mode-host
ln -s "$PWD/target/release/jjcn" ~/.local/bin/jjcn
```

`~/.local/bin` is only an example: use any directory on your `PATH`.

`scripts/fetch-rusty-v8.sh` downloads the prebuilt V8 library into
`${XDG_CACHE_HOME:-~/.cache}/codex-rusty-v8`, once, and prints the two variables that point the
build at it. Without it the build compiles V8 from source, which takes far longer.

Check the result, then go on to [Getting started](./getting-started.md):

```shell
jjcn --version
jjcn doctor
```

## Make a package, for the background server

`jjcn --daemon` (see [The background server](./getting-started.md#the-background-server)) installs
its server from a complete package, not from a lone binary. After the build above, from the
repository's root:

```shell
CODEX_REPO_ROOT=$PWD python3 scripts/build_codex_package.py --target <TARGET> --cargo-profile release \
  --entrypoint-bin codex-rs/target/release/jjcn --code-mode-host-bin codex-rs/target/release/codex-code-mode-host \
  --rg-bin "$(command -v rg)" --package-dir <PACKAGE_DIR> --force
ln -s <PACKAGE_DIR>/bin/codex ~/.local/bin/jjcn
```

- `<TARGET>` is your platform's target triple, such as `x86_64-unknown-linux-gnu` or
  `aarch64-apple-darwin`; `rustc -vV` prints it on the line `host:`.
- `<PACKAGE_DIR>` is the absolute path of a new or empty directory; `--force` deletes whatever is
  in it first.
- The package's entrypoint is named `codex`; the link gives it the name `jjcn`.
- The command also builds `codex-exec-server` and, on Linux, `bwrap`. To take your system's
  `bwrap` instead, add `--bwrap-bin "$(command -v bwrap)"`.

The first `jjcn --daemon` installs and starts the server.

### Building the Linux package in a container

With podman or docker and nothing else installed, on Linux or on macOS (where the engine's virtual
machine has to be running, with at least 8 GiB of memory: `podman machine start`):

```shell
scripts/build-linux-package.sh
ln -s "$PWD/codex-rs/target/linux-<ARCH>/package/bin/codex" ~/.local/bin/jjcn
```

`<ARCH>` is `x86_64` or `aarch64`, the machine's by default.

| Option | Effect | Default |
| --- | --- | --- |
| `--arch x86_64\|aarch64` | The package's architecture. Another than the machine's runs emulated, many times slower | The machine's |
| `--profile <PROFILE>` | The Cargo profile: `dev-small` (unoptimised, the quickest build) or `release` | `dev-small` |
| `--build-dir <DIR>` | Where the build output and the downloads are kept between builds | `codex-rs/target/linux-<ARCH>` |
| `--package-dir <DIR>` | The package, replaced on each build | `<build-dir>/package` |
| `--engine podman\|docker` | The container engine | podman if installed, else docker |

## After you change or update the source

Build again. With the background server, make the package again too, then have the running server
take it:

```shell
jjcn app-server daemon update --from-cli
```

The update may interrupt running work. `jjcn update` updates nothing in a build from source.

## Working on the code

From `codex-rs`, with [`just`](https://github.com/casey/just) (`cargo install --locked just`) and,
for the tests, cargo-nextest (`cargo install --locked cargo-nextest`):

```shell
cargo run --bin jjcn -- "<PROMPT>"               # run from the source tree
just fmt                                        # format
just fix -p <CRATE>                             # lints, with fixes, for one crate
just test -p <CRATE>                            # one crate's tests
```

Run tests through `just test`, not `cargo test`: it gives them an empty home directory, so that your
own `~/.claude` does not change what they see.

## Logging

`RUST_LOG` sets what jjcn logs.

Each launch of the interface writes its own plaintext diagnostics under `$CODEX_HOME/log/tui/`. Each
run keeps its two most recent files, up to 1 MiB each, and at startup the interface removes runs that
have been inactive for 72 hours. These files exclude embedded app-server events and spans and use a
fixed filter, so `RUST_LOG=off` does not disable them.

Setting `log_dir` moves these files to `<LOG_DIR>/tui/` and adds a `codex-tui.log` that honors
`RUST_LOG`:

```shell
jjcn -c log_dir=<LOG_DIR>
tail -F <LOG_DIR>/codex-tui.log
```

`jjcn exec` prints errors only, to standard error.
