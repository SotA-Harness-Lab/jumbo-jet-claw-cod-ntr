#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0

# Builds ccn's Linux package (the `ccn` entrypoint with the code-mode host, the exec server,
# bwrap and ripgrep) inside a Linux container, so that it can be built from macOS or from a
# Linux machine without the build dependencies installed. Needs podman or docker.
#
#   scripts/build-linux-package.sh
#   ln -s <PACKAGE_DIR>/bin/codex ~/.local/bin/ccn
#
# Usage: build-linux-package.sh [--arch x86_64|aarch64] [--profile <PROFILE>]
#                               [--build-dir <DIR>] [--package-dir <DIR>] [--engine podman|docker]
#   --arch         The package's architecture; the machine's by default. Another architecture
#                  runs the container emulated, which is many times slower.
#   --profile      The Cargo profile: `dev-small` (the default: no optimisation, no symbols,
#                  the quickest build) or `release`.
#   --build-dir    Where Cargo's build output, its registry and the prebuilt V8 are kept between
#                  builds; `codex-rs/target/linux-<arch>` by default.
#   --package-dir  The package made; `<build-dir>/package` by default. Replaced on each build.
#   --engine       The container engine; podman if it is installed, else docker.
#
# The image is built on first use from `scripts/linux-build/Containerfile` and named after the
# Rust toolchain and the Containerfile, so a change to either builds a new one. On macOS the
# engine runs in a virtual machine (`podman machine start`); its memory limits how many
# crates compile at once, so give it at least 8 GiB.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
arch=""
profile="dev-small"
build_dir=""
package_dir=""
engine=""

die() {
  echo "build-linux-package: $*" >&2
  exit 1
}

while (($#)); do
  case "$1" in
    --arch | --profile | --build-dir | --package-dir | --engine)
      (($# >= 2)) || die "\`$1\` needs a value"
      case "$1" in
        --arch) arch="$2" ;;
        --profile) profile="$2" ;;
        --build-dir) build_dir="$2" ;;
        --package-dir) package_dir="$2" ;;
        --engine) engine="$2" ;;
      esac
      shift 2
      ;;
    -h | --help)
      sed -n '5,/^set -euo/p' "${BASH_SOURCE[0]}" | sed '$d; s/^# \{0,1\}//'
      exit 0
      ;;
    *) die "unknown argument \`$1\` (see \`--help\`)" ;;
  esac
done

if [[ -z "$arch" ]]; then
  case "$(uname -m)" in
    x86_64 | amd64) arch="x86_64" ;;
    arm64 | aarch64) arch="aarch64" ;;
    *) die "unknown machine \`$(uname -m)\`; pass \`--arch\`" ;;
  esac
fi
case "$arch" in
  x86_64) platform="linux/amd64" ;;
  aarch64) platform="linux/arm64" ;;
  *) die "\`--arch\` is \`x86_64\` or \`aarch64\`, not \`$arch\`" ;;
esac
target="$arch-unknown-linux-gnu"

if [[ -z "$engine" ]]; then
  if command -v podman > /dev/null; then
    engine="podman"
  elif command -v docker > /dev/null; then
    engine="docker"
  else
    die "needs podman or docker"
  fi
fi
command -v "$engine" > /dev/null || die "\`$engine\` is not installed"
if ! "$engine" info > /dev/null 2>&1 < /dev/null; then
  hint=""
  [[ "$(uname -s)" == Darwin && "$engine" == podman ]] && hint=" (start its virtual machine: \`podman machine start\`)"
  die "\`$engine\` is not running$hint"
fi

toolchain="$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$repo_root/codex-rs/rust-toolchain.toml")"
[[ -n "$toolchain" ]] || die "no channel in \`codex-rs/rust-toolchain.toml\`"
containerfile="$repo_root/scripts/linux-build/Containerfile"
digest="$( (sha256sum 2> /dev/null || shasum -a 256) < "$containerfile" | cut -c1-12)"
image="localhost/ccn-linux-build:rust-$toolchain-$digest-$arch"

build_dir="${build_dir:-$repo_root/codex-rs/target/linux-$arch}"
mkdir -p "$build_dir"
build_dir="$(cd "$build_dir" && pwd)"
package_dir="${package_dir:-$build_dir/package}"
mkdir -p "$(dirname "$package_dir")"
package_parent="$(cd "$(dirname "$package_dir")" && pwd)"
package_name="$(basename "$package_dir")"

if ! "$engine" image inspect "$image" > /dev/null 2>&1 < /dev/null; then
  echo "=== building the image \`$image\`"
  "$engine" build --platform "$platform" --build-arg "RUST_TOOLCHAIN=$toolchain" \
    -t "$image" -f "$containerfile" "$repo_root/scripts/linux-build" < /dev/null
fi

# Rootless podman maps the container's root to the user who runs it; docker runs as root,
# so the container takes the user's ids there, and the files it writes stay the user's.
user_args=()
if [[ "$engine" == docker ]]; then
  user_args=(--user "$(id -u):$(id -g)" -e HOME=/tmp)
fi

echo "=== building \`$target\` (\`$profile\`) into \`$package_dir\`"
# The command is expanded in the container, from the variables passed with -e.
# shellcheck disable=SC2016
"$engine" run --rm --platform "$platform" ${user_args[@]+"${user_args[@]}"} \
  -v "$repo_root:/src" -v "$build_dir:/build" -v "$package_parent:/out" \
  -e CARGO_TARGET_DIR=/build/cargo-target -e CARGO_HOME=/build/cargo-home \
  -e CARGO_INCREMENTAL=0 -e PYTHONDONTWRITEBYTECODE=1 -e CODEX_REPO_ROOT=/src \
  -e TARGET="$target" -e PROFILE="$profile" -e PACKAGE="/out/$package_name" \
  -w /src "$image" bash -euo pipefail -c '
    eval "$(bash scripts/fetch-rusty-v8.sh "$TARGET" /build/v8)"
    python3 scripts/build_codex_package.py --target "$TARGET" --cargo-profile "$PROFILE" \
      --package-dir "$PACKAGE" --force
  ' < /dev/null

echo "=== done: \`$package_dir\`"
echo "Put it on your \`PATH\` with: ln -s $package_dir/bin/codex ~/.local/bin/ccn"
