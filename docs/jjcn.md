# jjcn refinements

What this project changes in the harness itself, on top of ClawCod NTR. Everything in
[Claude Code compatibility](./claude-compat.md) holds here too. That document is written for the
program this one is built on; the rows of its "Not yet implemented" chapter that are done
here say so in their Status column, with the commit that did it.

Each change is described on the page of its subject:

- [Long-running commands and background work](./long-running-work.md): a `Bash` command that
  runs into its timeout keeps running in the background; output too long for the model is kept
  in a file it can read; an idle session goes on by itself when a background command or agent
  ends; `Monitor` tells the model what a long-running command writes, and `CronCreate`,
  `CronList` and `CronDelete` let it schedule prompts for itself; the processes jjcn starts
  end with it, `kill -9` included.
- [Turns that finish their work](./turns.md): a response cut off at the output token limit is
  continued instead of failing the turn, and a turn that stops with its work half done is sent
  back to finish it.
- [The prompt cache](./prompt-cache.md): each request repeats the one before it byte for byte
  as far as it can, so that the model provider reads it from its cache; `jjcn debug cache-stats`
  shows how much of a session was read from the cache.
- [Folding the history](./context-folding.md): the model folds stretches of its history it no
  longer needs into summaries, searches the whole session and reads items of it back by id,
  also those a fold or a compaction summarized.
- [Replacing sections of the model's instructions](./prompt-sections.md): your own text for one
  part of the instructions, the rest staying the model's.
- The model is told when the branch or HEAD changed under it: you switched branches in another
  window, or a script committed (`git_head_notes` in
  [Configuration](./config.md#the-forks-own-file-ccn-configtoml)).
- [Rewinding](./rewind.md): going back to an earlier prompt can put back the files the agent's
  edits changed since.
- [Permission modes](./permissions.md), with [The sandbox and approvals](./sandbox.md): Full
  Access runs what was Codex's own caution and still asks what your own rules ask; under
  "Approve for me" a model decides what leaves the sandbox; `sudo` and the GPU work with the
  sandbox on. `jjcn exec --dangerously-approve-everything` is for runs nobody attends
  ([Non-interactive mode](./exec.md)).
- A session runs inside the terminal interface and ends with it; the background server is
  opt-in with `--daemon` ([Getting started](./getting-started.md#the-background-server)).
- Every prompt the program sends a model is a file under [`prompts/`](../prompts/README.md).

The settings these features have are the `[harness]` keys of `ccn-config.toml`, listed in
[Configuration](./config.md#the-forks-own-file-ccn-configtoml).
