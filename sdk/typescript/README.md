# Codex SDK

Embed the agent in your workflows and apps. The TypeScript SDK starts `jjcn app-server` for each turn, exchanges JSON-RPC messages with it over standard input and output, then closes the process. It resumes the saved thread by ID on later calls, so you can keep using the same `Thread` object.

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

### Calling TypeScript functions (experimental)

Pass `tools` on the first call to `run()` or `runStreamed()` to register your application's functions.
The result still includes the assistant's final response, completed items and token usage when you
use `run()`.

```typescript
import { Codex, type FunctionTool } from "@openai/codex-sdk";

const quantity: FunctionTool = {
  name: "quantity",
  description: "Return the available quantity of an item as a decimal string.",
  inputSchema: {
    type: "object",
    properties: { item: { type: "string" } },
    required: ["item"],
    additionalProperties: false,
  },
  execute(args) {
    if (!args || typeof args !== "object" || !("item" in args) || args.item !== "bolts") {
      throw new Error("Unknown item");
    }
    return "21";
  },
};

const codex = new Codex({ config: { features: { code_mode: true } } });
const thread = codex.startThread();
const turn = await thread.run("Look up the quantity of bolts and double it.", {
  tools: [quantity],
  signal: AbortSignal.timeout(60_000),
});
console.log(turn.finalResponse);

const resumed = codex.resumeThread(thread.id!);
const { events } = await resumed.runStreamed("Check the quantity again.", { tools: [quantity] });
for await (const event of events) {
  if (event.type === "item.completed") console.log(event.item);
}
```

Depending on the model's tool settings, the agent can call `quantity` directly or run
`text(2 * Number(await tools.quantity({ item: "bolts" })))` in Code Mode. The script receives the
string before it continues. A callback can also return a promise for a string.

App Server saves the tool names, descriptions and schemas with the thread. Start a new thread to
change them. On each later turn, including after `resumeThread()`, pass the definitions and callbacks
you want to enable again. App Server restores the original definitions by name. It can still show an
omitted tool to the model, but a call to that tool fails without running a previous callback.

Callbacks run in your Node process with your application's permissions. Validate arguments and
authorize side effects. Several calls can run concurrently. Use the second argument,
`{ callId, signal }`, to identify a call and cancel pending work. If a callback throws, the model
receives a generic tool failure and can continue the turn.

### Streaming responses

`run()` buffers events until the turn finishes. `runStreamed()` returns an async generator of events instead.

If a turn fails, the stream yields `turn.failed` and throws on the next read. To catch the
failure, wrap the `for await` loop in `try/catch`. An `error` event alone can precede a retry.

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

Text entries are joined with blank lines into one prompt, and the local image paths are sent alongside it.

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

`resumeThread()` also takes a thread's title. Save `thread.id` rather than the title: a title can become ambiguous after a rename, and the SDK then rejects the turn before sending your prompt. If no title matches, it starts a new thread.

### Working directory

The agent runs in the current working directory. The SDK refuses one outside a Git repository unless `skipGitRepoCheck` is set.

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
| `codexPathOverride` | Path of the executable to spawn. Without it, the `jjcn` found on `PATH`; with `env`, on its `PATH`. A binary or wrapper named here must support `app-server --listen stdio://` and exchange JSON-RPC messages over standard input and output. |
| `baseUrl`           | Passed as `--config openai_base_url=...`.                                                                       |
| `apiKey`            | The API key to sign in with. It takes precedence over `CODEX_API_KEY` in the CLI's environment; without either, your saved login is used. |
| `config`            | Object flattened into dotted paths and passed as repeated `--config key=value`, values as TOML literals.        |
| `configOverrides`   | Raw `--config` strings, passed unchanged after `config`; for keys that dotted paths cannot express.             |
| `env`               | The CLI's whole environment; `process.env` is then not inherited. `CODEX_API_KEY` from `apiKey` is still added. |

On the command line, `config` comes first, then `configOverrides`, then `baseUrl` and the thread's options.

The SDK keeps `apiKey` and `CODEX_API_KEY` in memory and leaves your saved login unchanged. If your organization blocks in-memory credential storage, the turn fails.

```typescript
const codex = new Codex({
  config: { default_permissions: "audit", sandbox_workspace_write: { network_access: true } },
  configOverrides: ['permissions.audit.filesystem={":root"="read","<PROJECT_DIR>/.env"="deny"}'],
});
```

`startThread(options)` and `resumeThread(id, options)`:

| Option                  | Meaning                                                                                                                |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `model`                 | The model.                                                                                                             |
| `threadSource`          | The thread's source classification, applied only when the thread is created. Default: `"user"`.                        |
| `sandboxMode`           | `"read-only"`, `"workspace-write"` or `"danger-full-access"`.                                                          |
| `workingDirectory`      | The directory the agent runs in.                                                                                       |
| `additionalDirectories` | More workspace roots, relative to the working directory.                                                               |
| `skipGitRepoCheck`      | Allows a working directory outside a Git repository.                                                                   |
| `modelReasoningEffort`  | The reasoning effort: `"minimal"`, `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"`, `"ultra"` or `"persistent"`. |
| `networkAccessEnabled`  | `sandbox_workspace_write.network_access`. With `false`, the SDK rejects the turn before sending your prompt when the effective sandbox still allows network access: set `sandboxMode` too. |
| `webSearchMode`         | `web_search`: `"disabled"`, `"cached"`, `"indexed"` or `"live"`.                                                       |
| `webSearchEnabled`      | `web_search` as `"live"` or `"disabled"`; ignored when `webSearchMode` is set.                                         |
| `approvalPolicy`        | `approval_policy`: `"never"`, `"on-request"`, `"on-failure"` or `"untrusted"`.                                         |

To resume a thread with workspace writes and no network access, use both options:

```typescript
const thread = codex.resumeThread("<THREAD_ID>", {
  sandboxMode: "workspace-write",
  networkAccessEnabled: false,
});
await thread.run("Run the tests using the installed dependencies");
```

`run(input, options)` and `runStreamed(input, options)`:

| Option               | Meaning                                                                                      |
| -------------------- | -------------------------------------------------------------------------------------------- |
| `outputSchema`       | JSON schema of the final response.                                                           |
| `signal`             | `AbortSignal` that cancels the turn.                                                         |
| `tools`              | Functions of your application the agent may call. Experimental.                              |
| `cyberAccessProgram` | `"standard"`, `"daybreak_blue"` or `"daybreak_red"`. Experimental. |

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
