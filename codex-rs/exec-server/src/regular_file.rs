// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code

use codex_utils_path::RegularFileMode;
use codex_utils_path::open_regular_file;
use std::io;
use std::path::Path;
use tokio::io::AsyncReadExt;

use crate::protocol::FsOpenMode;

pub(crate) async fn open(path: &Path, mode: FsOpenMode) -> io::Result<tokio::fs::File> {
    let mode = match mode {
        FsOpenMode::Read => RegularFileMode::Read,
        FsOpenMode::Replace => RegularFileMode::Replace,
    };
    open_with_mode(path, mode).await
}

async fn open_with_mode(path: &Path, mode: RegularFileMode) -> io::Result<tokio::fs::File> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        open_regular_file(&path, mode).map(tokio::fs::File::from_std)
    })
    .await
    .map_err(|error| io::Error::other(format!("filesystem task failed: {error}")))?
}

/// Reads a regular UTF-8 file without following a symlink at its final path component.
pub async fn read_sensitive_file_to_string(path: &Path) -> io::Result<String> {
    let mut file = open_with_mode(path, RegularFileMode::ReadNoFollow).await?;
    let mut contents = String::new();
    file.read_to_string(&mut contents).await?;
    Ok(contents)
}

#[cfg(test)]
#[path = "regular_file_tests.rs"]
mod tests;
