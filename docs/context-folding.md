# Folding the history

In a long session the context fills with what the model no longer needs: the output of
commands whose result it has noted, files it read while looking around, attempts that led
nowhere. A compaction then replaces the whole conversation with one summary, and details are
lost with it. So the model folds such stretches itself, each into a summary it writes, well
before a compaction would start, and can search the whole history of the session and read any
item of it back exactly as it was, by an id, instead of running a command or reading a file
again.

The setting `context_folding` turns this off, and with it the three tools described here:

```toml
# ~/.codex/ccn-config.toml
[harness]
context_folding = false
```

It is on when left out.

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

## Folds

`fold_history` takes one or more stretches, each from one id to another with a topic and a
summary, and puts each summary in place of its stretch. A fold has an id, `<session>/F<number>`,
and its header names it as `FOLD "<id>"`:

```text
[FOLD "0193ab7c/F3" stands for 0193ab7c/120-158: the test run. Originals: read_history 0193ab7c/F3]
cargo test fails in parse::needle (src/parse.rs:88): expected Needle, got Haystack.
```

`read_history` gives the originals back by the id, and a stretch may take in earlier folds,
named by their ids, which the new fold replaces. jjcn's instructions to the model explain the
form, which the overview and the search results of `search_history` use too, and ask the model
to write it when it names a fold itself; a tool given the whole `FOLD "<id>"` where it takes an
id reads the id in it.

A stretch may hold the text of a [skill](./skills.md) the model invoked. The header then has a
second line that lists the skills folded with it, each as `SKILL "<name>"`, so that the model
knows which skills it was following and invokes one again when the work ahead needs its text. A
fold that takes in such a fold lists those skills too.

A stretch is widened so that no tool call is apart from its output, and no reasoning from the
call or message it led to. It is refused, with the reason and what to change, when it

- holds a user message or instructions, which are never folded;
- reaches into the recent part of the history: the last three tool calls and at least the
  last 12,000 tokens;
- holds less than 8,000 tokens, too little for a fold to be worth its cost;
- has a summary longer than half of it;
- names an id that is not in the current context, or overlaps another stretch of the call.

When every stretch of a call is folded, the call and its output leave the history too: the
headers say what was folded.

## When the model is asked to fold

The model may fold whenever it likes; jjcn also asks it to, in the middle of a stretch of tool
work, when folding pays. After each response whose tool calls go on, jjcn adds up the older
stretches that can be folded: tool work outside the recent part of the history, holding no
user message and no fold, each of at least 8,000 tokens. When they hold at least 32,000 tokens,
or a quarter of the model's auto-compaction limit if that is more, and a fold would pay for
itself within 10 requests, it adds a note at the end of the conversation listing them with
their ids and sizes. Whether a fold pays is counted with Anthropic's price ratios: a fold costs
a summary of about a twentieth of what it folds as output, and everything after the first
folded item written to the cache again; it saves the folded tokens on every later request at
the cache-read price.

When the model goes on without folding, the next note waits until the stretches have grown by
another 16,000 tokens. A fold made after a note takes the note out of the history with the
fold's call.

A fold is saved in the session's history, so a resumed session has the same folds, a session
forked from a point before a fold has the items unfolded, and a rollback of the turn that
folded takes the fold back.

## Folds and compaction

Compaction runs at its limit whether or not the model folded. It summarizes the conversation
and starts a new context window, and the folds stay in that window as they are: each header
with its summary word for word, in its place among the user messages the compaction keeps. A
fold's summary is written once and never summarized again, and its id keeps leading to the
originals. The skills a header lists stay with it.

- The new window takes at most 20,000 tokens of fold headers, the newest first. A header is
  kept whole or not at all: from the first that does not fit, the older ones go into the
  compaction's summary with the rest of the conversation. Their originals can still be
  searched and read by id.
- When jjcn writes the summary with a request of its own, the request names the folds that
  stay, so the summary covers the rest of the conversation and does not repeat them. When the
  model's provider compacts the conversation, the folds are kept beside what it returns.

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
finds only the items of its current context window. A fold's summary is searched too, under
the fold's id.

## The prompt cache

`search_history` and `read_history` change nothing that was sent before: their output is added
at the end of the conversation like any tool's, so the requests stay read from the
[prompt cache](./prompt-cache.md). A fold changes the conversation from its first folded item
on, so the request after it is read from the cache up to that item and sent anew from there.
Folding the oldest stretches, and all of them in one call, keeps that part small.
