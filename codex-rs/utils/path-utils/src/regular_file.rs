// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: no Windows code

//! Regular file opens for ordinary I/O and reads that reject a final symlink.

use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::path::Path;

#[derive(Clone, Copy)]
pub enum RegularFileMode {
    Read,
    /// Only the final path component is protected against symlink traversal.
    ReadNoFollow,
    /// Create or truncate the file, following symlinks.
    Replace,
}

/// Open without waiting for a Unix FIFO writer.
pub fn open_regular_file(path: &Path, mode: RegularFileMode) -> io::Result<File> {
    open_regular_file_with_validation(path, mode, validate_regular_file)
}

fn open_regular_file_with_validation(
    path: &Path,
    mode: RegularFileMode,
    validate: impl FnOnce(&File, &Path) -> io::Result<()>,
) -> io::Result<File> {
    let mut options = OpenOptions::new();
    match mode {
        RegularFileMode::Read | RegularFileMode::ReadNoFollow => {
            options.read(true);
        }
        RegularFileMode::Replace => {
            options.write(true).create(true).truncate(false);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let flags = match mode {
            RegularFileMode::ReadNoFollow => libc::O_NONBLOCK | libc::O_NOFOLLOW,
            RegularFileMode::Read | RegularFileMode::Replace => libc::O_NONBLOCK,
        };
        options.custom_flags(flags);
    }
    let file = options.open(path)?;
    validate(&file, path)?;
    // Metadata access can be denied even when opening the file for writing succeeds.
    if matches!(mode, RegularFileMode::Replace) {
        file.set_len(/*size*/ 0)?;
    }
    Ok(file)
}

/// Validate the opened handle so a path change cannot redirect the check.
pub fn validate_regular_file(file: &File, path: &Path) -> io::Result<()> {
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("path `{}` is not a file", path.display()),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "regular_file_tests.rs"]
mod tests;
