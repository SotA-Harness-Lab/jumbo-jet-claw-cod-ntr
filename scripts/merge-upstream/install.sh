#!/bin/bash
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
#
# Sets up this clone for merging upstream (`git merge upstream/main`): the merge driver
# `ccn-carry-tr` (`merge-driver.py`) for the TUI's Rust files, which carries the lines where ccn only
# added `tr!` over to upstream's side before merging, and rerere, so that a conflict resolved once is
# resolved the same way the next time. The driver is set in `.git/config` and the files it applies
# to in `.git/info/attributes`, between markers that a rerun replaces; nothing in the repository
# changes. `--uninstall` takes the driver out again.
set -euo pipefail

top="$(git rev-parse --show-toplevel)"
attributes="$(git rev-parse --git-common-dir)/info/attributes"
begin="# >>> merge-upstream (scripts/merge-upstream/install.sh)"
end="# <<< merge-upstream"

mkdir -p "$(dirname "$attributes")"
touch "$attributes"
# The block goes first: a later line of `.git/info/attributes` wins, so other drivers set below it
# keep their files.
rest="$(awk -v b="$begin" -v e="$end" '$0 == b { skip = 1 } !skip { print } $0 == e { skip = 0 }' "$attributes")"

if [[ "${1:-}" == "--uninstall" ]]; then
  printf '%s\n' "$rest" | sed '/./,$!d' > "$attributes"
  git config --unset-all merge.ccn-carry-tr.name || true
  git config --unset-all merge.ccn-carry-tr.driver || true
  echo "merge-upstream: removed (rerere left as it is)"
  exit 0
fi

{
  echo "$begin"
  echo "/codex-rs/tui/**/*.rs merge=ccn-carry-tr"
  echo "$end"
  if [[ -n "$rest" ]]; then printf '%s\n' "$rest"; fi
} > "$attributes.new"
mv "$attributes.new" "$attributes"

# Git runs a driver from the top of the working tree, which may be another worktree's; the
# command substitution is meant for the shell Git runs the driver in.
# shellcheck disable=SC2016
driver='python3 "$(git rev-parse --show-toplevel)/scripts/merge-upstream/merge-driver.py"'
git config merge.ccn-carry-tr.name "ccn's tr! wraps carried over to upstream's side before merging"
git config merge.ccn-carry-tr.driver "$driver %O %A %B %L %P"
git config rerere.enabled true
git config rerere.autoupdate true

echo "merge-upstream: installed in \`$top\`"
echo "  carried lines are logged in \`$(git rev-parse --git-common-dir)/merge-upstream/carried.log\`"
