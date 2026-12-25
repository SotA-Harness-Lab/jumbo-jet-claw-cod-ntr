// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: the default executable is the jjcn found on PATH
import { spawn } from "node:child_process";
import { accessSync, constants, statSync } from "node:fs";
import path from "node:path";

import { appServerAuthArgs } from "./appServerAuth";
import type { CodexConfigObject, CodexConfigValue, CodexOptions } from "./codexOptions";
import { envKey } from "./env";

const INTERNAL_ORIGINATOR_ENV = "CODEX_INTERNAL_ORIGINATOR_OVERRIDE";
const TYPESCRIPT_SDK_ORIGINATOR = "codex_sdk_ts";
const DEFAULT_EXECUTABLE_NAME = "jjcn";

/** Find the executable once, then start an independent stdio server for each turn. */
export class CodexCli {
  private readonly executablePath: string;
  readonly options: CodexOptions;

  constructor(options: CodexOptions) {
    this.options = options;
    const executable = options.codexPathOverride;
    if (executable) {
      // Preserve relative overrides when the server starts in a different working directory.
      this.executablePath =
        executable.includes("/") || executable.includes(path.sep)
          ? path.resolve(executable)
          : executable;
    } else {
      // An absolute path, so that a server started in another working directory runs the same file.
      this.executablePath = path.resolve(findExecutableOnPath(options.env ?? process.env));
    }
  }

  startAppServer(cwd: string, config: CodexConfigObject, apiKey?: string) {
    const { config: defaults, configOverrides, baseUrl } = this.options;
    const overrides = [
      ...serializeConfigOverrides(defaults ?? {}),
      ...(configOverrides ?? []),
      ...(baseUrl ? [`openai_base_url=${toTomlValue(baseUrl, "openai_base_url")}`] : []),
      ...serializeConfigOverrides(config),
    ];
    const env: Record<string, string> = {};
    for (const [key, value] of Object.entries(this.options.env ?? process.env)) {
      if (value !== undefined) env[key] = value;
    }
    env[envKey(env, INTERNAL_ORIGINATOR_ENV)] ||= TYPESCRIPT_SDK_ORIGINATOR;
    if (apiKey) env[envKey(env, "CODEX_API_KEY")] = apiKey;
    let executable = this.executablePath;
    // Starting in a project must not redirect credentials or executable lookup into it.
    if (cwd !== process.cwd()) {
      for (const name of ["CODEX_HOME", "HOME", "USERPROFILE"]) {
        const key = envKey(env, name);
        const value = env[key];
        if (value) env[key] = resolveCallerPath(value);
      }
      const key = envKey(env, "PATH");
      const dirs = env[key] === undefined ? undefined : resolveSearchPath(env[key]);
      if (dirs) {
        env[key] = dirs
          .map((dir) => (dir.includes(path.delimiter) ? `"${dir}"` : dir))
          .join(path.delimiter);
      }
      // On Windows libuv searches the child's cwd before PATH, even for absolute PATH entries.
      if (process.platform === "win32" && !path.isAbsolute(executable)) {
        // Node uses the host PATH for lookup if a custom environment omits it.
        const search = dirs ?? resolveSearchPath(process.env[envKey(process.env, "PATH")] ?? "");
        executable = resolveWindowsOverride(executable, search);
      }
    }
    return spawn(
      executable,
      [
        "app-server",
        "--listen",
        "stdio://",
        ...overrides.flatMap((override) => ["--config", override]),
        ...appServerAuthArgs(apiKey),
      ],
      { cwd, env, windowsHide: true },
    );
  }
}

function resolveCallerPath(dir: string): string {
  // Windows considers \home absolute, but its drive changes with the working directory.
  return process.platform === "win32" || !path.isAbsolute(dir) ? path.resolve(dir) : dir;
}

function resolveSearchPath(searchPath: string): string[] {
  if (process.platform !== "win32") return searchPath.split(path.delimiter).map(resolveCallerPath);

  // Like libuv, skip separators inside quoted Windows paths. Strip the quotes
  // before resolving a relative entry against the caller's directory.
  const dirs: string[] = [];
  let start = 0;
  while (start < searchPath.length) {
    const quote = searchPath[start];
    const quoted = quote === '"' || quote === "'";
    let end = start;
    if (quoted) {
      end = searchPath.indexOf(quote, start + 1);
      if (end < 0) throw new Error("Unterminated quote in Windows PATH");
    }
    end = searchPath.indexOf(path.delimiter, end);
    if (end < 0) end = searchPath.length;
    const entry = searchPath.slice(start, end);
    const dir = quoted && entry.endsWith(quote) ? entry.slice(1, -1) : entry;
    if (dir) dirs.push(resolveCallerPath(dir));
    start = end + 1;
  }
  return dirs;
}

function resolveWindowsOverride(name: string, dirs: string[]): string {
  const names = [`${name}.com`, `${name}.exe`];
  if (path.extname(name)) names.unshift(name);
  for (const dir of dirs) {
    for (const file of names) {
      const candidate = path.resolve(dir, file);
      if (isFile(candidate)) return candidate;
    }
  }
  // Never let spawn repeat the search inside the project.
  throw new Error(`Unable to locate ${name} on PATH. Set codexPathOverride to an absolute path.`);
}

// Match the error emitted by spawn when a turn is cancelled after launch.
export function abortError(signal: AbortSignal): Error {
  return Object.assign(new Error("The operation was aborted", { cause: signal.reason }), {
    name: "AbortError",
    code: "ABORT_ERR",
  });
}

function serializeConfigOverrides(configOverrides: CodexConfigObject): string[] {
  const overrides: string[] = [];
  flattenConfigOverrides(configOverrides, "", overrides);
  return overrides;
}

function flattenConfigOverrides(
  value: CodexConfigValue,
  prefix: string,
  overrides: string[],
): void {
  if (!isPlainObject(value)) {
    if (prefix) {
      overrides.push(`${prefix}=${toTomlValue(value, prefix)}`);
      return;
    } else {
      throw new Error("Codex config overrides must be a plain object");
    }
  }

  const entries = Object.entries(value);
  if (!prefix && entries.length === 0) {
    return;
  }

  if (prefix && entries.length === 0) {
    overrides.push(`${prefix}={}`);
    return;
  }

  for (const [key, child] of entries) {
    if (!key) {
      throw new Error("Codex config override keys must be non-empty strings");
    }
    if (child === undefined) {
      continue;
    }
    const path = prefix ? `${prefix}.${key}` : key;
    if (isPlainObject(child)) {
      flattenConfigOverrides(child, path, overrides);
    } else {
      overrides.push(`${path}=${toTomlValue(child, path)}`);
    }
  }
}

function toTomlValue(value: CodexConfigValue, path: string): string {
  if (typeof value === "string") {
    return JSON.stringify(value);
  } else if (typeof value === "number") {
    if (!Number.isFinite(value)) {
      throw new Error(`Codex config override at ${path} must be a finite number`);
    }
    return `${value}`;
  } else if (typeof value === "boolean") {
    return value ? "true" : "false";
  } else if (Array.isArray(value)) {
    const rendered = value.map((item, index) => toTomlValue(item, `${path}[${index}]`));
    return `[${rendered.join(", ")}]`;
  } else if (isPlainObject(value)) {
    const parts: string[] = [];
    for (const [key, child] of Object.entries(value)) {
      if (!key) {
        throw new Error("Codex config override keys must be non-empty strings");
      }
      if (child === undefined) {
        continue;
      }
      parts.push(`${formatTomlKey(key)} = ${toTomlValue(child, `${path}.${key}`)}`);
    }
    return `{${parts.join(", ")}}`;
  } else if (value === null) {
    throw new Error(`Codex config override at ${path} cannot be null`);
  } else {
    const typeName = typeof value;
    throw new Error(`Unsupported Codex config override value at ${path}: ${typeName}`);
  }
}

const TOML_BARE_KEY = /^[A-Za-z0-9_-]+$/;
function formatTomlKey(key: string): string {
  return TOML_BARE_KEY.test(key) ? key : JSON.stringify(key);
}

function isPlainObject(value: unknown): value is CodexConfigObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * Returns the path of the `jjcn` executable found in the directories of `env`'s `PATH`.
 */
export function findExecutableOnPath(
  env: Record<string, string | undefined>,
  platform: NodeJS.Platform = process.platform,
): string {
  const isWindows = platform === "win32";
  const pathKey = isWindows
    ? (Object.keys(env).find((key) => key.toLowerCase() === "path") ?? "PATH")
    : "PATH";
  const extensions = isWindows
    ? (env.PATHEXT ?? ".EXE;.CMD;.BAT;.COM").split(";").filter((ext) => ext.length > 0)
    : [""];

  for (const dir of (env[pathKey] ?? "").split(path.delimiter)) {
    if (dir.length === 0) {
      continue;
    }
    for (const extension of extensions) {
      const candidate = path.join(dir, `${DEFAULT_EXECUTABLE_NAME}${extension}`);
      if (isExecutableFile(candidate, isWindows)) {
        return candidate;
      }
    }
  }

  throw new Error(
    `\`${DEFAULT_EXECUTABLE_NAME}\` was not found on PATH. Put the directory of the ${DEFAULT_EXECUTABLE_NAME} executable on PATH, or set the codexPathOverride option to its path.`,
  );
}

function isExecutableFile(filePath: string, isWindows: boolean): boolean {
  if (!isFile(filePath)) {
    return false;
  }
  if (isWindows) {
    return true;
  }
  try {
    accessSync(filePath, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

function isFile(filePath: string): boolean {
  try {
    return statSync(filePath).isFile();
  } catch {
    return false;
  }
}
