#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright 2025 OpenAI
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
# Modified by Tianyu (Sky) Lu in 2026: test that the entrypoint is built from the jjcn binary;
# removed the tests of the Windows targets


from pathlib import Path
import os
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from codex_package.cargo import build_source_binaries
from codex_package.cargo import source_binaries_for_target
from codex_package.targets import PACKAGE_VARIANTS
from codex_package.targets import TARGET_SPECS


class SourceBinariesForTargetTest(unittest.TestCase):
    def test_entrypoint_is_built_from_the_jjcn_binary(self) -> None:
        self.assertEqual(
            source_binaries_for_target(
                TARGET_SPECS["x86_64-unknown-linux-gnu"],
                PACKAGE_VARIANTS["codex"],
                build_entrypoint=True,
                build_code_mode_host=True,
                build_exec_server=True,
                build_bwrap=False,
            ),
            ["jjcn", "codex-code-mode-host", "codex-exec-server"],
        )

    def test_macos_package_with_prebuilt_entrypoint_builds_nothing(self) -> None:
        self.assertEqual(
            source_binaries_for_target(
                TARGET_SPECS["aarch64-apple-darwin"],
                PACKAGE_VARIANTS["codex"],
                build_entrypoint=False,
                build_code_mode_host=False,
                build_exec_server=False,
                build_bwrap=False,
            ),
            [],
        )

    def test_linux_package_with_prebuilt_entrypoint_and_bwrap_builds_nothing(
        self,
    ) -> None:
        self.assertEqual(
            source_binaries_for_target(
                TARGET_SPECS["x86_64-unknown-linux-musl"],
                PACKAGE_VARIANTS["codex"],
                build_entrypoint=False,
                build_code_mode_host=False,
                build_exec_server=False,
                build_bwrap=False,
            ),
            [],
        )

    def test_missing_code_mode_host_is_built_for_app_server(self) -> None:
        self.assertEqual(
            source_binaries_for_target(
                TARGET_SPECS["aarch64-apple-darwin"],
                PACKAGE_VARIANTS["codex-app-server"],
                build_entrypoint=False,
                build_code_mode_host=True,
                build_exec_server=True,
                build_bwrap=False,
            ),
            ["codex-code-mode-host", "codex-exec-server"],
        )

    def test_only_a_source_built_host_requests_the_bazel_pair(self) -> None:
        spec = TARGET_SPECS["aarch64-apple-darwin"]
        pair = {"RUSTY_V8_ARCHIVE": "built.a", "RUSTY_V8_SRC_BINDING_PATH": "built.rs"}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / spec.target / "debug"
            output.mkdir(parents=True)
            for name in ("jjcn", "codex-code-mode-host", "codex-exec-server"):
                touch_file(output / name)
            for host in (None, output / "codex-code-mode-host"):
                with (
                    self.subTest(host=host),
                    patch.dict(
                        os.environ,
                        {"CARGO_TARGET_DIR": directory, "RUSTY_V8_ARCHIVE": "old.a"},
                    ),
                    patch(
                        "codex_package.cargo.cargo_v8_env",
                        return_value=pair,
                    ) as resolve,
                    patch("codex_package.cargo.subprocess.run") as cargo_run,
                ):
                    build_source_binaries(
                        spec,
                        PACKAGE_VARIANTS["codex"],
                        cargo="cargo",
                        profile="dev",
                        entrypoint_bin=None,
                        code_mode_host_bin=host,
                        exec_server_bin=None,
                        bwrap_bin=None,
                    )
                    env = cargo_run.call_args.kwargs["env"]
                    if host is None:
                        resolve.assert_called_once_with(spec.target)
                        self.assertEqual({key: env[key] for key in pair}, pair)
                        self.assertEqual(os.environ["RUSTY_V8_ARCHIVE"], "old.a")
                    else:
                        resolve.assert_not_called()
                        self.assertIsNone(env)

    def test_build_uses_prebuilt_binaries_without_running_cargo(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir)
            entrypoint = touch_file(root / "codex")
            code_mode_host = touch_file(root / "codex-code-mode-host")
            bwrap = touch_file(root / "bwrap")

            outputs = build_source_binaries(
                TARGET_SPECS["x86_64-unknown-linux-musl"],
                PACKAGE_VARIANTS["codex"],
                cargo=str(root / "cargo-that-should-not-run"),
                profile="release",
                entrypoint_bin=entrypoint,
                code_mode_host_bin=code_mode_host,
                exec_server_bin=code_mode_host,
                bwrap_bin=bwrap,
            )

        self.assertEqual(outputs.entrypoint_bin, entrypoint)
        self.assertEqual(outputs.code_mode_host_bin, code_mode_host)
        self.assertEqual(outputs.bwrap_bin, bwrap)


def touch_file(path: Path) -> Path:
    path.write_text("", encoding="utf-8")
    return path.resolve()


if __name__ == "__main__":
    unittest.main()
