# Finding and reading back the history

In a long session the model loses sight of what it saw earlier: a compaction replaces the
conversation with a summary, and the outputs of tools are shown to it cut to a budget. With
`context_folding` on, the model can search the whole history of the session and read any item
of it back exactly as it was, by an id, instead of running a command or reading a file again.

```toml
# ~/.codex/ccn-config.toml
[harness]
context_folding = true
```

It is off when left out.

## History ids

Every item of a session's history (a message, a tool call, a tool's output) has an id of the
form `<session>/<number>`, such as `0193ab7c/120`; `<session>/<first>-<last>` names a range.

- `<session>` is the last eight hex digits of the session's id. It does not change when the
  session is renamed, resumed or compacted, so an id the model wrote down earlier still names
  the same item.
- `<number>` is the item's place in the session's history. Items keep their numbers through a
  compaction, so the originals of a summarized stretch can still be read by them.
- A forked session has an id, and so a namespace, of its own. It can still read the items it
  took over from the session it was forked from, by that session's ids.
- A subagent can read its parent session's items by the parent's ids, so the parent can hand
  it a range to read (`see 0193ab7c/120-158`) instead of pasting the output into its prompt.
  It reads the parent's stored history: items the parent has not yet written to its session
  file are not found.

## The tools

- `search_history` with `query` lists the items whose text holds the most of the query's
  words, case ignored, with each item's id, what it is (a user or assistant message, a tool's
  call or output) and the line where a word occurs. It searches the whole session, the
  stretches a compaction summarized included. Without `query` it gives an overview of the
  current context window: each turn's id range, its size in tokens, and the start of its user
  message.
- `read_history` takes a list of ids and ranges and returns those items whole, as the session
  recorded them, even where the model was shown a tool's output cut short. A read longer than
  the model's budget for a tool's output is written to a file, in the same directory as
  [long command output](./long-running-work.md#long-command-output-kept-in-a-file), and the
  model is given the file's path and the list of the items in it.

Both read from the session's saved history (`~/.codex/sessions/`); a session that saves none
finds only the items of its current context window. Neither changes what was sent before: their
output is added at the end of the conversation like any tool's, so the requests stay read from
the [prompt cache](./prompt-cache.md).
