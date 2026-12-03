# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""The names jjcn gives what ccn calls ccn: its binary, its background server's directories.

Only these are renamed. The name of the fork's settings file (ccn-config.toml), its environment
variables (CCN_*), its temporary files (ccn-rg, ccn-webfetch, ...) and the prose that speaks of
ccn stay as ccn has them.
"""

import datetime
import os
import re
import subprocess

# The subcommands a message can name after the command.
SUBCOMMANDS = (
    "login logout exec resume fork mcp update features doctor sandbox app-server plugin review agents "
    "archive unarchive delete completion debug execpolicy cloud apply queue migrate-nfs-db "
    "migrate-rollouts remote-control tcp-tunnel exec-server git-credential"
).replace("-", r"\-").split()

RENAMES = [
    # The background server's directories and sockets.
    (re.compile(r"\bccn-app-server-(daemon|control)\b"), r"jjcn-app-server-\1"),
    # The binary, as tests, scripts and docs name it.
    (re.compile(r'\bcargo_bin\("ccn"\)'), 'cargo_bin("jjcn")'),
    (re.compile(r'\bcargo_bin="ccn"'), 'cargo_bin="jjcn"'),
    (re.compile(r"--bin ccn\b"), "--bin jjcn"),
    (re.compile(r"\btarget/(debug|release)/ccn\b"), r"target/\1/jjcn"),
    (re.compile(r"\.local/bin/ccn\b"), ".local/bin/jjcn"),
    (re.compile(r"\bUsage: ccn\b"), "Usage: jjcn"),
    (re.compile(r"\bccn \[OPTIONS\]"), "jjcn [OPTIONS]"),
    (re.compile(r'^(name|default-run) = "ccn"$', re.M), r'\1 = "jjcn"'),
    (re.compile(r'\b(bin_name|let name) = "ccn"'), r'\1 = "jjcn"'),
    (re.compile(r'shutdown_event\("ccn"'), 'shutdown_event("jjcn"'),
    (re.compile(r'\["ccn", "codex-'), '["jjcn", "codex-'),
    (re.compile(r"\bthe ccn binary\b"), "the jjcn binary"),
    (re.compile(r"_the_ccn_binary\b"), "_the_jjcn_binary"),
    (re.compile(r"`ccn app-server\b"), "`jjcn app-server"),
    (re.compile(r"\b(the generic|the|binary is) `ccn`"), r"\1 `jjcn`"),
    (re.compile(r"\bBuilds ccn's\b"), "Builds jjcn's"),
    # The command in the program's own messages: `ccn login`, `ccn resume --last`, a command line
    # built from its parts.
    (re.compile(r"(?<![\w./_-])ccn (?=(?:%s)\b|--|-c\b|-m\b)" % "|".join(SUBCOMMANDS)), "jjcn "),
    (re.compile(r"`ccn`(?= to | again|\.)"), "`jjcn`"),
    (re.compile(r'vec!\["ccn"\.to_string\(\)'), 'vec!["jjcn".to_string()'),
    (re.compile(r"`ccn \{"), "`jjcn {"),
    # The same after a colour code, written as an escape in source, as the character, or as a
    # snapshot spells it.
    (re.compile(r"((?:\\u\{1b\}|\x1b|<ESC>)\[[0-9;]*m)ccn (?=(?:%s)\b|--)" % "|".join(SUBCOMMANDS)), r"\1jjcn "),
    # Snapshot files of the CLI crate, named after its binary.
    (re.compile(r"\bsnapshots/ccn__"), "snapshots/jjcn__"),
]


def rename_path(path):
    """The path jjcn keeps a file of ccn's at: its CLI snapshots are named after the binary."""
    directory, _, name = path.rpartition("/")
    if directory.endswith("snapshots") and name.startswith("ccn__"):
        return f"{directory}/jjcn__{name[len('ccn__'):]}"
    return path


def rename(text):
    """The text with ccn's names replaced by jjcn's, and each replacement as (line, before, after)."""
    changes = []
    lines = text.split("\n")
    for index, line in enumerate(lines):
        new = line
        for pattern, replacement in RENAMES:
            new = pattern.sub(replacement, new)
        if new != line:
            changes.append((index + 1, line, new))
            lines[index] = new
    return "\n".join(lines), changes


def log_changes(path, changes):
    """Appends replacements, as (side, line, before, after), to <git dir>/merge-ccn/renames.log."""
    out = subprocess.run(
        ["git", "rev-parse", "--git-common-dir"], capture_output=True, text=True, check=True
    )
    directory = os.path.join(os.path.abspath(out.stdout.strip()), "merge-ccn")
    os.makedirs(directory, exist_ok=True)
    stamp = datetime.datetime.now().isoformat(timespec="seconds")
    with open(os.path.join(directory, "renames.log"), "a") as file:
        for side, line, before, after in changes:
            file.write(f"{stamp}\t{path}\t{side}:{line}\t{before.strip()}\t=>\t{after.strip()}\n")
