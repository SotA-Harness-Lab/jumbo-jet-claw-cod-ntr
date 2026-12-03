# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Tests of the rename table: python3 -m unittest discover -s scripts/merge-ccn"""

import os
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from renames import rename, rename_path  # noqa: E402

DRIVER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "merge-driver.py")


class RenameTest(unittest.TestCase):
    def test_renames_the_binary_and_the_background_server(self):
        text = "\n".join([
            'let bin = codex_utils_cargo_bin::cargo_bin("ccn")?;',
            'home.join("ccn-app-server-daemon").join("ccn-app-server-control")',
            "cargo run --bin ccn -- exec",
            "ln -s <PACKAGE_DIR>/bin/codex ~/.local/bin/ccn",
            "./target/debug/ccn exec-server",
            '"Usage: ccn plugin marketplace add"',
            'name = "ccn"',
        ])
        renamed, changes = rename(text)
        self.assertEqual(renamed, "\n".join([
            'let bin = codex_utils_cargo_bin::cargo_bin("jjcn")?;',
            'home.join("jjcn-app-server-daemon").join("jjcn-app-server-control")',
            "cargo run --bin jjcn -- exec",
            "ln -s <PACKAGE_DIR>/bin/codex ~/.local/bin/jjcn",
            "./target/debug/jjcn exec-server",
            '"Usage: jjcn plugin marketplace add"',
            'name = "jjcn"',
        ]))
        self.assertEqual([line for line, _, _ in changes], [1, 2, 3, 4, 5, 6, 7])

    def test_renames_the_command_in_messages(self):
        text = "\n".join([
            '"Run `ccn login` to sign in, then `ccn resume --last`."',
            "/// Use `ccn mcp login <NAME>`, or ccn --help.",
            'let mut command = vec!["ccn".to_string(), "resume".to_string()];',
            'format!("`ccn {subcommand}` does not take --strict-config")',
            "Run `ccn` again.",
            '"  \\u{1b}[36mccn resume <ID>\\u{1b}[39m",',
            "  \x1b[36mccn doctor --all\x1b[39m",
            "try <ESC>[38;5;117mccn doctor<ESC>[39m",
        ])
        renamed, changes = rename(text)
        self.assertEqual(renamed, "\n".join([
            '"Run `jjcn login` to sign in, then `jjcn resume --last`."',
            "/// Use `jjcn mcp login <NAME>`, or jjcn --help.",
            'let mut command = vec!["jjcn".to_string(), "resume".to_string()];',
            'format!("`jjcn {subcommand}` does not take --strict-config")',
            "Run `jjcn` again.",
            '"  \\u{1b}[36mjjcn resume <ID>\\u{1b}[39m",',
            "  \x1b[36mjjcn doctor --all\x1b[39m",
            "try <ESC>[38;5;117mjjcn doctor<ESC>[39m",
        ]))
        self.assertEqual([line for line, _, _ in changes], [1, 2, 3, 4, 5, 6, 7, 8])

    def test_keeps_the_settings_file_variables_temporary_files_and_prose(self):
        text = "\n".join([
            "Reads `$CODEX_HOME/ccn-config.toml`.",
            'std::env::var("CCN_LANGUAGE")',
            'scratch_dir(true, "ccn-rg", key)',
            '.prefix("ccn-bash-cwd-")',
            "| Bash | ccn status | jjcn status |",
            "the repository lutianyu2001/claw-cod-ntr",
        ])
        self.assertEqual(rename(text), (text, []))

    def test_is_idempotent(self):
        once, _ = rename('cargo_bin("ccn") and ccn-app-server-daemon')
        self.assertEqual(rename(once), (once, []))

    def test_moves_only_the_cli_snapshots(self):
        self.assertEqual(
            rename_path("codex-rs/cli/src/snapshots/ccn__tests__help.snap"),
            "codex-rs/cli/src/snapshots/jjcn__tests__help.snap",
        )
        self.assertEqual(rename_path("codex-rs/cli/src/ccn__x.rs"), "codex-rs/cli/src/ccn__x.rs")


class DriverTest(unittest.TestCase):
    def merge(self, base, ours, theirs):
        with tempfile.TemporaryDirectory() as scratch:
            subprocess.run(["git", "init", "-q", scratch], check=True)
            paths = []
            for name, text in (("base", base), ("ours", ours), ("theirs", theirs)):
                path = os.path.join(scratch, name)
                with open(path, "w") as file:
                    file.write(text)
                paths.append(path)
            result = subprocess.run(
                [sys.executable, DRIVER, paths[0], paths[1], paths[2], "7", "src/x.rs"],
                cwd=scratch, capture_output=True, text=True,
            )
            with open(paths[1]) as file:
                return result.returncode, file.read()

    def test_a_line_ccn_changed_beside_a_renamed_one_merges_cleanly(self):
        base = 'let bin = cargo_bin("ccn")?;\nlet n = 1;\n'
        ours = 'let bin = cargo_bin("jjcn")?;\nlet n = 1;\n'
        theirs = 'let bin = cargo_bin("ccn")?;\nlet n = 2;\nrun(cargo_bin("ccn")?);\n'
        self.assertEqual(
            self.merge(base, ours, theirs),
            (0, 'let bin = cargo_bin("jjcn")?;\nlet n = 2;\nrun(cargo_bin("jjcn")?);\n'),
        )

    def test_a_real_conflict_stays_one(self):
        code, text = self.merge("a = 1\n", "a = 2\n", "a = 3\n")
        self.assertEqual(code, 1)
        self.assertIn("<<<<<<< jjcn", text)


if __name__ == "__main__":
    unittest.main()
