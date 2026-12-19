# Rewinding: going back to an earlier prompt

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/rewind.md">中文</a>
</p>

Press Esc twice with an empty input box, pick a prompt, and press Enter. When the turns taken
away changed files, a list names the files and asks whether to put back the code, the
conversation, or both.

Restoring code writes each file as it was before the earliest of those turns and removes the
files they created.

Only edits made with `Write`, `Edit` and `apply_patch` are put back. Not covered:

- changes made by shell commands or by hand;
- a file that is not text, deleted with `apply_patch`;
- files larger than 10 MiB;
- edits in a remote environment.

When a turn holds an edit of the last three kinds, the list says the files may not end up exactly
as they were.

The checkpoints are in `$CODEX_HOME/file-history/<thread>/<turn>.json`, readable by the user
alone, and are not removed when a session ends. To turn them off:

```toml
# ~/.codex/ccn-config.toml
[harness]
file_checkpoints = false
```
