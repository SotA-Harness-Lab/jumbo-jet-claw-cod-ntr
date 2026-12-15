# Native voice libraries

Builds the GStreamer libraries that the voice helper
([`codex-voice-host`](../../codex-rs/voice-host/README.md)) links and loads, from
pinned sources, and prepares them for a package. An ordinary build of `jjcn`
does not need them.

`sources.json` records the versions, URLs and SHA-256 digests of 11 archives:

| Purpose | Sources |
| --- | --- |
| GStreamer framework and plugin sources | `gstreamer`, `gst-plugins-base`, `gst-plugins-good` |
| Supporting native libraries | `glib`, `libffi`, `pcre2`, `zlib`, `proxy-libintl` |
| Audio codec | `opus` |
| Build tools, not runtime libraries | `meson`, `ninja` |

GLib also includes `gvdb` in its archive; it is recorded without a separate fetch.
These inputs do not include the complete platform toolchain for native builds.

The scripts need Python 3.12 or newer and run from the repository's root. Download
the archives under the names the manifest gives them:

```sh
jq -r '.sources[] | "\(.url) \(.archive)"' third_party/voice/sources.json |
  while read -r url archive; do curl -fL -o "<ARCHIVES_DIR>/$archive" "$url"; done
```

`build_native.py`, below, verifies and unpacks them itself. To do only that, and to
run the scripts' tests:

```sh
python3 third_party/voice/prepare_sources.py --archives <ARCHIVES_DIR> --output <NEW_SOURCES_DIR>
python3 -m unittest discover -s third_party/voice -p 'test_*.py'
```

The adapter verifies archive digests and bounds, then extracts with Python's
`tarfile` data filter. It preserves links where supported and copies their archive
targets when link creation is unavailable. It refuses an
existing output directory and cleans up incomplete output. `prepared.json` records
successful preparation, not the integrity of later edits to the extracted tree.

Checksums establish input identity, not security or license approval. The voice
helper's Rust `opus` crate builds an Opus of its own, apart from this one.

## Native development inputs

`prepare_built_runtime.py --sdk-output`, below, exports an SDK from the inspected
prefix. It contains headers (including the target's GLib configuration), development
library names, import/static libraries and pkg-config metadata. `sdk.json`
records the target, source commit, pinned manifest and every exported file hash.
Shared-library bytes must match the native inspection receipt; other development
files are hashed during export. This is provenance, not an authenticity check.

Meson generates relocatable pkg-config metadata using its standard option.
Put the SDK's `lib/pkgconfig` in `PKG_CONFIG_PATH`; the libffi/PCRE2/zlib metadata
names the build's prefix unless `pkg-config --define-prefix` is used. Only the
required native metadata is exported; capture Opus uses `opusic-sys`. Native
library loader paths are not changed by SDK export. These build inputs do not replace the
separate runtime projection and are never copied into users' packages.

The Rust GStreamer bindings also link GLib's GIO library. Its pkg-config metadata
is included in the SDK, and runtime preparation treats its loader identity as an
explicit dependency root alongside the seven plugins. GIO comes from the same
pinned GLib build; it is not another source package or a GStreamer plugin. Its
transitive imports must satisfy the same private-library and system-import checks.

## Native build recipe

```sh
python3 third_party/voice/build_native.py \
  --archives <ARCHIVES_DIR> --output <BUILD_DIR> --target <TARGET> \
  --cc <CC> --cxx <CXX> --cmake <CMAKE> --make <MAKE> \
  --pkg-config <PKG_CONFIG> --shell <BASH>
```

`<TARGET>` is `aarch64` or `x86_64` with `-apple-darwin` or `-unknown-linux-gnu`.
`build_native.py` runs the unmodified upstream build systems in a new output
directory, using the same archives. It accepts repeated `--c-flag=...`,
`--cxx-flag=...`, `--link-flag=...` and optional `--ar`/`--ranlib` inputs;
ambient flags are ignored.
Libffi uses compiler response files to preserve literal definitions through
configure, recursive Make and libtool. Response-file paths must not require shell
quoting. Its
Autoconf recipe cannot preserve flags containing whitespace; those are rejected.
Declared archiver and ranlib paths must not require shell quoting for libffi.
Specify the target and existing compiler,
CMake, make, pkg-config and shell paths explicitly. It requires a matching
native host: GNU Linux or macOS, on x64 or ARM64.

On macOS, specify the existing release deployment target with
`--deployment-target`; the host OS version is not an acceptable default.
The recipe does not install these build prerequisites or patch upstream sources.

CMake libraries use relative install runpaths (`$ORIGIN` on Linux and
`@loader_path` on Mac), with `@rpath` install names on Mac. Linux Meson links
use `$ORIGIN:$ORIGIN/..`, matching libraries in `lib/` and plugins in
`lib/gstreamer-1.0/`. Mac Meson and libffi still need packaging-time fixups;
these options do not make every Mac library relocatable at installation.

Outputs are under `prefix/`, build tools under `tools/`, and logs beside them.
`build-state.json` records completed commands and failures; `built.json` exists
only when every build/install command succeeds. Failed builds retain their logs
and must use a new output directory on retry. CMake compiler-identification logs
and the recorded tool/configuration inputs remain part of the build provenance.

The recipe disables optional plugins and Meson fallback dependency resolution,
with pkg-config restricted to this prefix. Only system ABI libraries/frameworks
may remain external; preparing the runtime checks that.

## Private macOS runtime projection

`macos_runtime.py --prefix <extracted-prefix> --receipts <receipts-directory>
--target <macOS-triple> --output <fresh-directory>` verifies the native receipt,
source manifest, per-file digests and Mach-O architecture before projecting the
seven explicit plugins and their declared library dependencies. It removes SDK
aliases and build-machine runpaths, rewrites private imports relative to each
loader, and regenerates only development ad-hoc signatures. Inputs are untouched.
The output must be new and outside the input directories; failures remove only
that new output. `runtime.json` records source and transformed file identities.
Xcode's `xcrun llvm-objdump` inspects Mach-O headers and load commands; the
preparer reads its output and enforces the package dependency policy rather than
decoding binary structures itself. `install_name_tool` still rewrites paths.
`runtime.py` owns shared receipt checks, dependency selection, verified copying,
and cleanup; each platform owns its binary format and loader changes. Output
containment uses filesystem identity, and copied bytes are checked again before
transformation so input changes cannot silently invalidate the source receipt.

`prepare_built_runtime.py`, below, writes the receipts and runs this script itself.

This is a development-only payload, not a signed distribution package or proof of
audio behavior; [Release a runtime](#release-a-runtime) says how to seal one that is
to be released. No microphone, device, plugin scanner or backend is started
by projection. Run its native relocation tests on macOS with Python 3.12 or newer.

## Private GNU Linux runtime preparation

`linux_runtime.py` takes the same prefix, receipts, target and output arguments.
It reads bounded ELF64 headers, segments and dynamic tables directly and accepts
x64/ARM64 GNU Linux libraries. The shared Python coordinator selects the seven
plugins and their declared dependencies without changing their bytes. The native
build must have emitted package-relative runpaths; older absolute paths are
rejected with a rebuild instruction. Output preserves `lib/gstreamer-1.0/` so
those relative paths remain valid. Loader audit/filter dependencies and
path-bearing imports are rejected. Native tests require Python 3.12, a C compiler
and `patchelf`; the latter constructs malformed inputs and is not needed during
preparation or shipped in the runtime. The output is development-only, uses the
host glibc, and does not establish musl or minimum-glibc support, dynamic-only
dependency closure, helper loading policy or working voice.

## Prepare a native build's output

```sh
tar -C <BUILD_DIR>/prefix -cf <PREFIX_TAR> .
echo "STABLE_GIT_COMMIT $(git rev-parse HEAD)" > <STATUS_FILE>
python3 third_party/voice/prepare_built_runtime.py \
  --prefix <PREFIX_TAR> --build-receipt <BUILD_DIR>/built.json \
  --status <STATUS_FILE> --target <TARGET> \
  --output <RUNTIME_DIR> --sdk-output <SDK_DIR>
```

`prepare_built_runtime.py` prepares a tar archive of a completed `build_native.py`
prefix using the platform inspection and preparation code above. The status file holds one line,
`STABLE_GIT_COMMIT <40-hex-commit>`, naming the build commit. The script checks
the completed build receipt, inspects the physical libraries, and prepares
verified copies. With `--sdk-output` it also exports the
development SDK from that same inspected build. These receipts describe build
inputs and inspection; they are not signatures or release approval.

It requires the same host inspection/signing tools as the platform preparer. It
does not link Rust or assemble a CLI package: those are the next steps.

## Link the helper and assemble the package

Link the helper against the SDK, with a run path that leads to the packaged `lib`
directory. On Linux:

```sh
cd codex-rs
PKG_CONFIG_PATH=<SDK_DIR>/lib/pkgconfig STABLE_GIT_COMMIT=$(git rev-parse HEAD) \
  RUSTFLAGS='-C link-arg=-Wl,-rpath,$ORIGIN/../lib' \
  cargo build --release -p codex-voice-host
```

On macOS the run path is `@loader_path/../lib`, and the helper has to name the
libraries as `@rpath/<NAME>`, as they are named in `<RUNTIME_DIR>`; `otool -L` shows
the names.

`assemble_package.py` then adds the helper and `<RUNTIME_DIR>` to a package: see
[its README](../../codex-rs/voice-host/README.md#package-layout).

## Release a runtime

Work on a copy, sign its libraries, and seal it:

```sh
python3 third_party/voice/release_runtime.py stage --target <TARGET> --source <RUNTIME_DIR> --output <RELEASE_DIR>
python3 third_party/voice/release_runtime.py seal --target <TARGET> --output <RELEASE_DIR>
```

`seal` records the hashes of the signed files and marks `runtime.json` as a public
release. [`NOTICE.md`](NOTICE.md) lists the licences that go with the libraries.
