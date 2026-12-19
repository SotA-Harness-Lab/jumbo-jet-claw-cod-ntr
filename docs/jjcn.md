# jjcn refinements

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/jjcn.md">中文</a>
</p>

What jjcn changes in the harness itself, each on the page of its subject. Everything in
[Claude Code compatibility](./claude-compat.md) holds too.

| Subject | What jjcn does |
| --- | --- |
| [Long-running commands and background work](./long-running-work.md) | A `Bash` command that reaches its timeout keeps running in the background, long output is kept in a file, an idle session goes on when background work ends, and the model has `Monitor`, `CronCreate`, `CronList` and `CronDelete` |
| [Turns that finish their work](./turns.md) | A response cut off at the output token limit is continued, and a turn that stops half done is sent back to finish |
| [The prompt cache](./prompt-cache.md) | Each request repeats the one before it as far as it can; `jjcn debug cache-stats` shows how much of a session came from the cache |
| [Folding the history](./context-folding.md) | The model folds stretches of its history into summaries, searches the session and reads items back by id |
| [Replacing sections of the model's instructions](./prompt-sections.md) | Your own text for one part of the instructions |
| [Rewinding](./rewind.md) | Going back to an earlier prompt can put back the files the agent's edits changed since |
| [Permission modes](./permissions.md), [The sandbox and approvals](./sandbox.md) | Full Access still asks what your own rules ask, a model decides under "Approve for me", `sudo` runs outside the sandbox and the GPU works inside it |
| [Non-interactive mode](./exec.md) | `jjcn exec --dangerously-approve-everything` for runs nobody attends |
| [The background server](./getting-started.md#the-background-server) | A session runs inside the terminal interface and ends with it; `--daemon` runs it in the background server |
| [Configuration](./config.md#the-forks-own-file-ccn-configtoml) | The `[harness]` keys of `ccn-config.toml` that switch these features, `git_head_notes` among them: the model is told when the branch or HEAD changed under it |
| [`prompts/`](../prompts/README.md) | Every prompt the program sends a model, one file each |
