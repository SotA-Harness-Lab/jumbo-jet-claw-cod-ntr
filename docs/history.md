# History

Why parts of jjcn are as they are.

## The reviewer's compaction

Found 2026-12-14: a fault that shows only where a feature of upstream Codex meets an addition
of jjcn's.

### Upstream Codex

Two limits guard the reviewer's context:

| Limit | Size | Checked |
|---|---|---|
| History, as in every session | 90% of the window | after each model step |
| Complete request, the reviewer's own | 95% of the window less 256 tokens | before each request |

Below a window of 5,120 tokens the request limit is reached first; above it, the history
limit is (272,000: 244,800 against 258,144).

The reviewer's safeguards stand on the request limit alone: one compaction per model step,
and a reviewer whose compaction failed denies and is not used again. Upstream's tests use a
window of 5,000, where that limit comes first.

### jjcn

The reviewer has shell and file tools of its own, whose descriptions add 3,218 tokens to
every request. The test windows are 3,388 tokens larger for them: 8,388.

### Together

In jjcn's window the history limit comes first, on a path without upstream's safeguards: a
reviewer was compacted twice in a step and used again after a failed compaction.

jjcn gives the history limit the same safeguards for a reviewer
(`codex-rs/core/src/session/turn.rs`).

### Not worth fixing further

The two limits stay two paths. Making them one would change upstream's turn loop, which
every merge of upstream then has to resolve again, for no change in behaviour.

That upstream has the fault in a real window follows from the sizes; it was not run on
upstream's tree.

## Where jjcn came from

The repository started as a copy of ClawCod NTR's `main` and takes its later changes from
there; `ccn-config.toml` and the `CCN_` variables are ClawCod NTR's names.

There NTR stands for Native Tooling Ready, here for Next-Tier Refined.

## Turns that end early

Two faults of upstream Codex are behind [turns.md](turns.md):

- A response that reached the output token limit failed the turn with `Incomplete response
  returned, reason: max_output_tokens`, although part of its work was done. jjcn continues it.
- Codex's models often ended a turn mid-job, announcing a next step with the plan still
  open. jjcn checks at the end of a turn and asks the model to go on.

## File checkpoints

In upstream Codex a rewind changes the conversation only, and the files stay as the removed
turns left them. jjcn keeps a checkpoint of each file a turn edits, so that
[a rewind](rewind.md) can take the files back too.

## Background work

- **Waking the model.** Upstream keeps `wake_on_agent_messages` off, so the model learns that
  background work ended only at the next message. jjcn turns it on, for commands too.
- **The guard process.** A guard started before jjcn's first child holds a pipe that only
  jjcn writes to, and kills the process groups it knows once the pipe closes.
- **Time limits.** Background commands and `sleep` have Claude Code's limits, so that a
  forgotten server does not run as long as the program.

## Full Access and the sandbox

- Upstream Codex refuses the commands on its dangerous list under the approval policy `never`
  with no sandbox. jjcn's Full Access drops that caution and keeps the user's own rules.
- Upstream's Linux sandbox gives a command a `/dev` with the standard nodes only, so CUDA
  fails inside it. jjcn binds the host's GPU devices in.

## The background server's updates

Upstream's background server updates itself by downloading OpenAI's installer, which would
install upstream Codex in this program's place. jjcn keeps the update loop and makes its
download always fail: the only update is `jjcn app-server daemon update --from-cli`.
