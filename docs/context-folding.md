# Folding the history

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/context-folding.md">中文</a>
</p>

In a long session the model replaces stretches of its history it no longer needs with
summaries it writes, and reads the originals back by id. It is on by default. To turn it off:

```toml
# ~/.codex/ccn-config.toml
[harness]
context_folding = false
```

## The tools

The setting offers the model three tools:

| Tool | What it does |
| --- | --- |
| `fold_history` | Puts a summary in place of one or more stretches, each given by its first and last id, a topic and the summary. |
| `search_history` | With `query`, lists the items of the whole session that hold its words; without, gives an overview of the current context window by turn. |
| `read_history` | Returns the items of the given ids and ranges whole, as the session recorded them. |

`search_history` and `read_history` read the session's saved history (`~/.codex/sessions/`),
the parts a compaction summarized included. A session that saves none finds only the items of
its current context window.

## Ids and references

| Form | What it names |
| --- | --- |
| `<session>/<number>` | One item of the history: a message, a tool call, a tool's output. `<session>` is the last eight hex digits of the session's id. Example: `0193ab7c/120`. |
| `<session>/<first>-<last>` | A range of items. |
| `<session>/F<number>` | A fold. |
| `FOLD "<id>"` | A fold, as the model reads and writes it. |
| `SKILL "<name>"` | A [skill](./skills.md) whose text was folded or compacted away. The model invokes the skill again to read it. |

An id stays valid when the session is renamed, resumed or compacted. A forked session has ids
of its own and reads the items it took over by the first session's ids. A subagent reads its
parent's saved items by the parent's ids.

A fold shows in the history as a header and its summary:

```text
[FOLD "0193ab7c/F3" stands for 0193ab7c/120-158: the test run. Originals: read_history 0193ab7c/F3]
cargo test fails in parse::needle (src/parse.rs:88): expected Needle, got Haystack.
```

When the stretch held a skill's text, a second header line lists it as `SKILL "<name>"`.

## What is never folded

User messages, instructions, and the recent part of the history: the last three tool calls and
at least the last 12,000 tokens.

## Resuming, forking and rolling back

A resumed session has the same folds. A session forked from a point before a fold has those
items unfolded, and rolling back the turn that folded takes the fold back.

## Compaction

A compaction keeps the newest folds word for word, up to 20,000 tokens of them, and summarizes
older ones with the rest of the conversation. Their originals can still be searched and read
by id.

## The prompt cache

The request after a fold is read from the [prompt cache](./prompt-cache.md) up to the first
folded item and sent anew from there. `jjcn debug cache-stats <ROLLOUT>` shows what each fold
cost and saved.
