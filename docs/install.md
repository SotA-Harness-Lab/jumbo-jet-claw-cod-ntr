# Installing and building

jjcn has no release yet: you build it from source. It builds for macOS and Linux; Windows is not
supported (WSL2 counts as Linux).

## What you need

| Requirement | Details |
| --- | --- |
| Rust | Installed through [rustup](https://rustup.rs). The toolchain the workspace names in `codex-rs/rust-toolchain.toml` is installed by rustup on the first build. |
| Git | To clone the repository. |
| ripgrep (`rg`) | Goes into the package, for searching files; only needed when you build a package. |
| Linux only: bubblewrap | The sandbox uses it. Either install your system's `bubblewrap` package, or have libcap's headers installed so that the package can build the copy that comes with the source. |
| For the container build only: podman or docker | See [Building the Linux package in a container](#building-the-linux-package-in-a-container). |

## Build

```shell
git clone https://github.com/SotA-Harness-Lab/jumbo-jet-claw-cod-ntr.git
cd jumbo-jet-claw-cod-ntr/codex-rs
eval "$(bash ../scripts/fetch-rusty-v8.sh)"
cargo build --release -p codex-cli --bin jjcn
cargo build --release -p codex-code-mode-host
```

`scripts/fetch-rusty-v8.sh` downloads the prebuilt V8 library the build links against, checks it,
and prints the two variables that point the build at it; `eval` sets them. Without it the build
compiles V8 from source, which takes far longer. The files are kept under
`${XDG_CACHE_HOME:-~/.cache}/codex-rusty-v8` and are not downloaded again.

The result is `codex-rs/target/release/jjcn`. It is enough for everyday use, where a session runs
inside the terminal interface: link or copy it into a directory on your `PATH`.

```shell
ln -s "$PWD/target/release/jjcn" ~/.local/bin/jjcn
```

`~/.local/bin` is only an example: use any directory on your `PATH`.

## Make a package, for the background server

`jjcn --daemon` runs sessions in a shared background server (see
[The background server](./getting-started.md#the-background-server)), and that server installs
itself from a complete package, not from a lone binary. If you want it, build a package from the
repository's root and link its entrypoint in place of the binary:

```shell
CODEX_REPO_ROOT=$PWD python3 scripts/build_codex_package.py --target <TARGET> --cargo-profile release \
  --entrypoint-bin codex-rs/target/release/jjcn --code-mode-host-bin codex-rs/target/release/codex-code-mode-host \
  --rg-bin "$(command -v rg)" --package-dir <PACKAGE_DIR> --force
ln -s <PACKAGE_DIR>/bin/codex ~/.local/bin/jjcn
```

- `<TARGET>` is your platform's target triple, such as `x86_64-unknown-linux-gnu` or
  `aarch64-apple-darwin`. `rustc -vV` prints it on the line `host:`.
- `<PACKAGE_DIR>` is any directory of yours.
- Inside the package the entrypoint is named `codex`; it is jjcn. The link gives it the name `jjcn`.
  `~/.local/bin` is only an example: use any directory on your `PATH`.
- On Linux the package also builds `bwrap`, which needs libcap's headers. To use your system's
  bubblewrap instead, add `--bwrap-bin "$(command -v bwrap)"`.

The first `jjcn --daemon` then installs and starts the server.

### Building the Linux package in a container

With podman or docker and nothing else installed, from Linux or from macOS (where the engine's
virtual machine has to be running: `podman machine start`):

```shell
scripts/build-linux-package.sh
ln -s "$PWD/codex-rs/target/linux-<ARCH>/package/bin/codex" ~/.local/bin/jjcn
```

`<ARCH>` is `x86_64` or `aarch64`, the machine's by default. `scripts/build-linux-package.sh --help`
lists the options: the architecture, `--profile release`, and where the build and the package go.

## After you change or update the source

Build again. If you use the background server, package again too, then tell the running server
to take the new build:

```shell
jjcn app-server daemon update --from-cli
```

`jjcn update` does not do this: jjcn has no updater of its own.

## Checking your build

```shell
jjcn --version
jjcn doctor
```

`jjcn doctor` checks the installation, the configuration, the sign-in and the connection. Next:
[Getting started](./getting-started.md).

## Working on the code

From `codex-rs`, with [`just`](https://github.com/casey/just) installed (`cargo install --locked just`):

```shell
cargo run --bin jjcn -- "<PROMPT>"               # run the interface from the source tree
just fmt                                        # format
just fix -p <CRATE>                             # lints, with fixes, for one crate
just test -p <CRATE>                            # one crate's tests (needs cargo-nextest)
```

`just test` without a crate runs everything, which takes long; run the crate you changed.
The tests read Claude Code's configuration as the program does, so `just test` gives them an
empty home directory and sets `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`: run through `cargo` directly,
they see your own `~/.claude` and some fail.

## Logging

jjcn honours `RUST_LOG` for what it logs. The interface keeps its diagnostics in bounded local
stores; to get a plain-text log file for one run, name a directory:

```shell
jjcn -c log_dir=<LOG_DIR>
tail -F <LOG_DIR>/codex-tui.log
```

`jjcn exec` logs errors only by default and prints them inline, so there is no file to watch.
