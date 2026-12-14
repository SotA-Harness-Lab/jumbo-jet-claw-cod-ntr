// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code

use std::path::Path;

/// Return the key shared by host executable declarations and command lookups.
pub fn executable_lookup_key(raw: &str) -> String {
    raw.to_string()
}

/// Derive a lookup key from the filename when it is valid UTF-8.
pub fn executable_path_lookup_key(path: &Path) -> Option<String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(executable_lookup_key)
}
