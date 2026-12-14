# codex-execpolicy

Parses command rules files (Starlark) and decides `allow`, `prompt` or `forbidden` for a command. The rule language, as its users write it, is in [docs/execpolicy.md](../../docs/execpolicy.md).

## Rule functions

```starlark
prefix_rule(
    pattern = ["cmd", ["alt1", "alt2"]], # tokens in order; a list gives alternatives
    decision = "prompt",                 # allow (default) | prompt | forbidden
    justification = "why this rule exists",
    match = [["cmd", "alt1"], "cmd alt2"],      # must match, checked at load time
    not_match = [["cmd", "oops"], "cmd alt3"],  # must not match
    canonical_matching = False,          # True: Unicode canonical caseless matching
)

host_executable(
    name = "git",
    paths = ["/opt/homebrew/bin/git", "/usr/bin/git"],
)

network_rule(
    host = "example.com",
    protocol = "https",   # http | https | socks5_tcp | socks5_udp
    decision = "deny",    # allow | prompt | forbidden; deny means forbidden
    justification = "why this rule exists",
)
```

- A string example is split with `shlex`. An empty `justification` is an error.
- An absolute program path matches rules for its own path first. With host-executable resolution on, it then falls back to rules for its basename; a `host_executable()` for that name limits the fallback to the listed paths.

## CLI

```bash
jjcn execpolicy check --rules <RULES_FILE> git status
cargo run -p codex-execpolicy -- check --rules <RULES_FILE> git status
```

| Option | Meaning |
| --- | --- |
| `-r`, `--rules <PATH>` | Rules file; required, repeatable. The files are merged. |
| `--resolve-host-executables` | Turn on basename fallback for absolute program paths. |
| `--pretty` | Pretty-print the JSON. |

## Output

```json
{
  "matchedRules": [
    {
      "prefixRuleMatch": {
        "matchedPrefix": ["<token>", "..."],
        "decision": "allow|prompt|forbidden",
        "resolvedProgram": "/absolute/path/to/program",
        "justification": "..."
      }
    }
  ],
  "decision": "allow|prompt|forbidden"
}
```

- `matchedRules` lists every rule whose prefix matched; with none, it is empty and `decision` is omitted.
- `decision` is the strictest of the matches (`forbidden` > `prompt` > `allow`).
- `resolvedProgram` is present only when an absolute path matched through basename fallback.

## Rust surface

`PolicyParser::new()`, `parse(<identifier>, <contents>)` for each file, then `build()` gives a `Policy`; `Policy::matches_for_command_with_options` evaluates a command. `blocking_append_allow_prefix_rule` and `blocking_append_network_rule` append a rule to a rules file.
