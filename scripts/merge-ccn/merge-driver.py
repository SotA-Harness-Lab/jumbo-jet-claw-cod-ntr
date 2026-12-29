#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Git merge driver for merging ccn's main into jjcn's.

merge-driver.py BASE OURS THEIRS MARKER_SIZE PATH

Renames ccn's names to jjcn's (renames.py) in the common ancestor and in the other side, then
merges them into ours with git merge-file. A line ccn changed only by keeping its own name no longer
conflicts, and a new line of ccn's arrives with jjcn's names. Every replacement is appended to
<git dir>/merge-ccn/renames.log, to be checked against the merge's diff. Text without any of ccn's
names merges exactly as without the driver; binary files are left as ours and reported as a
conflict, as Git does. install.sh sets it up.
"""

import os
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from renames import log_changes, rename  # noqa: E402


def read(path):
    with open(path, "rb") as file:
        return file.read()


def conflict_style():
    out = subprocess.run(
        ["git", "config", "--get", "merge.conflictStyle"], capture_output=True, text=True
    )
    style = out.stdout.strip()
    return [f"--{style}"] if style in ("diff3", "zdiff3") else []


def merge_renamed(base, ours, theirs, marker_size, path):
    base_bytes, theirs_bytes = read(base), read(theirs)
    if b"\0" in base_bytes or b"\0" in theirs_bytes or b"\0" in read(ours):
        print(f'merge-ccn: "{path}" is binary; ours kept', file=sys.stderr)
        return 1
    try:
        base_text, theirs_text = base_bytes.decode(), theirs_bytes.decode()
    except UnicodeDecodeError:
        base_text = theirs_text = None
    log = []
    if base_text is not None:
        base_text, base_changes = rename(base_text)
        theirs_text, theirs_changes = rename(theirs_text)
        log = [("base", *change) for change in base_changes]
        log += [("ccn", *change) for change in theirs_changes]
    with tempfile.TemporaryDirectory() as scratch:
        if log:
            base = os.path.join(scratch, "base")
            theirs = os.path.join(scratch, "theirs")
            with open(base, "w", newline="") as file:
                file.write(base_text)
            with open(theirs, "w", newline="") as file:
                file.write(theirs_text)
            log_changes(path, log)
        result = subprocess.run(
            ["git", "merge-file", f"--marker-size={marker_size}", *conflict_style(),
             "-L", "jjcn", "-L", "base", "-L", "ccn", ours, base, theirs]
        )
    if result.returncode < 0 or result.returncode > 127:
        print(f'merge-ccn: `git merge-file` failed on "{path}"', file=sys.stderr)
        return 2
    return 1 if result.returncode else 0


def main(argv):
    if len(argv) != 6:
        print(__doc__, file=sys.stderr)
        return 2
    return merge_renamed(*argv[1:])


if __name__ == "__main__":
    sys.exit(main(sys.argv))
