# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Tests of the merge driver: python3 -m unittest discover -s scripts/merge-upstream"""

import os
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from carry_tr import carry_wraps  # noqa: E402

DRIVER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "merge-driver.py")


def lines(text):
    return text.splitlines(keepends=True)


class CarryTest(unittest.TestCase):
    def test_carries_a_wrap_upstream_left_alone(self):
        base = lines('if let Some(hint) = cancel {\n    hints.push((label, "back".into()));\n}\n')
        ours = lines('if let Some(hint) = cancel {\n    hints.push((label, tr!("back").into()));\n}\n')
        theirs = lines(
            'if let Some(hint) = cancel.filter(allowed) {\n    hints.push((label, "back".into()));\n}\n'
        )
        new_base, new_theirs, carried = carry_wraps(base, ours, theirs)
        self.assertEqual(new_base[1], ours[1])
        self.assertEqual(new_theirs, [theirs[0], ours[1], theirs[2]])
        self.assertEqual([line for line, _, _ in carried], [2])

    def test_leaves_a_line_upstream_changed(self):
        base = lines('push("move".into());\n')
        ours = lines('push(tr!("move").into());\n')
        theirs = lines('push(if help { "scroll" } else { "move" }.into());\n')
        self.assertEqual(carry_wraps(base, ours, theirs), (base, theirs, []))

    def test_leaves_changes_that_are_not_wraps(self):
        base = lines("let a = 1;\nlet b = 2;\n")
        ours = lines("let a = 10;\nlet b = 2;\n")
        theirs = lines("let a = 1;\nlet b = 3;\n")
        self.assertEqual(carry_wraps(base, ours, theirs), (base, theirs, []))

    def test_leaves_a_rewritten_line_that_merely_gained_tr(self):
        base = lines("let width = area.width.saturating_sub(4);\n")
        ours = lines('let title = tr!("Agents");\n')
        theirs = lines("let width = area.width.saturating_sub(6);\n")
        self.assertEqual(carry_wraps(base, ours, theirs)[2], [])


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
                [sys.executable, DRIVER, *paths, "7", "codex-rs/tui/src/x.rs"],
                cwd=scratch, capture_output=True, text=True,
            )
            with open(paths[1]) as file:
                return result.returncode, file.read()

    def test_a_change_beside_a_wrap_merges_cleanly(self):
        base = 'if a {\n    push("back".into());\n}\n'
        ours = 'if a {\n    push(tr!("back").into());\n}\n'
        theirs = 'if a && b {\n    push("back".into());\n}\n'
        self.assertEqual(
            self.merge(base, ours, theirs), (0, 'if a && b {\n    push(tr!("back").into());\n}\n')
        )

    def test_new_english_stays_a_conflict(self):
        code, text = self.merge('push("move");\n', 'push(tr!("move"));\n', 'push("scroll");\n')
        self.assertEqual(code, 1)
        self.assertIn("<<<<<<< ccn", text)


if __name__ == "__main__":
    unittest.main()
