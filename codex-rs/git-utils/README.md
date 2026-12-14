# codex-git-utils

Helpers for working with git: applying patches, reading repository information
(branches, remotes, commits, worktrees), and resolving the root used for trust.

For a directory that uses git only as a resettable diff mechanism:

| Function | What it does |
| --- | --- |
| `ensure_git_baseline_repository(root)` | Keeps a usable `root/.git` baseline, or creates one when it is missing or unusable. |
| `reset_git_repository(root)` | Replaces `root/.git` with a fresh one-commit baseline. |
| `diff_since_latest_init(root)` | Returns the changed files and a unified diff from the baseline to the directory as it is. |

```rust,no_run
use std::path::Path;

use codex_git_utils::{apply_git_patch, ApplyGitRequest};

let repo = Path::new("/path/to/repo");

// Apply a patch (omitted here) to the repository.
let request = ApplyGitRequest {
    cwd: repo.to_path_buf(),
    diff: String::from("...diff contents..."),
    revert: false,
    preflight: false,
};
let result = apply_git_patch(&request)?;
```
