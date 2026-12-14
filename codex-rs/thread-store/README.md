# Thread Store

`codex-thread-store` is the storage boundary for threads: the `ThreadStore` trait, with
`LocalThreadStore` and `InMemoryThreadStore` as its implementations here.

## Responsibilities

- `ThreadStore::append_items` appends raw history. It does not infer metadata from the items.
- `ThreadStore::update_thread_metadata` applies one literal metadata patch, whatever its source.
- `ThreadStore::record_thread_metadata` does the same for metadata derived from appended items,
  and may defer the write.
- `LiveThread` is an active session's persistence handle. It applies the rollout persistence
  policy, appends history and sends the resulting metadata.
- `ThreadManager` (in `codex-core`) takes every metadata change: through the `LiveThread` of a
  loaded thread, straight to the store otherwise.
- `LocalThreadStore` keeps history in `codex-rollout` JSONL files and queryable metadata in the
  SQLite state database when there is one.
- `RolloutRecorder` (in `codex-rollout`) is the local JSONL writer. It writes the items it is
  given and decides no metadata updates.

Metadata derived from history is worked out above `ThreadStore`: a store persists the fields it
is given, and an append stays history only.
