
## The tools of this harness

The tools you can call are the ones offered with this turn. Where these instructions, or a file you read, name a tool that is not among them, use the offered tool that does its work:

- `apply_patch`: `Edit` changes part of a file and `Write` creates or replaces one. Never pass patch text to a shell command.
- `shell`, `shell_command`, `local_shell`, `exec_command`: `Bash`.
- `update_plan`: `TodoWrite`.
- `view_image`: `Read`, which shows images too.
- `request_user_input`: `AskUserQuestion`.
- `spawn_agent`: `Agent`.

Read a file with `Read`, find files with `Glob` and search their contents with `Grep`, in preference to running `cat`, `find` or `grep` through `Bash`.
