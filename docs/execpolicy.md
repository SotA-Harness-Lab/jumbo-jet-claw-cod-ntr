# Command rules (execpolicy)

A command rule decides, for a shell command the model wants to run, one of three things: the
command runs without asking, ccn asks first, or the command is refused. You write rules in
`.rules` files, and ccn writes some when you approve a command permanently.

## A working rule

Create a file whose name ends in `.rules` in `~/.codex/rules/`:

```python
# Ask before any push.
prefix_rule(
    pattern = ["git", "push"],
    decision = "prompt",
    justification = "Pushing changes the remote. Check the branch first.",
    match = ["git push", "git push origin main"],
    not_match = ["git status"],
)

# Never rewrite the remote's history.
prefix_rule(
    pattern = ["git", "push", ["--force", "-f"]],
    decision = "forbidden",
    justification = "Use `git push --force-with-lease` by hand if you really need it.",
)

# Read-only GitHub queries run without a question.
prefix_rule(pattern = ["gh", "pr", ["view", "list", "diff"]])
```

Check it:

```bash
ccn execpolicy check --pretty --rules <RULES_FILE> git push origin main
```

```json
{
  "matchedRules": [
    {
      "prefixRuleMatch": {
        "matchedPrefix": [
          "git",
          "push"
        ],
        "decision": "prompt",
        "justification": "Pushing changes the remote. Check the branch first."
      }
    }
  ],
  "decision": "prompt"
}
```

Then start a new ccn session: rules files are read when a session starts.

## What a rule decides

| `decision` | Effect |
| --- | --- |
| `allow` | The command runs without a question and [outside the sandbox](#what-allow-means-for-the-sandbox). |
| `prompt` | ccn asks, also where it otherwise would not. Where nobody can be asked (`never`, a granular policy with `rules = false`, `ccn exec`), the command is refused. |
| `forbidden` | The command is refused. Nobody is asked. |

When several rules match a command, the strictest wins: `forbidden`, then `prompt`, then `allow`.
A longer `allow` pattern therefore makes no exception to a shorter `prompt` or `forbidden` one;
write the strict rule narrowly instead. Of the winning rules, the one with the longest pattern
gives the justification.

When no rule matches, the [approval policy and the sandbox](./sandbox.md) decide:

| No rule matches | An untrusted folder | `on-request` or granular | `never` |
| --- | --- | --- | --- |
| A forced `rm` ([the dangerous list](#the-built-in-dangerous-list)) | asks | asks | refused |
| Any other command, with a sandbox | asks | runs in the sandbox; asks if the model requests to run it outside | runs in the sandbox |
| Any other command, without a sandbox | asks | runs | runs |

## Where rules files live

ccn reads every regular file whose name ends in `.rules`, in sorted order, directly in these
directories. Subdirectories and symbolic links are skipped.

| Directory | When it is read |
| --- | --- |
| `/etc/codex/rules/` | Always. |
| `$CODEX_HOME/rules/` (by default `~/.codex/rules/`) | Unless `--ignore-rules` is given. |
| `.codex/rules/` of the project root and of every directory from there to the working directory | Only when the project is trusted, and not with `--ignore-rules`. |

All rules form one set, together with an administrator's [managed rules](#managed-rules) and
[Claude Code's Bash rules](#claude-codes-bash-rules-ccn-only).

`ccn exec --ignore-rules` leaves out the rules of `$CODEX_HOME/rules/` and of the project only. It
cannot be combined with a remote app server, and the interactive `ccn` has no such option.

### When a rules file has an error

A file that does not parse, or whose `match` or `not_match` examples fail, spoils the whole set:

- An interactive session shows "Error parsing rules; custom rules not applied." with the file
  and line, and then applies **no** rule of any `.rules` file or of Claude Code's settings. Only
  managed rules stay.
- `ccn exec` prints "Error loading rules:" with the file and line, and exits with status 1.

A rules file or directory that cannot be read stops the session.

## The rule language

A rules file is Starlark, a small language with Python's syntax: comments start with `#`, and
variables and string formatting work. It has three functions.

### `prefix_rule`

A command is a list of words. A prefix rule matches when the command **starts with** the words of
the pattern, compared whole and exactly, without wildcards: `["git", "push"]` matches `git push`
and `git push origin main`, but not `git pushx` and not `git -C <DIR> push`.

| Argument | Required | Meaning |
| --- | --- | --- |
| `pattern` | yes | A list that is not empty. Each element is one word, or a list of words that are alternatives at that position, the first position included. |
| `decision` | no | `"allow"` (the default), `"prompt"` or `"forbidden"`. |
| `justification` | no | A text that is not empty. ccn shows it in the approval prompt, or gives it to the model when the command is refused: for a `forbidden` rule, write what to do instead. |
| `match` | no | Example commands that this rule must match, each a string (split as a shell would) or a list of words. Checked each time the file is loaded, against this rule alone. |
| `not_match` | no | Example commands that this rule must not match. |
| `canonical_matching` | no | `True` or `False` (the default). With `True`, words are compared without regard to case and to the Unicode form of the characters: `["terraform", "destroy"]` also matches `Terraform DESTROY`. |

```python
prefix_rule(
    pattern = ["pip", "install"],
    decision = "forbidden",
    justification = "This project uses uv. Run `uv add <PACKAGE>` instead.",
    match = ["pip install requests", ["pip", "install"]],
    not_match = ["pip list"],
)
```

The model then reads `` `<command>` rejected: <justification> ``.

### `host_executable`

A command written with an absolute path, such as `/usr/bin/git status`, first gets the rules
whose first word is exactly `/usr/bin/git`. If none matches, it gets the rules for the file name,
`git`, so any program named `git` gets them, in any directory. `host_executable` restricts that
to the paths you list:

```python
host_executable(
    name = "git",
    paths = ["/usr/bin/git", "/opt/homebrew/bin/git"],
)
```

| Argument | Required | Meaning |
| --- | --- | --- |
| `name` | yes | A bare program name, without any directory. |
| `paths` | yes | A list of absolute paths whose file name is `name`. With an empty list, no absolute path gets the rules for the name. |

With this declaration `/tmp/git status` is a command no rule matches. A later declaration for
the same name replaces an earlier one.

### `network_rule`

A network rule allows or denies one host for commands that run behind ccn's network proxy.

```python
network_rule(host = "api.github.com", protocol = "https", decision = "allow")
network_rule(
    host = "pastebin.com",
    protocol = "https",
    decision = "deny",
    justification = "Do not upload project data.",
)
```

| Argument | Required | Meaning |
| --- | --- | --- |
| `host` | yes | One host name or IP address. No scheme, no path, no `*`. A port (`example.com:443`) is dropped, and the name is made lower case. |
| `protocol` | yes | `"http"`, `"https"` (also written `"https_connect"` or `"http-connect"`), `"socks5_tcp"` or `"socks5_udp"`. The lists below are kept per host, not per protocol. |
| `decision` | yes | `"allow"`, `"deny"` (also written `"forbidden"`) or `"prompt"`. |
| `justification` | no | A text that is not empty. |

From these rules ccn builds an allowed and a denied list of hosts for the proxy. A later rule
for a host replaces an earlier one, except a `"prompt"` rule, which changes neither list. A
managed network policy can leave the allowed hosts of rules files out; denied hosts always apply.

## How a command line is split before matching

The model's commands reach ccn as a shell call such as `bash -lc "<SCRIPT>"`. ccn looks inside
a call of exactly this form: a shell named `bash`, `zsh` or `sh` (with or without a directory),
then `-lc` or `-c`, then one script.

**The script is split** when it is made only of plain commands joined by `&&`, `||`, `;` or `|`,
and every word is a bare word or a quoted string without anything the shell would expand. Each
command is matched on its own, and the strictest result is the result for the whole line:

```text
bash -lc "git add . && git push origin main"
  -> ["git", "add", "."]                    no rule: decided by the approval policy
  -> ["git", "push", "origin", "main"]      rule: prompt
  result: prompt
```

**The script is not split** when it contains anything else: a redirection, a variable or command
substitution, an assignment (`FOO=1 make`), a wildcard or `~`, a subshell, `&`, or control flow
(`if`, `for`, `while`). The whole call is then matched as the single command
`["bash", "-lc", "<SCRIPT>"]`, which your rules for `git` or `rm` do not match.

## The built-in dangerous list

When no rule matches a command, ccn checks it against a built-in list. On Linux and macOS the
list has one entry: **`rm` with a force option** (`-f` alone or inside a group such as `-rf`, or
`--force`, before any `--`).

| A forced `rm` is found | It is not found |
| --- | --- |
| behind `sudo` and `env` | behind `xargs`, `find -exec`, `command`, `exec`, `nohup`, `time` or `eval` |
| inside the text of a `trap` | when its name comes from a variable (`cmd=rm; $cmd -rf <DIR>`) |
| anywhere inside a `bash`, `zsh` or `sh` script, also one that is not split | in a `dash -c` or `fish -c` script, or in a script with a syntax error |

A command on the list never runs silently: ccn asks, and under `approval_policy = "never"` it
refuses with "rm -f style commands are not permitted. Use a safer approach". `find -delete` is not
on the list.

## What `allow` means for the sandbox

A command that an `allow` rule covers also runs **outside the sandbox**, with two exceptions:

- Every command of the line must match an `allow` rule itself. With a rule for `gh pr view` only,
  `bash -lc "gh pr view 12 && cat notes.txt"` runs without a question, but inside the sandbox.
- While a permission profile has `deny` entries, the command stays in the sandbox.

Treat `allow` as full trust in every command that starts with the pattern, with any arguments:

- Keep patterns long and specific: `["gh", "pr", "view"]`, not `["gh"]`.
- Write none for `rm`: the dangerous list is only for commands no rule matches.
- Write none for programs that run other programs or code (`python3`, `env`, `sudo`, `xargs`,
  `npm run`).
- Write none for `bash`, `zsh` or `sh`: it allows every script that is not split, without a
  question, outside the sandbox and past the dangerous list.

For a cybersecurity model, and for the models an administrator's requirements name, ccn leaves
all `allow` prefix rules out. `prompt` and `forbidden` rules still apply.

## What rules do not catch

Rules are a convenience and a guard against mistakes. The sandbox is the boundary that holds.

- **Only the start of a command is compared.** A rule for `git push` does not meet
  `sudo git push`, `env <NAME>=<VALUE> git push`, `command git push` or `git -C <DIR> push`.
- **A script that is not split passes every rule for its commands**, for example
  `git push origin main > /tmp/log`.
- **A shell outside `/bin` and `/usr/bin` that is not your configured shell** (for example
  `/opt/homebrew/bin/bash`) is checked itself, as a command of one word. Unless a rule matches
  that word, `allow` rules for the commands inside do not take the call out of the sandbox.

## Rules that ccn writes itself

The approval prompt can offer "Yes, and don't ask again for commands that start with
`<PREFIX>`". If you choose it, ccn appends one line to `$CODEX_HOME/rules/default.rules` and
uses the rule at once:

```python
prefix_rule(pattern=["git", "pull"], decision="allow")
```

It is an ordinary `allow` rule, so later commands with that prefix run outside the sandbox: read
the prefix before you choose. It may be a single word, such as `python3`, when that was the whole
command. "Yes, and allow this host in the future" in a network prompt appends a `network_rule(...)`
line to the same file.

To remove a rule, delete its line and start a new session.

At the first session start of a `$CODEX_HOME`, ccn deletes from this file the `allow` lines of
exactly the form above whose prefix is too broad: a bare shell or interpreter (`bash`, `python3`,
`node -e` and others), `env`, `sudo`, `git`, `rm`, or `run` of `npm`, `pnpm`, `yarn` or `bun`. The
file `$CODEX_HOME/.sandbox_migration` marks that this was done.

## Testing rules from the command line

```bash
ccn execpolicy check --rules <RULES_FILE> [--rules <RULES_FILE>]... [--pretty] \
    [--resolve-host-executables] <COMMAND> [<ARGUMENT>]...
```

| Option | Meaning |
| --- | --- |
| `--rules <RULES_FILE>`, `-r` | A rules file to load. Required; may be given several times. |
| `--pretty` | Print the JSON on several indented lines. |
| `--resolve-host-executables` | For a command written with an absolute path, also try the rules for the bare name, as a session does. |

`matchedRules` lists every rule that matched, each with the words it matched (`matchedPrefix`),
its `decision`, its `justification` if it has one, and `resolvedProgram` if the match came
through a `host_executable` name. `decision` is the strictest of them.

When nothing matches, the output is `{"matchedRules":[]}`. A wrong example or broken syntax makes
the command fail and name the file.

Unlike a session, the command:

- reads only the files you name, not the rules directories, managed rules or Claude Code's
  settings;
- does not split a shell call, so test each part on its own;
- does not apply the approval policy or the dangerous list.

`ccn --help` does not list `ccn execpolicy`.

## Managed rules

An administrator can put rules into the `[rules]` table of `/etc/codex/requirements.toml`, as TOML.
They match as `prefix_rule` does, and `--ignore-rules` does not switch them off.

```toml
[rules]
prefix_rules = [
  { pattern = [{ token = "git" }, { any_of = ["push", "fetch"] }], decision = "prompt", justification = "Network access to the remote needs a person." },
  { pattern = [{ token = "shutdown" }], decision = "forbidden" },
]
```

- Each element of `pattern` is a table with either `token` (one word) or `any_of` (alternatives).
- `decision` is required: `"prompt"`, `"prompt-user"` or `"forbidden"`, not `"allow"`.
- `"prompt-user"` asks a person, also under [automatic review](./sandbox.md#automatic-review).
- `justification` and `canonical_matching` are optional and mean the same as in `prefix_rule`.

## Claude Code's Bash rules (ccn only)

ccn also uses the `Bash(...)` entries of Claude Code's permission rules. How depends on whether the
model gets Claude Code's tool set (`[claude] tools` in `$CODEX_HOME/ccn-config.toml`, off by
default). `--ignore-rules` does not switch them off; `CCN_CLAUDE_COMPAT=0` in the environment does,
with everything else ccn reads from Claude Code's configuration.

### With the tool set off

Each entry of `~/.claude/settings.json` that names a command prefix becomes a prefix rule. The
project's settings files are not read for this.

| In Claude Code's settings | Pattern | Decision |
| --- | --- | --- |
| `permissions.allow`: `Bash(npm run:*)` | `["npm", "run"]` | `allow` |
| `permissions.ask`: `Bash(gh pr *)` | `["gh", "pr"]` | `prompt` |
| `permissions.deny`: `Bash(git push --force*)` | `["git", "push", "--force"]` | `forbidden` |

These differ from the rules of a `.rules` file and from Claude Code:

- An imported `allow` rule takes away the question only. The command stays in the sandbox unless
  the call itself asks to leave it, which the rule then allows.
- Every entry is a prefix of whole words. `Bash(git status)` also covers `git status <ANYTHING>`,
  and `Bash(git push --force*)` does not cover `--force-with-lease`.
- An entry with a `*` elsewhere than at its end, or with a quote, a backslash, a backtick or one of
  `$ | & ; < > ( )`, is skipped, and so is a bare `Bash`.
- An `allow` entry is also skipped for `find`, for programs such as `watch`, `setsid`, `strace`,
  `flock` and `unshare`, and for a wrapper with no command after it (`Bash(xargs *)`,
  `Bash(timeout 30 *)`).
- `ccn execpolicy check` does not see them. To test one, write the `prefix_rule` it becomes into a
  file.

ccn reads these rules again when the settings file changes during a session.

### With the tool set on

The entries of all three settings files are matched as Claude Code matches them, before each call
(see [sandbox.md](./sandbox.md#claude-code-permission-rules-and-hooks)), beside your `.rules` files:

- A `forbidden` command rule still refuses the command, and an `allow` command rule still runs it
  without a question and outside the sandbox.
- A Claude Code `allow` rule takes away the question of a `prompt` rule or of the dangerous list,
  unless the command asks to leave the sandbox.

With the tool set on or off, a `PreToolUse` hook that answers `allow` takes that question away too.
