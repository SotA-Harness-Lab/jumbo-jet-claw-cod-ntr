// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed Windows-only code

#![cfg(test)]

//! Regression tests for cleanup when one stale helper directory fails.

use super::LOCK_FILENAME;
use super::janitor_cleanup;
use pretty_assertions::assert_eq;
use std::fs;
use std::io;
use std::path::PathBuf;

/// An invalid lock file should leave that directory alone and allow cleanup to continue.
#[test]
fn janitor_keeps_cleaning_after_a_lock_error() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    for name in ["one", "two", "three"] {
        fs::create_dir(root.path().join(name))?;
    }

    // Use the filesystem's iteration order to put the failure before the good entries.
    let mut entries = fs::read_dir(root.path())?;
    let broken = entries
        .next()
        .transpose()?
        .expect("first helper directory")
        .path();
    fs::create_dir(broken.join(LOCK_FILENAME))?;
    for entry in entries {
        let path = entry?.path();
        fs::File::create(path.join(LOCK_FILENAME))?;
        fs::write(path.join("helper"), b"stale helper")?;
    }

    assert!(janitor_cleanup(root.path()).is_err());
    let remaining = fs::read_dir(root.path())?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<PathBuf>>>()?;
    assert_eq!(remaining, vec![broken]);
    Ok(())
}
