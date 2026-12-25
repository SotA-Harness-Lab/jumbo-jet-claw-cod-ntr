// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: tests of finding jjcn on PATH
import * as child_process from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

import { describe, expect, it } from "@jest/globals";

import { appServerApiKey } from "../src/appServerAuth";
import { CodexCli, findExecutableOnPath } from "../src/cli";
import type { CodexConfigObject } from "../src/codexOptions";

jest.mock("node:child_process", () => ({ spawn: jest.fn() }));

const spawnMock = jest.mocked(child_process.spawn);
describe("CodexCli", () => {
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
      spawnMock.mockClear();
      const cli = new CodexCli({ codexPathOverride: "codex", config, configOverrides });
      cli.startAppServer(process.cwd(), {});
      expect(spawnMock.mock.calls[0]?.[1]).toEqual([
        "app-server",
        "--listen",
        "stdio://",
        ...expectedOverrides.flatMap((override) => ["--config", override]),
      ]);
    },
  );

  it("keeps raw overrides before managed settings and every credential out of argv", () => {
    spawnMock.mockClear();
    const cli = new CodexCli({
      codexPathOverride: "./bin/codex",
      env: { CODEX_HOME: "/tmp/codex-home", CUSTOM_ENV: "custom" },
      config: { approval_policy: "never" },
      configOverrides: [
        'approval_policy="on-failure"',
        'openai_base_url="https://raw.example.test"',
      ],
      baseUrl: "https://managed.example.test",
    });
    cli.startAppServer("/work", { approval_policy: "on-request" }, "test-key");
    const [file, args, options] = spawnMock.mock.calls[0]!;
    expect(file).toBe(path.resolve("bin/codex"));
    expect(args).toEqual([
      "app-server",
      "--listen",
      "stdio://",
      "--config",
      'approval_policy="never"',
      "--config",
      'approval_policy="on-failure"',
      "--config",
      'openai_base_url="https://raw.example.test"',
      "--config",
      'openai_base_url="https://managed.example.test"',
      "--config",
      'approval_policy="on-request"',
      "--config",
      'cli_auth_credentials_store="ephemeral"',
    ]);
    expect(options).toMatchObject({ cwd: "/work" });
    expect(options?.env).toEqual({
      CODEX_HOME: path.resolve("/tmp/codex-home"),
      CUSTOM_ENV: "custom",
      CODEX_INTERNAL_ORIGINATOR_OVERRIDE: "codex_sdk_ts",
      CODEX_API_KEY: "test-key",
    });
  });

  it("keeps relative credentials and executable paths anchored to the caller", () => {
    spawnMock.mockClear();
    const env = { CODEX_HOME: "./.runtime", PATH: `./bin${path.delimiter}.` };
    new CodexCli({ codexPathOverride: "./bin/codex", env }).startAppServer(
      path.resolve("project"),
      {},
    );
    expect(spawnMock.mock.calls[0]?.[2]?.env).toMatchObject({
      CODEX_HOME: path.resolve(".runtime"),
      PATH: [path.resolve("bin"), process.cwd()].join(path.delimiter),
    });
    expect(env.CODEX_HOME).toBe("./.runtime");
  });

  it("keeps rooted Windows paths on the caller's drive when the project is on another", () => {
    spawnMock.mockClear();
    const platform = Object.getOwnPropertyDescriptor(process, "platform")!;
    const { resolve, isAbsolute } = path.win32;
    const absolute = jest.spyOn(path, "isAbsolute").mockImplementation(isAbsolute);
    const caller = jest
      .spyOn(path, "resolve")
      .mockImplementation((...parts) => resolve("C:\\caller", ...parts));
    const delimiter = jest.replaceProperty(path, "delimiter", ";");
    Object.defineProperty(process, "platform", { value: "win32" });
    try {
      const env = { CODEX_HOME: "/account", HOME: "/home", USERPROFILE: "\\user", Path: "/bin" };
      new CodexCli({ codexPathOverride: "./codex.exe", env }).startAppServer("D:\\project", {});
    } finally {
      Object.defineProperty(process, "platform", platform);
      delimiter.restore();
      caller.mockRestore();
      absolute.mockRestore();
    }
    expect(spawnMock.mock.calls[0]?.[2]?.env).toMatchObject({
      CODEX_HOME: "C:\\account",
      HOME: "C:\\home",
      USERPROFILE: "C:\\user",
      Path: "C:\\bin",
    });
  });

  it.each([
    ['"', "Program Files"],
    ["'", "Program Files"],
    ['"', "Tools" + path.delimiter + "SDK"],
    ["", "Team's tools'"],
  ])("selects the first Windows PATH entry with quotes %s and name %s", (quote, name) => {
    spawnMock.mockClear();
    const home = process.env.CODEX_HOME!;
    const project = path.join(home, "project");
    const trusted = path.join(home, name);
    const later = path.join(home, "later");
    mkdirSync(project);
    mkdirSync(trusted, { recursive: true });
    mkdirSync(later);
    writeFileSync(path.join(project, "codex.exe"), "decoy");
    writeFileSync(path.join(trusted, "codex.exe"), "trusted");
    writeFileSync(path.join(later, "codex.exe"), "later");
    const searchPath = quote + trusted + quote + path.delimiter + later;
    const platform = Object.getOwnPropertyDescriptor(process, "platform")!;
    const host = jest.replaceProperty(process, "env", { Path: searchPath, HOST_ONLY: "private" });
    Object.defineProperty(process, "platform", { value: "win32" });
    try {
      const cli = new CodexCli({ codexPathOverride: "codex", env: { Path: searchPath } });
      cli.startAppServer(project, {});
      expect(spawnMock.mock.calls[0]?.[0]).toBe(path.join(trusted, "codex.exe"));
      expect(spawnMock.mock.calls[0]?.[2]?.cwd).toBe(project);

      const isolated = new CodexCli({ codexPathOverride: "codex", env: { CODEX_HOME: home } });
      isolated.startAppServer(project, {});
      expect(spawnMock.mock.calls[1]?.[0]).toBe(path.join(trusted, "codex.exe"));
      expect(spawnMock.mock.calls[1]?.[2]?.env).toEqual({
        CODEX_HOME: home,
        CODEX_INTERNAL_ORIGINATOR_OVERRIDE: "codex_sdk_ts",
      });

      const missing = new CodexCli({
        codexPathOverride: "codex",
        env: { PATH: path.join(home, "missing") },
      });
      expect(() => missing.startAppServer(project, {})).toThrow(/codex/);
      expect(spawnMock).toHaveBeenCalledTimes(2);
    } finally {
      Object.defineProperty(process, "platform", platform);
      host.restore();
    }
  });

  it.each(["linux", "win32"])("resolves environment names as Node does on %s", (platform) => {
    spawnMock.mockClear();
    const env = {
      Codex_Home: "./.runtime",
      Home: "./home",
      UserProfile: "./profile",
      Codex_Internal_Originator_Override: "custom",
      Codex_Api_Key: "from-env",
      PaTh: "./bin",
    };
    const original = Object.getOwnPropertyDescriptor(process, "platform")!;
    Object.defineProperty(process, "platform", { value: platform });
    try {
      const cli = new CodexCli({ codexPathOverride: "./bin/codex", env });
      const key = appServerApiKey(cli.options);
      expect(key).toBe(platform === "win32" ? "from-env" : undefined);
      cli.startAppServer(path.resolve("project"), {}, key);
      expect(spawnMock.mock.calls[0]?.[2]?.env).toEqual(
        platform === "win32"
          ? {
              ...env,
              Codex_Home: path.resolve(".runtime"),
              Home: path.resolve("home"),
              UserProfile: path.resolve("profile"),
              PaTh: path.resolve("bin"),
            }
          : { ...env, CODEX_INTERNAL_ORIGINATOR_OVERRIDE: "codex_sdk_ts" },
      );
      expect(env.Codex_Home).toBe("./.runtime");
    } finally {
      Object.defineProperty(process, "platform", original);
    }
  });

  it("finds jjcn in the directories of PATH", () => {
    const emptyDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-empty-"));
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, "jjcn");
    writeFileSync(binary, "");
    chmodSync(binary, 0o755);

    expect(findExecutableOnPath({ PATH: [emptyDir, binDir].join(path.delimiter) }, "linux")).toBe(
      binary,
    );
  });

  it("skips a jjcn file that is not executable", () => {
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, "jjcn");
    writeFileSync(binary, "");
    chmodSync(binary, 0o644);

    expect(() => findExecutableOnPath({ PATH: binDir }, "linux")).toThrow(/was not found on PATH/);
  });

  it("uses PATHEXT and the Path key on Windows", () => {
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, "jjcn.EXE");
    writeFileSync(binary, "");

    expect(findExecutableOnPath({ Path: binDir, PATHEXT: ".COM;.EXE" }, "win32")).toBe(binary);
  });

  it("names jjcn and codexPathOverride when jjcn is not on PATH", () => {
    const emptyDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-empty-"));

    expect(() => findExecutableOnPath({ PATH: emptyDir }, "linux")).toThrow(
      /`jjcn` was not found on PATH.*codexPathOverride/,
    );
    expect(() => new CodexCli({ env: { PATH: emptyDir } })).toThrow(/`jjcn` was not found on PATH/);
    expect(() => new CodexCli({ env: {} })).toThrow(/`jjcn` was not found on PATH/);
  });

  it("starts the jjcn found on PATH when no path is given", () => {
    spawnMock.mockClear();
    const binDir = mkdtempSync(path.join(tmpdir(), "jjcn-sdk-bin-"));
    const binary = path.join(binDir, "jjcn");
    writeFileSync(binary, "");
    chmodSync(binary, 0o755);

    new CodexCli({ env: { PATH: binDir } }).startAppServer(process.cwd(), {});

    expect(spawnMock.mock.calls[0]?.[0]).toBe(path.resolve(binary));
  });

  it("prefers an explicit path over PATH", () => {
    spawnMock.mockClear();
    const explicit = path.resolve("/explicit/jjcn");

    new CodexCli({ codexPathOverride: explicit, env: {} }).startAppServer(process.cwd(), {});

    expect(spawnMock.mock.calls[0]?.[0]).toBe(explicit);
  });
});
