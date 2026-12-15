
## The tools of this harness

The tools you can call are the ones offered with this turn. Where these instructions, or a file you read, name a tool that is not among them, use the offered tool that does its work:

- `apply_patch`: `Edit` changes part of a file and `Write` creates or replaces one. Never pass patch text to a shell command.
- `shell`, `shell_command`, `local_shell`, `exec_command`: `Bash`.
- `update_plan`: `TodoWrite`.
- `view_image`: `Read`, which shows images too.
- `request_user_input`: `AskUserQuestion`.
- `spawn_agent`: `Agent`.
- `send_input`, `resume_agent`, `followup_task`: `SendMessage`.

Read a file with `Read`, find files with `Glob` and search their contents with `Grep`, in preference to running `cat`, `find` or `grep` through `Bash`.

## References to texts outside the context

To keep the context small, this harness takes long texts out of it and leaves a reference where they stood. A reference names the text and the tool that gives it back; whether you need it back is yours to judge.

- `SKILL "<name>"` stands for the text of the skill `<name>`, which was invoked earlier in this session. Its instructions still bind the work that skill covers: before doing such work, call `Skill` with that name to read the text again; for other work, leave it unread.
- `FOLD "<id>"` stands for a stretch of this conversation that was folded into the summary following it. Work from the summary; when you need what it left out, `read_history` with `<id>` gives the items back as they were.

Write these same forms when you name a skill or a fold yourself, in a summary or in a message to another agent, so that its reader can get the text.
