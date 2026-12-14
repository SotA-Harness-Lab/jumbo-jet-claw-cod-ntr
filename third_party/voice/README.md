# Native audio libraries for voice

Builds the GStreamer libraries that the voice helper
([`codex-voice-host`](../../codex-rs/voice-host/README.md)) links and loads, from pinned sources, and
prepares them for a package. An ordinary build of `ccn` does not need them.

`sources.json` pins the version, URL and SHA-256 of 11 archives:

| Purpose | Sources |
| --- | --- |
| GStreamer and its plugins | `gstreamer`, `gst-plugins-base`, `gst-plugins-good` |
| Libraries they need | `glib`, `libffi`, `pcre2`, `zlib`, `proxy-libintl` |
| Audio codec | `opus` |
| Build tools | `meson`, `ninja` |

Every script here needs Python 3.12 or newer, and every output directory must be new. The commands
run from the repository's root, on the platform they build for: `<TARGET>` is `aarch64` or `x86_64`
with `-apple-darwin` or `-unknown-linux-gnu`.

## Build the libraries

Download the archives under the names the manifest gives them:

```sh
jq -r '.sources[] | "\(.url) \(.archive)"' third_party/voice/sources.json |
  while read -r url archive; do curl -fL -o "<ARCHIVES_DIR>/$archive" "$url"; done
```

Build them with the tools already on the machine, each given by its path:

```sh
python3 third_party/voice/build_native.py \
  --archives <ARCHIVES_DIR> --output <BUILD_DIR> --target <TARGET> \
  --cc <CC> --cxx <CXX> --cmake <CMAKE> --make <MAKE> \
  --pkg-config <PKG_CONFIG> --shell <BASH>
```

| Option | Meaning |
| --- | --- |
| `--deployment-target <VERSION>` | Oldest macOS the libraries run on. Required on macOS. |
| `--ar <FILE>`, `--ranlib <FILE>` | Archiver and ranlib to use. |
| `--c-flag=<FLAG>`, `--cxx-flag=<FLAG>`, `--link-flag=<FLAG>` | Extra flags, without whitespace; repeat for several. Flags in the environment are ignored. |
| `--jobs <N>` | Parallel jobs (default 8). |

The libraries are in `<BUILD_DIR>/prefix/`, with a log per step beside it. `built.json` is written only
when every step succeeds; after a failure, start again in a new directory.

`prepare_sources.py --archives <ARCHIVES_DIR> --output <SOURCES_DIR>` only verifies and unpacks the
sources.

## Prepare the runtime and the SDK

```sh
tar -C <BUILD_DIR>/prefix -cf <PREFIX_TAR> .
echo "STABLE_GIT_COMMIT $(git rev-parse HEAD)" > <STATUS_FILE>
python3 third_party/voice/prepare_built_runtime.py \
  --prefix <PREFIX_TAR> --build-receipt <BUILD_DIR>/built.json \
  --status <STATUS_FILE> --target <TARGET> \
  --output <RUNTIME_DIR> --sdk-output <SDK_DIR>
```

- `<RUNTIME_DIR>` holds the seven plugins voice uses, the libraries they need, and `runtime.json`,
  which lists them with their hashes. A library that depends on anything but these and the system's
  own is refused. On macOS the copies are signed ad hoc, which needs Xcode's command line tools.
- `<SDK_DIR>` holds the headers, libraries and pkg-config files to link against, listed in `sdk.json`.
  It is never packaged.

The hashes show that files are the ones this build made, not who made them.

## Build the helper and the package

Link the helper against the SDK, with a run path that leads to the packaged `lib` directory. On Linux:

```sh
cd codex-rs
PKG_CONFIG_PATH=<SDK_DIR>/lib/pkgconfig STABLE_GIT_COMMIT=$(git rev-parse HEAD) \
  RUSTFLAGS='-C link-arg=-Wl,-rpath,$ORIGIN/../lib' \
  cargo build --release -p codex-voice-host
```

On macOS the run path is `@loader_path/../lib`, and the helper has to name the libraries as
`@rpath/<NAME>`, as they are named in `<RUNTIME_DIR>`; `otool -L` shows the names.

`assemble_package.py` then adds the helper and `<RUNTIME_DIR>` to a package:
see [its README](../../codex-rs/voice-host/README.md#package-layout).

For a runtime that is to be released, work on a copy, sign its libraries, and seal it:

```sh
python3 third_party/voice/release_runtime.py stage --target <TARGET> --source <RUNTIME_DIR> --output <RELEASE_DIR>
python3 third_party/voice/release_runtime.py seal --target <TARGET> --output <RELEASE_DIR>
```

`seal` records the hashes of the signed files and marks `runtime.json` as a public release.
[`NOTICE.md`](NOTICE.md) lists the licences that go with the libraries.

## Windows libraries

`ccn` is built for macOS and Linux only, but the same scripts build and prepare the libraries on
Windows for `aarch64-pc-windows-msvc` and `x86_64-pc-windows-msvc`.

`build_native.py` runs in a Visual Studio environment (`INCLUDE` and `LIB` set) with Cygwin's `make`,
`bash`, `cygpath` and `automake-1.18`, a native Windows `pkgconf`, and NMake as `--bootstrap-make`. It
takes no `--ar`, `--ranlib` or extra flags. `--windows-build-inputs <JSON_FILE>` uses exactly the
tools a file names instead of those on `PATH`:

| Key | Value |
| --- | --- |
| `schemaVersion`, `target` | `1`, and the target triple. |
| `systemRoot` | The Windows directory. |
| `INCLUDE`, `LIB` | Lists of absolute directories. |
| `tools` | Absolute paths of `cc`, `cxx`, `link`, `lib`, `dumpbin`, `assembler`, `rc`, `mt`, `cmake`, `bootstrap_make`, `make`, `shell`, `cygpath`, `automake`, `pkg_config` and `python`. |

The Cygwin packages are pinned in `.github/scripts/voice-cygwin-snapshot.json`, which names the archive
to download from the `openai/codex` release of its `tag`. `.github/scripts/voice-cygwin-inputs.py`
verifies and unpacks it for an offline Cygwin installation, and compares what `cygcheck -cd` lists
afterwards with the snapshot:

```sh
python3 .github/scripts/voice-cygwin-inputs.py extract --archive <ARCHIVE> --directory <CACHE_DIR>
python3 .github/scripts/voice-cygwin-inputs.py check-installed --inventory <CYGCHECK_OUTPUT>
```

The prepared libraries need `VCRUNTIME140.dll`. `windows_crt.py --root <RELEASE_DIR> --target <TARGET>
--helper <HELPER_EXE>` downloads the pinned copy into a staged runtime before it is sealed; it needs
`dumpbin` and a helper built for Windows, which this repository does not provide.

## Tests

```sh
python3 -m unittest discover -s third_party/voice -p 'test_*.py'
python3 .github/scripts/test_voice_cygwin_inputs.py
```

The Linux runtime tests need a C compiler and `patchelf`. Tests of another platform are skipped.
