# Memories

The crates of the memory feature (`features.memories`, off by default; options in `[memories]`,
see [docs/config.md](../../docs/config.md)).

| Directory        | Crate                      | What it holds                                                |
| ---------------- | -------------------------- | ------------------------------------------------------------ |
| `memories/read`  | `codex-memories-read`      | Parsing of memory citations, classifying reads of memory files. |
| `memories/write` | `codex-memories-write`     | The pipeline that writes memories, described below.          |
| `ext/memories`   | `codex-memories-extension` | The instructions and tools through which the model reads memories. |

The prompts are files under `prompts/`, edited in place: `prompts/memories/write/memories/`
(`stage_one_system.md`, `stage_one_input.md`, `consolidation.md` and their `_v2` variants) and
`prompts/ext/memories/memories/` (`read_path.md`, `read_path_v2.md`).

## When the pipeline runs

`start_memories_startup_task` runs it in the background when user input starts a turn, unless:

- the session is ephemeral or belongs to a sub-agent;
- `features.memories` is off;
- the state database is not available;
- the remaining rate limit is under `memories.min_rate_limit_remaining_percent`.

It works in the memory root, `$CODEX_HOME/memories` for version 1 and `$CODEX_HOME/memories_v2`
for version 2, and runs Phase 1, then Phase 2.

| `[memories]`               | Version                                                                    |
| -------------------------- | -------------------------------------------------------------------------- |
| `version = "v1"` or `"v2"` | That one; with `"v1"` and `dual_write = true`, both.                       |
| `version` not set          | 1 when `$CODEX_HOME/memories` exists or `dual_write = false`, otherwise 2. |

## Phase 1: one memory per rollout

Phase 1 claims rollouts from the state database, at most `memories.max_rollouts_per_startup`.
A rollout is eligible when it:

- comes from an interactive session source;
- is no older than `memories.max_rollout_age_days`;
- has been idle for `memories.min_rollout_idle_hours`;
- is not claimed by another worker.

Each claimed rollout is cut down to its memory-relevant items and sent to the model
(`memories.extract_model`), 8 at a time. The model returns a `rollout_summary`, a
`rollout_slug` (optional in version 1) and, in version 1, a `raw_memory`; secrets are redacted from
them, and they are stored in the state database.

A job ends as `succeeded`, `succeeded_no_output` (nothing worth keeping) or `failed`. A failed
job is retried after an hour.

## Phase 2: consolidation

Phase 2 holds one global lock, so that one consolidation at a time works in the memory root,
and starts no sooner than 6 hours after the last successful one.

1. It selects Phase 1 outputs used within `memories.max_unused_days`, at most
   `memories.max_raw_memories_for_consolidation`.
2. It writes them to one file per rollout in `rollout_summaries/` and, in version 1, to
   `raw_memories.md`.
3. It removes summaries left unselected, and extension resource files older than 14 days.
4. It writes `phase2_workspace_diff.md`, the root's diff against the last successful Phase 2.
5. Without changes, the job succeeds and ends here.
6. Otherwise a consolidation sub-agent updates `memory_summary.md` and, in version 1, `MEMORY.md`
   and `skills/`. The job fails when `memory_summary.md`, or `MEMORY.md` in version 1, is left
   missing or invalid.
7. When the agent succeeds, the diff file is removed and the diff's baseline is reset.

An output never used counts from its rollout's last update. Outputs are ranked by `usage_count`,
then by recency, and `raw_memories.md` lists them in ascending thread-ID order. The baseline is a
git repository in the memory root.

The sub-agent (`memories.consolidation_model`) runs without approvals, MCP servers or
collaboration tools. Under a sandboxed parent session it has no network and may write only in
the memory root. Under a parent without a sandbox it has none either.

With nothing selected, `rollout_summaries/` is emptied and version 1's `raw_memories.md` holds a
placeholder; `MEMORY.md`, `memory_summary.md` and `skills/` are left to the agent.

The state database marks the outputs a successful Phase 2 consumed (`selected_for_phase2`), and
keeps a watermark of the newest input it saw. Neither decides whether Phase 2 has work: only the
diff does.
