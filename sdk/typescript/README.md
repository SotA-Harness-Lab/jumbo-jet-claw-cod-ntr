# Codex SDK

Embed the agent in your workflows and apps. The TypeScript SDK spawns `jjcn exec --experimental-json` and reads JSONL events from its stdout.

## Installation

The SDK is built from this repository; it is on no package index.

```bash
cd <JJCN_CHECKOUT>/sdk/typescript
pnpm install
pnpm build
cd <YOUR_PROJECT>
npm install <JJCN_CHECKOUT>/sdk/typescript
```

Requires Node.js 18+ and `jjcn` on `PATH` to use, and the Node.js version in the repository's `.nvmrc` to build.

## Quickstart

```typescript
import { Codex } from "@openai/codex-sdk";

const codex = new Codex();
const thread = codex.startThread();
const turn = await thread.run("Diagnose the test failure and propose a fix");

console.log(turn.finalResponse);
console.log(turn.items);
```

To start a `jjcn` that is not on `PATH`, pass its path:

```typescript
const codex = new Codex({ codexPathOverride: "<JJCN_BINARY>" });
```

`<JJCN_BINARY>` is `codex-rs/target/debug/jjcn` after `cargo build -p codex-cli --bin jjcn`.

Call `run()` again on the same `Thread` to continue the conversation. It throws when the turn fails.

```typescript
const nextTurn = await thread.run("Implement the fix");
```

### Streaming responses

`run()` buffers events until the turn finishes. `runStreamed()` returns an async generator of events instead.

```typescript
const { events } = await thread.runStreamed("Diagnose the test failure and propose a fix");

for await (const event of events) {
  switch (event.type) {
    case "item.completed":
      console.log("item", event.item);
      break;
    case "turn.completed":
      console.log("usage", event.usage);
      break;
  }
}
```

### Structured output

Pass a JSON schema for a turn's final response as a plain object.

```typescript
const schema = {
  type: "object",
  properties: {
    summary: { type: "string" },
    status: { type: "string", enum: ["ok", "action_required"] },
  },
  required: ["summary", "status"],
  additionalProperties: false,
} as const;

const turn = await thread.run("Summarize repository status", { outputSchema: schema });
console.log(turn.finalResponse);
```

A [Zod schema](https://github.com/colinhacks/zod) is converted with [`zod-to-json-schema`](https://www.npmjs.com/package/zod-to-json-schema), `target` set to `"openAi"`.

```typescript
const turn = await thread.run("Summarize repository status", {
  outputSchema: zodToJsonSchema(schema, { target: "openAi" }),
});
```

### Attaching images

Text entries are joined with blank lines into the prompt; each image path is passed to the CLI with `--image`.

```typescript
const turn = await thread.run([
  { type: "text", text: "Describe these screenshots" },
  { type: "local_image", path: "./ui.png" },
  { type: "local_image", path: "./diagram.jpg" },
]);
```

### Resuming an existing thread

Threads are persisted in `$CODEX_HOME/sessions` (`~/.codex/sessions`). `thread.id` is set once the first turn starts; pass it to `resumeThread()` later.

```typescript
const thread = codex.resumeThread("<THREAD_ID>");
await thread.run("Implement the fix");
```

### Working directory

The CLI runs in the current working directory and refuses one outside a Git repository unless `skipGitRepoCheck` is set.

```typescript
const thread = codex.startThread({
  workingDirectory: "<PROJECT_DIR>",
  skipGitRepoCheck: true,
});
```

### Cancelling a turn

```typescript
const controller = new AbortController();
const turn = thread.run("Implement the fix", { signal: controller.signal });
controller.abort();
```

## Options

`new Codex(options)`:

| Option              | Meaning                                                                                                         |
| ------------------- | --------------------------------------------------------------------------------------------------------------- |
| `codexPathOverride` | Path of the executable to spawn. Without it, the `jjcn` found on `PATH`; with `env`, on its `PATH`.             |
| `baseUrl`           | Passed as `--config openai_base_url=...`.                                                                       |
| `apiKey`            | Set as `CODEX_API_KEY` in the CLI's environment.                                                                |
| `config`            | Object flattened into dotted paths and passed as repeated `--config key=value`, values as TOML literals.        |
| `configOverrides`   | Raw `--config` strings, passed unchanged after `config`; for keys that dotted paths cannot express.             |
| `env`               | The CLI's whole environment; `process.env` is then not inherited. `CODEX_API_KEY` from `apiKey` is still added. |

On the command line, `config` comes first, then `configOverrides`, then `baseUrl` and the thread's options.

```typescript
const codex = new Codex({
  config: { default_permissions: "audit", sandbox_workspace_write: { network_access: true } },
  configOverrides: ['permissions.audit.filesystem={":root"="read","<PROJECT_DIR>/.env"="deny"}'],
});
```

`startThread(options)` and `resumeThread(id, options)`:

| Option                  | Meaning                                                                                                                |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `model`                 | `--model`.                                                                                                             |
| `threadSource`          | `--thread-source`, applied only when the thread is created.                                                            |
| `sandboxMode`           | `--sandbox`: `"read-only"`, `"workspace-write"` or `"danger-full-access"`.                                             |
| `workingDirectory`      | `--cd`.                                                                                                                |
| `additionalDirectories` | One `--add-dir` each.                                                                                                  |
| `skipGitRepoCheck`      | `--skip-git-repo-check`.                                                                                               |
| `modelReasoningEffort`  | `model_reasoning_effort`: `"minimal"`, `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"`, `"ultra"` or `"persistent"`. |
| `networkAccessEnabled`  | `sandbox_workspace_write.network_access`.                                                                              |
| `webSearchMode`         | `web_search`: `"disabled"`, `"cached"`, `"indexed"` or `"live"`.                                                       |
| `webSearchEnabled`      | `web_search` as `"live"` or `"disabled"`; ignored when `webSearchMode` is set.                                         |
| `approvalPolicy`        | `approval_policy`: `"never"`, `"on-request"`, `"on-failure"` or `"untrusted"`.                                         |

`run(input, options)` and `runStreamed(input, options)`:

| Option               | Meaning                                                                                      |
| -------------------- | -------------------------------------------------------------------------------------------- |
| `outputSchema`       | JSON schema of the final response.                                                           |
| `signal`             | `AbortSignal` that cancels the turn.                                                         |
| `cyberAccessProgram` | `--cyber-access-program`: `"standard"`, `"daybreak_blue"` or `"daybreak_red"`. Experimental. |

## Developing the SDK

From `sdk/typescript`:

| Command          | Does                                                        |
| ---------------- | ----------------------------------------------------------- |
| `pnpm typecheck` | Checks source, tests and samples without building (`tsrs`). |
| `pnpm build`     | Checks and emits `dist/` with bundled declarations.         |
| `pnpm lint`      | Runs Oxlint.                                                |
| `pnpm test`      | Checks types once, then runs Jest.                          |

To run a sample, build first, then:

```bash
node samples/basic_streaming.ts
```

The samples start the `jjcn` found on `PATH`, or the executable named by `CODEX_EXECUTABLE`:

```bash
CODEX_EXECUTABLE=<JJCN_BINARY> node samples/basic_streaming.ts
```
