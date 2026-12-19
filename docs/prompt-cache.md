# The prompt cache

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/prompt-cache.md">中文</a>
</p>

A model provider charges less, and answers sooner, for the part of a request that repeats the
beginning of the request before it byte for byte.

jjcn sends the base instructions, then the tool definitions, then the conversation. The first
two stay the same for a context window: from the session's start or a compaction to the next
compaction.

## What ends the shared beginning

- A compaction: the next request shares the instructions and the tool definitions only.
- A [fold](./context-folding.md): the next request is read from the cache up to the first
  folded item.
- A change of model.
- An MCP server whose tools arrive after the first request.
- A pause longer than the provider keeps its cache.

## Changes that wait for the next context window

So that the tool definitions stay the same, these take effect after the next compaction or in
the next session:

- An edit to the files the tool definitions are read from: the agent types of the `Agent` tool,
  the limits and Git instructions of `Bash`.
- A deny rule for a whole tool written while a session runs. The tool's calls are refused at
  once; the tool leaves the list the model is offered later.

A skill's `disallowed-tools` never changes the list: a call of a tool it names is refused
([Skills](./skills.md)).

## Measuring it

```sh
jjcn debug cache-stats <ROLLOUT>
```

`<ROLLOUT>` is the file of a saved session, `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`. The
command prints a tab-separated table with a row for each model request:

```text
request	model	input_tokens	cached_input_tokens	cached_share
1	gpt-5.2	12000	0	0.0%
2	gpt-5.2	12400	11900	96.0%
compaction	-	-	-	-
3	gpt-5.2	6100	5800	95.1%
total	-	30500	17700	58.0%
```

A row `fold` with the fold's id marks where the model folded. When the session folded, a second
table follows:

```text
fold	folded_tokens	summary_tokens	next_uncached_input	requests_after
0193ab7c/F1	41230	1480	9000	14
```

| Column | Meaning |
| --- | --- |
| `cached_share` | `cached_input_tokens` as a share of `input_tokens`. |
| `next_uncached_input` | The input of the request after the fold that was not read from the cache: what the fold cost. |
| `requests_after` | The requests before the next fold or compaction, each of which read the summary in place of the folded tokens. |

The numbers above only show the layout. A provider that reports no cached tokens gives 0 in
every row.

A request whose tool definitions differ from those of the request before it is written to the
log at the `info` level, with the turn's id.
