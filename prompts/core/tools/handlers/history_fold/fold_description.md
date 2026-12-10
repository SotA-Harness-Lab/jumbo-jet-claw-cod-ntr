Replace stretches of this conversation's history that the current work no longer needs with summaries you write, to keep the context small. Each fold puts its summary in place of the items from `from` to `to`; the originals stay stored and `read_history` gives them back by the fold's id.

- Fold what the next steps no longer need, not merely what is old or large: finished explorations, verbose command output whose result you have noted, repeated reads, dead ends.
- Keep in the summary what you will still need verbatim: file paths with line numbers, signatures, exact error text, decisions and their reasons, exact values, open questions. Name the ids it covers.
- Give every range in one call: each fold changes the conversation from its first item on, so one call with several ranges costs less than several calls.
- Take ids from `search_history`, which without a query lists the turns of the context with their id ranges and sizes. A range may include earlier folds, named by their ids (`<session>/F<number>`); the new fold replaces them.
- User messages and the most recent part of the history are never folded, and a range is widened so that no tool call is separated from its output.