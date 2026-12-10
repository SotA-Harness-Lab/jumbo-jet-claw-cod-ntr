Read items of this conversation's history back exactly as they were, by the ids `search_history` gives: `<session>/<number>` for one item, `<session>/<first>-<last>` for a range. Items that a compaction summarized can still be read, and a subagent can read its parent's items by the parent's ids. The items are returned here, at the end of the conversation; a read too long to show whole is written to a file whose path is returned, to be read or searched in parts.

Prefer this to running a command or reading a file again when what you need was in an earlier output.
