Search this conversation's history, including what has scrolled out of the context window or was summarized by a compaction. Every item of the history has an id `<session>/<number>`; `read_history` reads items back by these ids.

- With `query`: the items whose text holds the most of the query's words (case is ignored), most matches first, then newest first. Each hit gives the item's id, what it is (user, assistant, call or output of a tool) and the line where a word occurs.
- Without `query`: an overview of the current context window, turn by turn: each turn's id range, size in tokens, and the start of its user message.

Search the history before running a command or reading a file again to recover something you have already seen.
