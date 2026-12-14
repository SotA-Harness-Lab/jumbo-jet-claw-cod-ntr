# Memories

The crates of the memory feature (`features.memories`, off by default; options in `[memories]`,
see [docs/config.md](../../docs/config.md)).

| Directory | Crate | What it holds |
| --- | --- | --- |
| `memories/read` | `codex-memories-read` | Parsing of memory citations, classifying reads of memory files. |
| `memories/write` | `codex-memories-write` | The pipeline that writes memories, described below. |
| `ext/memories` | `codex-memories-extension` | The instructions and tools through which the model reads memories. |

The prompts are edited in place: `stage_one_system.md`, `stage_one_input.md`, `consolidation.md` and
their `_v2` variants in `memories/write/templates/memories/`, and `read_path.md` and
`read_path_v2.md` in `ext/memories/templates/memories/`.

## When the pipeline runs

`start_memories_startup_task` runs it in the background when user input starts a turn, unless:

- the session is ephemeral or belongs to a subagent;
- `features.memories` is off;
- the state database is not available;
- the rate limit has less left than `memories.min_rate_limit_remaining_percent`.

It works in the memory root, `$CODEX_HOME/memories` for version 1 and `$CODEX_HOME/memories_v2`
for version 2, and runs Phase 1, then Phase 2.

| `[memories]` | Version |
| --- | --- |
| `version = "v1"` or `"v2"` | That one; with `"v1"` and `dual_write = true`, both. |
| `version` not set | 1 when `$CODEX_HOME/memories` exists or `dual_write = false`, otherwise 2. |

## Phase 1: one memory per rollout

Phase 1 claims rollouts from the state database, at most `memories.max_rollouts_per_startup`.
A rollout is eligible when it:

- comes from an interactive session;
- is no older than `memories.max_rollout_age_days`;
- has been idle for `memories.min_rollout_idle_hours`;
- is not claimed by another worker.

Each rollout is cut down to its memory-relevant items and sent to the model
(`memories.extract_model`), 8 at a time. The model returns a `rollout_summary`, an optional
`rollout_slug` and, in version 1, a `raw_memory`. Secrets are redacted before they are stored in the
state database.

A job ends as `succeeded`, `succeeded_no_output` (nothing worth keeping) or `failed`. A failed
job is retried after an hour.

## Phase 2: consolidation

One consolidation at a time works in the memory root, at most one every 6 hours.

1. It selects Phase 1 outputs used within `memories.max_unused_days`, at most
   `memories.max_raw_memories_for_consolidation`, by `usage_count` and then by recency. An output
   never used counts from its rollout's last update.
2. It writes one file per rollout to `rollout_summaries/` and, in version 1, all of them to
   `raw_memories.md` in thread-ID order.
3. It removes the summaries left unselected, and extension resource files older than 14 days.
4. It writes `phase2_workspace_diff.md`, the root's diff against the last successful Phase 2.
   Without changes, the job succeeds and ends here.
5. A consolidation subagent (`memories.consolidation_model`) updates `memory_summary.md` and, in
   version 1, `MEMORY.md`. The job fails when it leaves either missing or invalid.
6. The diff file is removed and the baseline, a git repository in the memory root, is reset.

The subagent runs without approvals, MCP servers, apps or further subagents. Under a sandboxed
parent session it has no network and may write only in the memory root; under a parent without a
sandbox it has none either.
