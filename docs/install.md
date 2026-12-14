# Installing and building

ccn has no release yet: you build it from source. It builds for macOS and Linux; Windows is not
supported (WSL2 counts as Linux).

## What you need

| Requirement | Details |
| --- | --- |
| Rust | Installed through [rustup](https://rustup.rs), which fetches the right toolchain on the first build. |
| Git, Python 3 | To clone the repository, and to make the package. |
| ripgrep (`rg`) | Goes into the package, for searching files. |
| Linux only: bubblewrap | The sandbox uses it. Install your system's `bubblewrap` package, or libcap's headers to build the copy that comes with the source. |
| For the container build only: podman or docker | See [Building the Linux package in a container](#building-the-linux-package-in-a-container). |

## Build

```shell
git clone https://github.com/lutianyu2001/claw-cod-ntr.git
cd claw-cod-ntr/codex-rs
eval "$(bash ../scripts/fetch-rusty-v8.sh)"
cargo build --release -p codex-cli --bin ccn
cargo build --release -p codex-code-mode-host
```

The `eval` line downloads a prebuilt V8 into `${XDG_CACHE_HOME:-~/.cache}/codex-rusty-v8` and points
the build at it. Without it the build compiles V8 from source, which takes far longer.

The result is `codex-rs/target/release/ccn`. This binary alone runs only as `ccn --no-daemon`
(see [The background server](./getting-started.md#the-background-server)).

## Make a package and put it on your PATH

ccn's background server installs itself from a complete package. Build one from the repository's root
and link its entrypoint:

```shell
CODEX_REPO_ROOT=$PWD python3 scripts/build_codex_package.py --target <TARGET> --cargo-profile release \
  --entrypoint-bin codex-rs/target/release/ccn --code-mode-host-bin codex-rs/target/release/codex-code-mode-host \
  --rg-bin "$(command -v rg)" --package-dir <PACKAGE_DIR> --force
ln -s <PACKAGE_DIR>/bin/codex ~/.local/bin/ccn
```

- `<TARGET>` is your platform's target triple, such as `x86_64-unknown-linux-gnu` or
  `aarch64-apple-darwin`. `rustc -vV` prints it on the line `host:`.
- `<PACKAGE_DIR>` is a new or empty directory; `--force` deletes whatever is in it first.
- The entrypoint inside the package is named `codex`. `~/.local/bin` is only an example: use any
  directory on your `PATH`.
- The script also compiles `codex-exec-server` and, on Linux, `bwrap`. To use your system's bubblewrap
  instead, add `--bwrap-bin "$(command -v bwrap)"`.

The first `ccn` then installs and starts the server.

### Building the Linux package in a container

With podman or docker and nothing else installed, from Linux or from macOS (where the engine's
virtual machine has to be running: `podman machine start`):

```shell
scripts/build-linux-package.sh
ln -s "$PWD/codex-rs/target/linux-<ARCH>/package/bin/codex" ~/.local/bin/ccn
```

| Option | Default | Meaning |
| --- | --- | --- |
| `--arch <ARCH>` | the machine's | `x86_64` or `aarch64`. Another architecture than the machine's builds many times slower. |
| `--profile <PROFILE>` | `dev-small` | The Cargo profile. `dev-small` builds quickest, `release` is optimized. |
| `--build-dir <DIR>` | `codex-rs/target/linux-<ARCH>` | Where the build output is kept between builds. |
| `--package-dir <DIR>` | `<BUILD_DIR>/package` | Where the package goes. Each build replaces it. |
| `--engine <ENGINE>` | `podman` if installed, else `docker` | The container engine. |

On macOS, give the engine's virtual machine at least 8 GiB of memory.

## After you change or update the source

Build and package again, then tell the running server to take the new build:

```shell
ccn app-server daemon update --from-cli
```

`ccn update` does not do this: ccn has no updater of its own.

## Checking your build

```shell
ccn --version
ccn doctor
```

Next: [Getting started](./getting-started.md).

## Working on the code

From `codex-rs`, with [`just`](https://github.com/casey/just) installed (`cargo install --locked just`):

```shell
cargo run --bin ccn -- --no-daemon "<PROMPT>"   # run the interface from the source tree
just fmt                                        # format
just fix -p <CRATE>                             # lints, with fixes, for one crate
just test -p <CRATE>                            # one crate's tests (needs cargo-nextest)
```

`just test` without a crate runs every test, which takes long.

## Logging

`RUST_LOG` sets what ccn logs. To get the interface's log as a text file for one run, name a
directory:

```shell
ccn -c log_dir=<LOG_DIR>
tail -F <LOG_DIR>/codex-tui.log
```

`ccn exec` prints its log to standard error, errors only by default.
