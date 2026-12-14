# MCP client conformance

Tests the built `jjcn` executable against the official Model Context Protocol
client conformance suite, pinned to
`modelcontextprotocol/conformance@49103de6ed70804e940637bf3e9e29e4a3f54e64`. It
covers the protocols `2025-06-18`, `2025-11-25` and `2026-07-28`, over localhost
HTTP and stdio, with OAuth.

Needs the Node.js version in `.nvmrc` and Python 3.10 or later.

## Run the conformance gate

From the repository's root:

```bash
pnpm install --frozen-lockfile
cargo build --locked --manifest-path codex-rs/Cargo.toml -p codex-cli --bin jjcn
python3 scripts/mcp_conformance/run_codex_compliance.py \
  codex-rs/target/debug/jjcn \
  --conformance-cli node_modules/@modelcontextprotocol/conformance/dist/index.js \
  --baseline-report scripts/mcp_conformance/regression-baseline-v1.json \
  --report <REPORT_FILE>
```

Without `--conformance-cli`, the runner fetches the pinned suite with `npx`.

| Option | Meaning |
| --- | --- |
| `--mode all\|2025-06-18\|2025-11-25\|2026-07-28` | Protocol to test (default `all`). |
| `--transport all\|stdio\|http` | Transport to test (default `all`). |
| `--official-scenario <NAME>` | Run only this scenario of the suite; repeat for several. |
| `--no-auth` | Leave out the OAuth scenarios. |
| `--require-automatic-auth` | Require recovery from OAuth scope escalation and authorization-server migration without a new login. |
| `--timeout <SECONDS>` | Limit for each command and request (default 45). |
| `--report <FILE>` | Write the complete JSON report. |
| `--json` | Print the report as JSON. |
| `--baseline-report <FILE>` | Compare with this baseline. |
| `--write-baseline <FILE>` | Write a baseline from this run. |
| `--extract-baseline <FILE>` | Write a baseline from `--baseline-report` and exit without running. |

## The baseline

`regression-baseline-v1.json` records the suite's revision, the required
protocols and transports, the OAuth coverage, and each check as passing or
failing. With `--baseline-report`, the gate succeeds only when:

- the suite's revision and the enabled modern feature match the baseline;
- all three protocols, both transports and the authentication scenarios ran;
- every check that passes in the baseline still passes;
- no other check fails.

In the report, `success` means the whole suite passed, and
`regressionGate.success` means nothing got worse than the baseline. Failures
the baseline already has stay listed as failures.

To make a baseline from a complete report without running the suite:

```bash
python3 scripts/mcp_conformance/run_codex_compliance.py \
  <JJCN_BINARY> \
  --baseline-report <FULL_REPORT_FILE> \
  --extract-baseline <BASELINE_FILE>
```

Review every change to a baseline: a regenerated one hides a regression.

## Run the reviewer regression gate

A second gate runs the app-server through all three protocols, over stdio and
localhost HTTP. It covers exact-integer tool and elicitation schemas, bounded
multi-round requests, malformed discovery response IDs, repeated pagination
cursors, SSE framing and keepalives, and catalog boundaries.

```bash
python3 scripts/mcp_conformance/review_regressions.py \
  <JJCN_BINARY> \
  --baseline-report scripts/mcp_conformance/review-regression-baseline-v1.json \
  --report <REPORT_FILE>
```

Its baseline holds 186 checks in 21 cases, 156 passing and 30 failing.
`regressionGate.success: true` means no check newly fails or is missing; checks
that started passing are listed under `fixedChecks`.

It takes `--mode`, `--timeout` (default 8), `--report`, `--json`,
`--baseline-report`, `--write-baseline` and `--extract-baseline` as above, and
`--keep-artifacts` and `--artifact-parent <DIR>` for the files a run leaves.

## Run the fixture self-tests

```bash
env PYTEST_DISABLE_PLUGIN_AUTOLOAD=1 \
  python3 -m pytest -q scripts/mcp_conformance
```

## Run both gates from the TypeScript SDK's tests

```bash
CODEX_EXEC_PATH=<JJCN_BINARY> \
  pnpm --filter @openai/codex-sdk test -- \
  --runInBand tests/mcpConformance.test.ts
```
