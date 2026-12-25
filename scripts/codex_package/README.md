# Codex package builder

The implementation behind `scripts/build_codex_package.py`. Run it through `just`,
which sets `CODEX_REPO_ROOT`:

```bash
just assemble-codex-package
just assemble-codex-package --variant codex-app-server
just assemble-codex-package --target x86_64-unknown-linux-gnu
```

It builds a package directory and prints its path:

```text
.
├── codex-package.json
├── bin
│   ├── <entrypoint>
│   ├── codex-code-mode-host
│   └── codex-exec-server
├── codex-resources
│   └── bwrap                             # Linux only
└── codex-path
    └── rg
```

The entrypoint of the `codex` variant is Cargo's `jjcn` binary, named `codex` inside
the package. The `execServer` field of `codex-package.json` gives the path of the
packaged executor.

## Options

| Option | Meaning |
| --- | --- |
| `--target <TRIPLE>` | macOS or Linux Rust target. Default: the host's release target, which on Linux is musl; pass a `-gnu` target for a glibc build. |
| `--variant <NAME>` | `codex` (default) or `codex-app-server`. |
| `--package-version <VERSION>` | Version in `codex-package.json`. Default: `[workspace.package].version` of `codex-rs/Cargo.toml`. |
| `--package-dir <DIR>` | Package directory to create. Default: a new temporary directory. |
| `--archive-output <FILE>` | Also write an archive (`.tar.gz`, `.tgz`, `.tar.zst`, `.zip`); repeat for several. |
| `--force` | Replace an existing package directory or archive. |
| `--cargo <PROGRAM>` | Cargo executable (default `cargo`). |
| `--cargo-profile <PROFILE>` | Cargo profile (default `dev-small`); use `release` for release packages. |
| `--strip auto\|all\|none` | Which package binaries are stripped (default `auto`); see Stripping. |
| `--strip-tool <PROGRAM>` | Strip executable to use. |
| `--entrypoint-bin <FILE>` | Prebuilt entrypoint. |
| `--code-mode-host-bin <FILE>` | Prebuilt `codex-code-mode-host`. |
| `--exec-server-bin <FILE>` | Prebuilt `codex-exec-server`. |
| `--bwrap-bin <FILE>` | Prebuilt `bwrap` (Linux targets). |
| `--rg-bin <FILE>` | Local ripgrep executable. |

## What is built

Every binary without a prebuilt file is built in one `cargo build` command. A
package of binaries already signed or notarized takes them through the prebuilt
options, so that it holds those exact files.

Without `--rg-bin`, `rg` comes from the DotSlash manifest `scripts/codex_package/rg`. The
archive is cached under `<TMPDIR>/codex-package/<TARGET>-rg` and reused only after its recorded
size and SHA-256 digest have been verified.

## V8

When the builder compiles `codex-code-mode-host`, Cargo needs a V8 archive and its Rust bindings.
Set `RUSTY_V8_ARCHIVE` and `RUSTY_V8_SRC_BINDING_PATH` together (`scripts/fetch-rusty-v8.sh`
prints both for a prebuilt pair), or set `V8_FROM_SOURCE=1` to compile V8 from source. With neither,
the builder stops before Cargo starts and names that script. `--code-mode-host-bin` skips all of
this, even when Cargo builds other binaries.

## Stripping

On Linux and macOS the builder strips the package copies of the entrypoint, the
code-mode host and the executor. Cargo's outputs, the prebuilt inputs themselves
and third-party resources such as `bwrap` and `rg` are never changed.

| `--strip` | Stripped |
| --- | --- |
| `auto` | Binaries built here with `--cargo-profile release`. |
| `all` | Those of any profile, and prebuilt ones. This breaks a prebuilt binary's signature. |
| `none` | Nothing. |

macOS uses `xcrun strip`. Linux uses `llvm-strip`, a target-prefixed GNU strip, or
the native `strip` when the host architecture matches; for a cross build, install
`llvm-strip` or pass `--strip-tool <PROGRAM>`. A missing tool or a failed strip
fails the build.
