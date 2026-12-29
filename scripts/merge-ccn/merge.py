#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Merges ccn's main into jjcn's, with ccn's names taken to jjcn's.

scripts/merge-ccn/merge.py [<REF>] [-m <MESSAGE>]

Runs git merge --no-ff --no-commit <REF> (ccn/main by default). The merge driver (install.sh) renames
in files both sides changed; Git takes a file only ccn changed as ccn has it, without the driver, so
this script then renames in every file ccn changed or added that is not left in conflict, and moves
the CLI's new snapshot files to jjcn's names (renames.py). Each replacement is logged in
<git dir>/merge-ccn/renames.log. The merge is left uncommitted: resolve what conflicts, check the
log against the diff, and commit (with -m, the message is prepared for that commit).
"""

import argparse
import os
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from renames import log_changes, rename, rename_path  # noqa: E402


def git(*args, check=True):
    return subprocess.run(["git", *args], capture_output=True, text=True, check=check).stdout


def lines(text):
    return [line for line in text.split("\n") if line]


def with_driver(paths):
    """The paths whose merge attribute is this driver's (not the encrypted CLAUDE.md's, say)."""
    if not paths:
        return set()
    out = subprocess.run(
        ["git", "check-attr", "-z", "--stdin", "merge"],
        input="\0".join(paths) + "\0", capture_output=True, text=True, check=True,
    ).stdout.split("\0")
    return {out[i] for i in range(0, len(out) - 2, 3) if out[i + 2] == "ccn-rename"}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("ref", nargs="?", default="ccn/main")
    parser.add_argument("-m", "--message")
    args = parser.parse_args()

    os.chdir(git("rev-parse", "--show-toplevel").strip())
    if not git("config", "--get", "merge.ccn-rename.driver", check=False).strip():
        sys.exit("merge-ccn: the merge driver is not set up; run scripts/merge-ccn/install.sh")
    base = git("merge-base", "HEAD", args.ref).strip()
    merge = ["git", "merge", "--no-ff", "--no-commit", args.ref]
    if args.message:
        merge += ["-m", args.message]
    merged = subprocess.run(merge)
    if merged.returncode not in (0, 1):
        sys.exit(merged.returncode)

    conflicted = set(lines(git("diff", "--name-only", "--diff-filter=U")))
    changed = [
        (status, paths[-1])
        for status, *paths in (
            entry.split("\t")
            for entry in lines(
                git("diff", "--name-status", "-M", "--diff-filter=AMR", base, args.ref)
            )
        )
    ]
    driven = with_driver([path for _, path in changed])
    moved, renamed_lines, skipped = [], 0, []
    for status, path in changed:
        if path not in driven:
            continue
        if path in conflicted:
            skipped.append(path)
            continue
        target = rename_path(path)
        if target != path and os.path.isfile(target) and not os.path.exists(path):
            # jjcn keeps this file under its own name, and Git carried ccn's change there.
            path = target
        elif target != path and status == "A" and os.path.isfile(path):
            git("mv", path, target)
            moved.append((path, target))
            path = target
        if not os.path.isfile(path):
            continue
        with open(path, "rb") as file:
            data = file.read()
        if b"\0" in data:
            continue
        try:
            text = data.decode()
        except UnicodeDecodeError:
            continue
        new, changes = rename(text)
        if changes:
            with open(path, "w", newline="") as file:
                file.write(new)
            git("add", "--", path)
            log_changes(path, [("merged", *change) for change in changes])
            renamed_lines += len(changes)

    print(f"merge-ccn: {renamed_lines} lines renamed in the files only ccn changed; "
          f"{len(moved)} files moved")
    for old, new in moved:
        print(f"  {old} -> {new}")
    if skipped:
        print("merge-ccn: left in conflict, rename by hand once resolved if needed:")
        for path in skipped:
            print(f"  {path}")
    log = os.path.join(git("rev-parse", "--git-common-dir").strip(), "merge-ccn", "renames.log")
    print(f'merge-ccn: replacements logged in "{log}"; the merge is not committed yet')
    return 1 if conflicted else 0


if __name__ == "__main__":
    sys.exit(main())
