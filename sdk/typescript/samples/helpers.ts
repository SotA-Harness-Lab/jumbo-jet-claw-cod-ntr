// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: the samples start the jjcn found on PATH

/**
 * Path of the executable the samples start: `CODEX_EXECUTABLE` when set,
 * otherwise undefined, which makes the SDK use the `jjcn` found on `PATH`.
 */
export function codexPathOverride(): string | undefined {
  return process.env.CODEX_EXECUTABLE || undefined;
}
