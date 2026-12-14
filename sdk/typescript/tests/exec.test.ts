// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: tests of finding jjcn on PATH
import * as child_process from "node:child_process";
import { EventEmitter } from "node:events";
import { chmodSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { PassThrough } from "node:stream";

import { describe, expect, it } from "@jest/globals";

import type { CodexConfigObject } from "../src/codexOptions";

jest.mock("node:child_process", () => {
  const actual = jest.requireActual<typeof import("node:child_process")>("node:child_process");
  return { ...actual, spawn: jest.fn() };
});

const _actualChildProcess =
  jest.requireActual<typeof import("node:child_process")>("node:child_process");
const spawnMock = child_process.spawn as jest.MockedFunction<typeof _actualChildProcess.spawn>;

class FakeChildProcess extends EventEmitter {
  stdin = new PassThrough();
  stdout = new PassThrough();
  stderr = new PassThrough();
  killed = false;

  kill(): boolean {
    this.killed = true;
    return true;
  }
}

function createEarlyExitChild(exitCode = 2): FakeChildProcess {
  const child = new FakeChildProcess();
  setImmediate(() => {
    child.stderr.write("boom");
    child.emit("exit", exitCode, null);
    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
    });
  });
  return child;
}

const delay = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("CodexExec", () => {
  it("rejects when exit happens before stdout closes", async () => {
    const { CodexExec } = await import("../src/exec");
    const child = createEarlyExitChild();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    const exec = new CodexExec("codex");
    const runPromise = (async () => {
      for await (const _ of exec.run({ input: "hi" })) {
        // no-op
      }
    })().then(
      () => ({ status: "resolved" as const }),
      (error) => ({ status: "rejected" as const, error }),
    );

    const result = await Promise.race([
      runPromise,
      delay(500).then(() => ({ status: "timeout" as const })),
    ]);

    expect(result.status).toBe("rejected");
    if (result.status === "rejected") {
      expect(result.error).toBeInstanceOf(Error);
      expect(result.error.message).toMatch(/Codex Exec exited/);
    }
  });

  it("places resume args before image args", async () => {
    const { CodexExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new CodexExec("codex");
    for await (const _ of exec.run({ input: "hi", images: ["img.png"], threadId: "thread-id" })) {
      // no-op
    }

    const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
    expect(commandArgs).toBeDefined();
    const resumeIndex = commandArgs!.indexOf("resume");
    const imageIndex = commandArgs!.indexOf("--image");
    expect(resumeIndex).toBeGreaterThan(-1);
    expect(imageIndex).toBeGreaterThan(-1);
    expect(resumeIndex).toBeLessThan(imageIndex);
  });

  const configOverrideCases: {
    name: string;
    config?: CodexConfigObject;
    configOverrides?: string[];
    expectedOverrides: string[];
  }[] = [
    {
      name: "ordinary and dotted structured keys without changing their meaning",
      config: {
        model_providers: { "mock.name": "Mock provider" },
        "features.shell_snapshot": false,
        features: { plugins: false },
        sandbox_workspace_write: { network_access: true },
      },
      expectedOverrides: [
        'model_providers.mock.name="Mock provider"',
        "features.shell_snapshot=false",
        "features.plugins=false",
        "sandbox_workspace_write.network_access=true",
      ],
    },
    {
      name: "raw inline filesystem permissions without altering literal map keys",
      configOverrides: [
        'permissions.worker.filesystem={glob_scan_max_depth=4,":root"="read",":workspace_roots"="read","/repo/.env"="deny","/repo/**/*.pem"="deny","/repo/with spaces/.env"="deny","C:\\\\repo\\\\secret.env"="deny"}',
      ],
      expectedOverrides: [
        'permissions.worker.filesystem={glob_scan_max_depth=4,":root"="read",":workspace_roots"="read","/repo/.env"="deny","/repo/**/*.pem"="deny","/repo/with spaces/.env"="deny","C:\\\\repo\\\\secret.env"="deny"}',
      ],
    },
    {
      name: "raw profile names containing periods and spaces",
      configOverrides: [
        'permissions={"scan.profile with spaces"={filesystem={":root"="read","/repo/.env"="deny"}}}',
      ],
      expectedOverrides: [
        'permissions={"scan.profile with spaces"={filesystem={":root"="read","/repo/.env"="deny"}}}',
      ],
    },
    {
      name: "structured overrides before ordered raw overrides and duplicates",
      config: { approval_policy: "never", features: { plugins: false } },
      configOverrides: ['approval_policy="on-failure"', 'approval_policy="on-request"'],
      expectedOverrides: [
        'approval_policy="never"',
        "features.plugins=false",
        'approval_policy="on-failure"',
        'approval_policy="on-request"',
      ],
    },
    {
      name: "an empty raw override list without changing structured configuration",
      config: { retry_budget: 3 },
      configOverrides: [],
      expectedOverrides: ["retry_budget=3"],
    },
  ];

  it.each(configOverrideCases)(
    "passes $name to the Codex CLI",
    async ({ config, configOverrides, expectedOverrides }) => {
      const { CodexExec } = await import("../src/exec");
      spawnMock.mockClear();
      const child = new FakeChildProcess();
      spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

      setImmediate(() => {
        child.stdout.end();
        child.stderr.end();
        child.emit("exit", 0, null);
      });

      const exec = new CodexExec("codex", undefined, config, configOverrides);
      for await (const _ of exec.run({ input: "hi" })) {
        // no-op
      }

      const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
      expect(commandArgs).toEqual([
        "exec",
        "--experimental-json",
        ...expectedOverrides.flatMap((override) => ["--config", override]),
      ]);
    },
  );

  it("passes the thread source when starting a new thread", async () => {
    const { CodexExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new CodexExec("codex");
    for await (const _ of exec.run({ input: "hi", threadSource: "automated_review" })) {
      // no-op
    }

    expect(spawnMock.mock.calls[0]?.[1]).toEqual([
      "exec",
      "--experimental-json",
      "--thread-source",
      "automated_review",
    ]);
  });

  it("lets SDK-managed and thread settings override raw configuration when resuming", async () => {
    const { CodexExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new CodexExec("codex", undefined, { approval_policy: "never" }, [
      'approval_policy="on-failure"',
      'openai_base_url="https://raw.example.test"',
      "sandbox_workspace_write={network_access=true}",
    ]);
    for await (const _ of exec.run({
      input: "resume with overrides",
      threadId: "thread-id",
      threadSource: "should_not_override",
      baseUrl: "https://managed.example.test",
      approvalPolicy: "on-request",
      networkAccessEnabled: false,
    })) {
      // no-op
    }

    const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
    expect(commandArgs).toEqual([
      "exec",
      "--experimental-json",
      "--config",
      'approval_policy="never"',
      "--config",
      'approval_policy="on-failure"',
      "--config",
      'openai_base_url="https://raw.example.test"',
      "--config",
      "sandbox_workspace_write={network_access=true}",
      "--config",
      'openai_base_url="https://managed.example.test"',
      "--config",
      "sandbox_workspace_write.network_access=false",
      "--config",
      'approval_policy="on-request"',
      "resume",
      "thread-id",
    ]);
  });

  it("allows overriding the env passed to the Codex CLI", async () => {
    const { CodexExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    process.env.CODEX_ENV_SHOULD_NOT_LEAK = "leak";

    try {
      const exec = new CodexExec("codex", {
        CODEX_HOME: "/tmp/codex-home",
        CUSTOM_ENV: "custom",
      });

      for await (const _ of exec.run({
        input: "custom env",
        apiKey: "test",
        baseUrl: "https://example.test",
      })) {
        // no-op
      }

      const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
      expect(commandArgs).toBeDefined();
      const spawnOptions = spawnMock.mock.calls[0]?.[2] as child_process.SpawnOptions | undefined;
      const spawnEnv = spawnOptions?.env as Record<string, string> | undefined;
      expect(spawnEnv).toBeDefined();
      if (!spawnEnv || !commandArgs) {
        throw new Error("Spawn args missing");
      }

      expect(spawnEnv.CODEX_HOME).toBe("/tmp/codex-home");
      expect(spawnEnv.CUSTOM_ENV).toBe("custom");
      expect(spawnEnv.CODEX_ENV_SHOULD_NOT_LEAK).toBeUndefined();
      expect(spawnEnv.CODEX_API_KEY).toBe("test");
      expect(spawnEnv.CODEX_INTERNAL_ORIGINATOR_OVERRIDE).toBeDefined();
      expect(commandArgs).toContain("--config");
      expect(commandArgs).toContain(`openai_base_url=${JSON.stringify("https://example.test")}`);
    } finally {
      delete process.env.CODEX_ENV_SHOULD_NOT_LEAK;
    }
  });

  it("finds jjcn in the directories of PATH", async () => {
    const { findExecutableOnPath } = await import("../src/exec");
    const emptyDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-empty-"));
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, "jjcn");
    writeFileSync(binary, "");
    chmodSync(binary, 0o755);

    expect(findExecutableOnPath({ PATH: [emptyDir, binDir].join(path.delimiter) }, "linux")).toBe(
      binary,
    );
  });

  it("skips a jjcn file that is not executable", async () => {
    const { findExecutableOnPath } = await import("../src/exec");
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, "jjcn");
    writeFileSync(binary, "");
    chmodSync(binary, 0o644);

    expect(() => findExecutableOnPath({ PATH: binDir }, "linux")).toThrow(/was not found on PATH/);
  });

  it("uses PATHEXT and the Path key on Windows", async () => {
    const { findExecutableOnPath } = await import("../src/exec");
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, "jjcn.EXE");
    writeFileSync(binary, "");

    expect(findExecutableOnPath({ Path: binDir, PATHEXT: ".COM;.EXE" }, "win32")).toBe(binary);
  });

  it("names jjcn and codexPathOverride when jjcn is not on PATH", async () => {
    const { CodexExec, findExecutableOnPath } = await import("../src/exec");
    const emptyDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-empty-"));

    expect(() => findExecutableOnPath({ PATH: emptyDir }, "linux")).toThrow(
      /`jjcn` was not found on PATH.*codexPathOverride/,
    );
    expect(() => new CodexExec(null, { PATH: emptyDir })).toThrow(/`jjcn` was not found on PATH/);
    expect(() => new CodexExec(null, {})).toThrow(/`jjcn` was not found on PATH/);
  });

  it("spawns the jjcn found on PATH when no path is given", async () => {
    const { CodexExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, process.platform === "win32" ? "jjcn.exe" : "jjcn");
    writeFileSync(binary, "");
    chmodSync(binary, 0o755);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new CodexExec(null, { PATH: binDir });
    for await (const _ of exec.run({ input: "default binary" })) {
      // no-op
    }

    expect(spawnMock.mock.calls[0]?.[0]).toBe(binary);
  });

  it("prefers an explicit path over PATH", async () => {
    const { CodexExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new CodexExec("/explicit/jjcn", {});
    for await (const _ of exec.run({ input: "explicit binary" })) {
      // no-op
    }

    expect(spawnMock.mock.calls[0]?.[0]).toBe("/explicit/jjcn");
  });
});
