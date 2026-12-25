# SPDX-FileCopyrightText: Copyright 2025 OpenAI
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
# Modified by Tianyu (Sky) Lu in 2026: ask for a prebuilt V8 pair instead of building one with Bazel

"""Select sandboxed native V8 inputs for a Cargo build."""

import os


def cargo_v8_env(target: str) -> dict[str, str]:
    if os.environ.get("V8_FROM_SOURCE") in {"true", "1", "yes"}:
        return {}

    archive = os.environ.get("RUSTY_V8_ARCHIVE")
    binding = os.environ.get("RUSTY_V8_SRC_BINDING_PATH")
    if bool(archive) != bool(binding):
        raise RuntimeError(
            "Set RUSTY_V8_ARCHIVE and RUSTY_V8_SRC_BINDING_PATH together."
        )
    if os.environ.get("RUSTY_V8_SKIP_DOWNLOAD") in {"true", "1", "yes"}:
        raise RuntimeError("Unset RUSTY_V8_SKIP_DOWNLOAD to link the selected archive.")
    if archive:
        return {}
    # This tree has no Bazel to build the pair with.
    raise RuntimeError(
        f"No V8 for {target}: set RUSTY_V8_ARCHIVE and RUSTY_V8_SRC_BINDING_PATH "
        f'(eval "$(bash scripts/fetch-rusty-v8.sh {target})" fetches a prebuilt pair '
        "and sets both), or set V8_FROM_SOURCE=1 to compile V8 from source."
    )
