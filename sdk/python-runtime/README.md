# Codex CLI Runtime for Python SDK

Template of `openai-codex-cli-bin`, a wheel that carries a CLI binary. The tree
holds no binary: a wheel is staged from a Codex package for one platform. The
Python SDK does not depend on the wheel; it starts the `jjcn` found on `PATH`.

## Stage a wheel

From `sdk/python`:

```bash
uv run python scripts/update_sdk_artifacts.py stage-runtime <STAGING_DIR> <CODEX_PACKAGE> --codex-version <VERSION>
uv build --wheel <STAGING_DIR>
```

`<CODEX_PACKAGE>` is a directory or `.tar.gz` archive holding `codex-package.json`,
`bin/codex`, `bin/codex-code-mode-host` (both with `.exe` on Windows),
`codex-resources/` and `codex-path/`.

The wheel takes the platform tag of the machine that builds it. For another one,
pass `--platform-tag <TAG>` (such as `manylinux_2_17_x86_64`) when staging.

The package is wheel-only: building an sdist fails.

## Python API

`codex_cli_bin` exports:

| Function                | Returns                                          |
| ----------------------- | ------------------------------------------------ |
| `bundled_codex_path()`  | Path of the packaged binary.                     |
| `bundled_package_dir()` | Directory that holds `codex-package.json`.       |
| `bundled_path_dir()`    | The package's `codex-path` directory, or `None`. |
