#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Git merge driver for merging upstream into ccn's main: ccn's tr! wraps carried over first.

merge-driver.py BASE OURS THEIRS MARKER_SIZE PATH

Carries the lines where ccn only added tr! over to the common ancestor and upstream's side
(carry_tr.py), then merges with git merge-file. A file where nothing is carried merges exactly as
without the driver; binary files are left as ours and reported as a conflict, as Git does. Every
carried line is appended to <git dir>/merge-upstream/carried.log. install.sh sets it up.
"""

import datetime
import os
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from carry_tr import carry_wraps  # noqa: E402


def read(path):
    with open(path, "rb") as file:
        return file.read()


def conflict_style():
    out = subprocess.run(
        ["git", "config", "--get", "merge.conflictStyle"], capture_output=True, text=True
    )
    style = out.stdout.strip()
    return [f"--{style}"] if style in ("diff3", "zdiff3") else []


def log(path, carried):
    out = subprocess.run(
        ["git", "rev-parse", "--git-common-dir"], capture_output=True, text=True, check=True
    )
    directory = os.path.join(os.path.abspath(out.stdout.strip()), "merge-upstream")
    os.makedirs(directory, exist_ok=True)
    stamp = datetime.datetime.now().isoformat(timespec="seconds")
    with open(os.path.join(directory, "carried.log"), 'a') as file:
        for line, before, after in carried:
            file.write(f"{stamp}\t{path}\t{line}\t{before.strip()}\t=>\t{after.strip()}\n")


def main(argv):
    if len(argv) != 6:
        print(__doc__, file=sys.stderr)
        return 2
    base, ours, theirs, marker_size, path = argv[1:]
    sides = [read(base), read(ours), read(theirs)]
    if any(b'\0' in side for side in sides):
        print(f'merge-upstream: "{path}" is binary; ours kept', file=sys.stderr)
        return 1
    try:
        texts = [side.decode().splitlines(keepends=True) for side in sides]
    except UnicodeDecodeError:
        texts = None
    with tempfile.TemporaryDirectory() as scratch:
        if texts is not None:
            new_base, new_theirs, carried = carry_wraps(*texts)
            if carried:
                base = os.path.join(scratch, "base")
                theirs = os.path.join(scratch, "theirs")
                for target, lines in ((base, new_base), (theirs, new_theirs)):
                    with open(target, 'w', newline="") as file:
                        file.writelines(lines)
                log(path, carried)
        result = subprocess.run(
            ["git", "merge-file", f"--marker-size={marker_size}", *conflict_style(),
             "-L", "ccn", "-L", "base", "-L", "upstream", ours, base, theirs]
        )
    if result.returncode < 0 or result.returncode > 127:
        print(f'merge-upstream: `git merge-file` failed on "{path}"', file=sys.stderr)
        return 2
    return 1 if result.returncode else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
