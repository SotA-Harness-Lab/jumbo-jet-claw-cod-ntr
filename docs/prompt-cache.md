# The prompt cache

A model provider keeps the beginning of a request it has seen and charges less, and answers
sooner, for a later request that begins the same way. A request is read from that cache as far
as it is byte for byte the request before it, in this order: the base instructions, the tool
definitions, then the conversation. From the first byte that differs, the rest is read at the
full price. jjcn builds each request so that it repeats the one before it as far as it can.

## What stays the same during a conversation

- The base instructions and the tool definitions are the same in every request of a context
  window. A context window starts with the session and again after each compaction.
- What changes during a session is said in a message added at the end of the conversation,
  never by changing what was sent before: a new working directory, a change of mode or of
  reasoning effort, a branch switched outside the session, the date.
- The text of the tool definitions that is read from your files (the agent types of the `Agent`
  tool, the limits and Git instructions of `Bash`) is read once for a context window. An edit
  to those files shows in the definitions when the next context window starts.
- A deny rule for a whole tool, written while a session runs, refuses the tool's calls at once.
  The tool leaves the list the model is offered when the next context window starts.
- A skill's `disallowed-tools` does not change the list either: a call of a tool it names is
  refused, and the model is told that the skill does not allow it ([Skills](./skills.md)).
- On a provider that has no compaction of its own, the request that asks the model for the
  summary is the conversation's own request with one message added, so it is read from the
  cache up to that message. The tools are listed in it as in every other request; the added
  message tells the model to answer in text, and a tool call made there is not run. When that
  request is still too long for the model, the oldest part of the conversation is left out of
  it and it is sent once more.
- The requests jjcn makes beside the conversation (the model that judges a `prompt` or `agent`
  hook, the model that answers a `WebFetch` prompt) put their fixed text first and what changes
  last, and carry a cache key of their own, so that they do not push the conversation out of
  the cache.

What ends the shared beginning anyway: a compaction (the request after it shares the
instructions and the tool definitions with the one before, not the conversation), an MCP server
whose tools arrive after the first request, a change of model, and a pause longer than the
provider keeps its cache.

## Measuring it

```sh
jjcn debug cache-stats <ROLLOUT>
```

`<ROLLOUT>` is the file of a saved session, `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`. The
command prints a tab-separated table: a row for each model request of the session in order,
with the model, the input tokens, how many of them the provider read from its cache and that
share as a percentage; a row `compaction` where the conversation was compacted; a row `fold`
with the fold's id where the model folded a stretch of the history
([Folding the history](./context-folding.md)); and a row `total` over the whole session.

```text
request	model	input_tokens	cached_input_tokens	cached_share
1	gpt-5.2	12000	0	0.0%
2	gpt-5.2	12400	11900	96.0%
compaction	-	-	-	-
3	gpt-5.2	6100	5800	95.1%
total	-	30500	17700	58.0%
```

When the session folded, a second table follows, a row for each fold: the tokens it folded,
its summary's, the input of the next request that the provider did not read from its cache
(what the fold cost), and the requests after it before the next fold or compaction (each of
which read the summary instead of the folded tokens).

```text
fold	folded_tokens	summary_tokens	next_uncached_input	requests_after
0193ab7c/F1	41230	1480	9000	14
```

The numbers above are only examples of the layout. The first request of a session, and the
first after a pause longer than the provider keeps its cache, have a share of 0. A provider that
reports no cached tokens gives 0 in every row.

A request whose tool definitions differ from those of the request before it is written to the
log at the `info` level, with the turn's id.
