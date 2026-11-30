// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Which of the files a language server named Git ignores, asked of `git check-ignore` as
//! Claude Code asks it: results in such files are left out of what the model is shown.

use std::collections::HashSet;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

const BATCH: usize = 50;
const TIMEOUT: Duration = Duration::from_secs(5);

/// The paths among `paths` that Git ignores in the repository of `cwd`; none when `cwd` is
/// in no repository or Git cannot be run.
pub async fn git_ignored_paths(cwd: &Path, paths: &[String]) -> HashSet<String> {
    let mut ignored = HashSet::new();
    for batch in paths.chunks(BATCH) {
        let mut command = tokio::process::Command::new("git");
        command
            .arg("check-ignore")
            .args(batch)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let Ok(Ok(output)) = tokio::time::timeout(TIMEOUT, command.output()).await else {
            continue;
        };
        if output.status.code() != Some(0) {
            continue;
        }
        ignored.extend(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string),
        );
    }
    ignored
}
