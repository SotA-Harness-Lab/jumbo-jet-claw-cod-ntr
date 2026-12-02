# Command rules (execpolicy)

Command rules decide, for each shell command the model wants to run, one of three things: the
command runs without asking, jjcn asks you first, or the command is refused. You write them in
`.rules` files. jjcn also writes some for you when you approve a command permanently, and it turns
some of Claude Code's `Bash(...)` permission rules into command rules.

This page is complete on its own: it covers what the rule language of Codex offers and what jjcn
adds. The rule engine is Codex's; the parts that only jjcn has are marked "jjcn only".

## A working rule

Create the file `~/.codex/rules/default.rules` (any file name that ends in `.rules` works) with
this content:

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

Check it before you start jjcn (the command is only an example):

```bash
jjcn execpolicy check --pretty --rules ~/.codex/rules/default.rules git push origin main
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

Then start a new jjcn session. Rules files are read when a session starts.

## How rules, the approval policy and the sandbox work together

Three things decide what happens to a command:

- The **sandbox** limits what a running command can touch. See [sandbox.md](./sandbox.md).
- The **approval policy** (`approval_policy` in `config.toml`: `on-request`, `never`, or a
  granular setting; a folder marked untrusted gets `untrusted`, which cannot be set by hand)
  says when jjcn may ask you.
- **Command rules** give an answer for specific commands, before the approval policy's general
  answer is used.

For each command, jjcn first looks for matching rules. If a rule matches, the rule decides. If no
rule matches, jjcn decides from the approval policy and the sandbox:

| Situation, no rule matches | `untrusted` | `on-request` or granular | `never` |
| --- | --- | --- | --- |
| The command is on the built-in dangerous list (see below) | asks | asks | refused with a sandbox; runs in Full Access (no sandbox) |
| Any other command, file access is sandboxed | asks | runs in the sandbox; asks only if the model requests to run it outside the sandbox | runs in the sandbox |
| Any other command, file access is not restricted | asks | runs | runs |

A rule changes this in the following ways:

- `allow`: the command runs without a question, also under `untrusted`.
- `prompt`: jjcn asks, also where it otherwise would not. If the approval policy cannot ask
  (`never` with a sandbox, or a granular policy whose `rules` field is `false`), the command is
  refused instead. In Full Access (`never` without a sandbox) you are still asked; in a run
  nobody attends the command is refused unless `--dangerously-approve-everything` is given.
- `forbidden`: the command is refused. Nobody is asked.

## Where rules files live

jjcn reads every file whose name ends in `.rules` in these directories. Files in one directory are
read in the order of their sorted paths. Subdirectories are not searched, and a symbolic link to
a file is skipped: the entry must be a regular file.

| Directory | When it is read |
| --- | --- |
| `/etc/codex/rules/` | Always (the system layer, beside `/etc/codex/config.toml`). |
| `$CODEX_HOME/rules/` (by default `~/.codex/rules/`) | Always, unless `--ignore-rules` is given. |
| `<PROJECT_DIR>/.codex/rules/` | Only when the project is trusted, and not with `--ignore-rules`. |

All rules from all files form one set. The order of files does not change which decision wins
(the strictest matching rule wins, see below). It matters only for `host_executable` (a later
declaration for the same name replaces an earlier one) and for `network_rule` (a later rule for
the same host replaces an earlier one).

Managed rules are a fourth source. An administrator can put rules into the `[rules]` table of
`requirements.toml` (on Unix `/etc/codex/requirements.toml`). They are added on top of the files
above and cannot be switched off by `--ignore-rules`. Their form is described under
[Managed rules](#managed-rules).

jjcn only: with Claude Code's tool set off, some `Bash(...)` rules from `~/.claude/settings.json`
are added to the same set. See [Claude Code's Bash rules](#claude-codes-bash-rules-jjcn-only).

### When a rules file has an error

A file that cannot be parsed, or whose `match` or `not_match` examples fail, is an error for the
whole set:

- In an interactive session jjcn shows the warning "Error parsing rules; custom rules not applied."
  with the file and line. Then **no** rule from any `.rules` file applies in that session, and
  neither do the rules taken from Claude Code's settings. Only managed rules stay.
- `jjcn exec` prints "Error loading rules:" with the file and line, and exits with status 1.

So test a file with `jjcn execpolicy check` after each change.

## The rule language

A rules file is Starlark, a small language with Python's syntax. Comments start with `#`. You can
use variables and string formatting, for example:

```python
reason = "Releases are made by the release workflow."
prefix_rule(pattern = ["cargo", "publish"], decision = "forbidden", justification = reason)
prefix_rule(pattern = ["npm", "publish"], decision = "forbidden", justification = reason)
```

The parser accepts three functions: `prefix_rule`, `host_executable` and `network_rule`.

### `prefix_rule`

A command is a list of words (the program and its arguments). A prefix rule matches when the
command **starts with** the words of the pattern. Words are compared whole and exactly: there are
no wildcards and no regular expressions. `["git", "push"]` matches `git push` and
`git push origin main`, but not `git pushx` and not `git -C <DIR> push`.

| Argument | Required | Meaning |
| --- | --- | --- |
| `pattern` | yes | A list that is not empty. Each element is one word, or a list of words that are alternatives at that position. |
| `decision` | no | `"allow"` (the default), `"prompt"` or `"forbidden"`. |
| `justification` | no | A text that is not empty. jjcn shows it in the approval prompt, or gives it to the model when the command is refused. |
| `match` | no | A list of example commands that this rule must match. |
| `not_match` | no | A list of example commands that this rule must not match. |
| `canonical_matching` | no | `True` or `False` (the default). With `True`, words are compared without regard to case and to the Unicode form of the characters. |

**Alternatives.** A list inside `pattern` means "one of these words":

```python
prefix_rule(
    pattern = ["kubectl", ["delete", "drain", "cordon"]],
    decision = "prompt",
)
```

This matches `kubectl delete pod <NAME>` and `kubectl drain <NODE>`, not `kubectl get pods`.
Alternatives in the first position work too: `pattern = [["npm", "pnpm"], "publish"]`.

**Justification.** For a `forbidden` rule, write what to do instead. The model receives the text
and can act on it:

```python
prefix_rule(
    pattern = ["pip", "install"],
    decision = "forbidden",
    justification = "This project uses uv. Run `uv add <PACKAGE>` instead.",
)
```

With a justification the refusal reads `` `<command>` rejected: <justification> ``; without one,
`` `<command>` rejected: policy forbids commands starting with `<prefix>` ``. A prompt reads
`` `<command>` requires approval: <justification> ``, or
`` `<command>` requires approval by policy ``.

**Examples as tests.** `match` and `not_match` are checked each time the file is loaded. Each
example is a string (split into words as a shell would split it) or a list of words:

```python
prefix_rule(
    pattern = ["docker", "system", "prune"],
    decision = "forbidden",
    match = ["docker system prune -a", ["docker", "system", "prune"]],
    not_match = ["docker system df", "docker ps"],
)
```

An example in `match` that the rule does not match, or an example in `not_match` that it does
match, makes the file invalid. The examples of one `prefix_rule` are tested against that rule
alone, not against the other rules.

**Canonical matching.** Rules compare case exactly by default. To catch other spellings too:

```python
prefix_rule(
    pattern = ["terraform", "destroy"],
    decision = "forbidden",
    canonical_matching = True,
)
```

This also matches `Terraform DESTROY`. Only the words are compared; the file system is not asked
which program the name really leads to.

### `host_executable`

By default a rule's first word is compared with the command's first word as written. A rule for
`git` therefore matches `git status`. For a command written with an absolute path, such as
`/usr/bin/git status`, jjcn does this:

1. It looks for rules whose first word is exactly `/usr/bin/git`. If one matches, only those count.
2. Otherwise it takes the file name (`git`) and tries the rules for that name.

Step 2 means that any program named `git`, in any directory, gets the rules for `git`.
`host_executable` restricts step 2 to the paths you list:

```python
host_executable(
    name = "git",
    paths = ["/usr/bin/git", "/opt/homebrew/bin/git"],
)
```

| Argument | Required | Meaning |
| --- | --- | --- |
| `name` | yes | A bare program name, without any directory. |
| `paths` | yes | A list of absolute paths. The file name of each path must be `name`. |

With this declaration, `/usr/bin/git status` gets the rules for `git`, and `/tmp/git status` gets
none of them, so it is treated as a command no rule matches. An empty `paths` list switches step 2
off for that name. A name without a declaration is not restricted.

### `network_rule`

A network rule allows or denies one host for commands that run behind jjcn's network proxy.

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
| `protocol` | yes | `"http"`, `"https"`, `"socks5_tcp"` or `"socks5_udp"`. `"https_connect"` and `"http-connect"` are accepted as other names for `"https"`. |
| `decision` | yes | `"allow"`, `"deny"` (also written `"forbidden"`) or `"prompt"`. |
| `justification` | no | A text that is not empty. |

From these rules jjcn builds two lists of hosts for the proxy, an allowed one and a denied one. A
later rule for a host replaces an earlier one for the same host. The lists are made per host: the
protocol is checked for spelling but does not split the lists. A rule with `"prompt"` changes
neither list: it does not take out a host that an earlier rule put in. A managed network policy can leave allowed hosts from rules files out; denied
hosts always apply.

## Which decision wins

More than one rule can match a command. The strictest decision wins:

`forbidden` > `prompt` > `allow`

The length of the pattern does not matter for this. With the rules at the top of this page,
`git push --force origin main` matches the `prompt` rule and the `forbidden` rule, and is refused.
The pattern length only chooses which justification is shown: the one of the longest matching
rule with the winning decision.

You cannot make an exception to a stricter rule with a longer `allow` rule. If
`["git", "push"]` is `prompt`, a rule that allows `["git", "push", "origin", "docs"]` changes
nothing. Write the strict rule narrowly instead.

## How a command line is split before matching

The model's commands usually reach jjcn as a shell call such as `bash -lc "<SCRIPT>"`. jjcn looks
inside such a call when it has exactly this form: a shell named `bash`, `zsh` or `sh` (with or
without a directory), then `-lc` or `-c`, then one script.

**The script can be split** when it is made only of plain commands joined by `&&`, `||`, `;` or
`|`, and every word is a literal: a bare word, a single-quoted string, or a double-quoted string
without anything the shell would expand. Then each command is matched on its own, and the
strictest result over all of them is the result for the whole line.

```text
bash -lc "git add . && git push origin main"
  -> ["git", "add", "."]                    no rule: decided by the approval policy
  -> ["git", "push", "origin", "main"]      rule: prompt
  result: prompt
```

So an `allow` rule for `git add` never lets a longer chain through: every part needs its own
answer.

**The script cannot be split** when it contains anything else. Examples: a redirection (`>`,
`<`), a variable or command substitution (`$HOME`, `$(...)`, backticks), an assignment
(`FOO=1 make`), a wildcard or other expansion character in a bare word (`*`, `?`, `[`, `{`, `~`),
a subshell or group, `&` for a background job, or control flow (`if`, `for`, `while`). Then the
whole call is matched as the single command `["bash", "-lc", "<SCRIPT>"]`.

Your rules for `git`, `rm` and so on do not match that single command, because its first word is
`bash`. Two consequences:

- A `forbidden` or `prompt` rule can be passed by a script that cannot be split, for example
  `git push origin main > /tmp/log`. Rules are a convenience and a guard against mistakes. The
  sandbox is the boundary that holds.
- An `allow` rule does not apply either, so such a script is decided by the approval policy.

The built-in dangerous list (next section) is stricter: it also looks inside scripts that cannot
be split.

One case adds a check. The model can ask for another shell than your own. If the program found for
it is neither your configured shell nor a file directly in `/bin` or `/usr/bin` (for example
`/opt/homebrew/bin/bash`), jjcn also checks the path of that shell alone, as a command of one word,
beside the commands of the script. Unless a rule matches that one word, the call is decided by the
approval policy (under `untrusted` it always asks), and `allow` rules for the commands inside do
not take the call out of the sandbox. `prompt` and `forbidden` rules for the commands inside still
count.

## The built-in dangerous list

When no rule matches a command, jjcn checks it against a short built-in list. On Linux and macOS
the list has one entry: **`rm` with a force option** (`-f` alone or inside a group such as `-rf`,
or `--force`, before any `--`).

The check also finds such an `rm`:

- behind `sudo` and `env` (`sudo rm -rf <DIR>`, `env <NAME>=<VALUE> rm -rf <DIR>`);
- inside the text of a `trap` (`trap 'rm -rf <DIR>' EXIT`);
- anywhere inside a `bash`, `zsh` or `sh` script, also one that cannot be split: in a pipeline,
  in `if` or `for`, in `$(...)`, with redirections.

It does not find an `rm` whose name comes from a variable (`cmd=rm; $cmd -rf <DIR>`).

What it changes: with a sandbox, the approval policy never lets a command on the list run
silently. jjcn asks, and under `approval_policy = "never"` it refuses with "rm -f style commands
are not permitted. Use a safer approach". Two things take this question away, as they take away
the question of a `prompt` rule: a `PreToolUse` hook that answers `allow` for the call, and, with
Claude Code's tool set on, a Claude Code `allow` rule that matches the command (see
[Claude Code's Bash rules](#claude-codes-bash-rules-jjcn-only)). In Full Access (no sandbox and
`never`) the list is not applied: you turned jjcn's own caution off, and the command runs. See
[Full Access](./sandbox.md#full-access).

The list is used only for commands **no rule matches**. An `allow` rule with the pattern
`["rm"]` therefore lets `rm -rf <DIR>` run without a question. Do not write one.

## What `allow` means for the sandbox

An `allow` rule does more than skip the question: the command also runs **outside the sandbox**.
This is how Codex defines it, and jjcn keeps it. The conditions:

- Every command of the line must match an `allow` rule itself. In
  `bash -lc "gh pr view 12 && cat notes.txt"`, with a rule for `gh pr view` only, the line runs
  without a question (where the approval policy lets `cat` run), but inside the sandbox.
- If the sandbox settings deny reading some paths, the command stays in the sandbox, because
  those denials exist only there.

Treat `allow` as full trust in every command that starts with the pattern, with any arguments.
Keep patterns long and specific: `["gh", "pr", "view"]`, not `["gh"]`. Avoid `allow` for programs
that run other programs or code (`bash`, `python3`, `env`, `sudo`, `xargs`, `npm run`).

For some models an administrator's requirements, or the model's own kind, make jjcn leave all
`allow` prefix rules out. `prompt` and `forbidden` rules still apply then.

## Rules that jjcn writes itself

When jjcn asks about a command, the prompt can have the option
"Yes, and don't ask again for commands that start with `<PREFIX>`". If you choose it, jjcn:

1. appends one line to `$CODEX_HOME/rules/default.rules` (and creates the file if needed):

   ```python
   prefix_rule(pattern=["git", "pull"], decision="allow")
   ```

2. uses the rule at once in the running session. A line that is already in the file is not
   written twice.

This is an ordinary `allow` rule, so later commands with that prefix also run outside the
sandbox. Read the prefix in the option before you choose it.

Where the prefix comes from: when the model asks to run a command outside the sandbox, it can
propose a prefix. Otherwise the prefix is the full command, or the part of the line, that needed
approval. jjcn does not show the option when a `prompt` rule caused the question, since an added
`allow` rule would not remove it.

jjcn drops the model's proposed prefix, and offers the command that needed approval as the prefix
instead, when:

- a rule already matches a command of the line;
- the proposed prefix would not make every command of the line allowed;
- the proposed prefix is exactly one that is too broad. jjcn has a fixed list of these: shells
  and interpreters with or without their "run this code" option (`bash`, `bash -lc`, `sh -c`,
  `zsh`, `python3`, `python3 -c`, `node -e`, `perl`, `ruby`, `osascript`, and others), and `env`,
  `sudo`, `git`, `rm`, `npm run`, `pnpm run`, `yarn run`, `bun run`.

This list is used only for the model's proposal. The prefix that jjcn offers instead is the command
as it was written, so for a command of one word such as `python3` the option would store a rule
for `["python3"]`.

Choosing "Yes, and allow this host in the future" in a network prompt appends a
`network_rule(...)` line to the same file.

**To remove a rule**, open `$CODEX_HOME/rules/default.rules` in an editor, delete the line, and
start a new session. There is no command for it.

One more thing jjcn does to this file, once: at the first session start of a jjcn home directory,
it deletes lines of exactly the form `prefix_rule(pattern=[...], decision="allow")` whose prefix
is on the too-broad list above. Older versions of Codex could write such lines. Afterwards the
file `$CODEX_HOME/.sandbox_migration` marks that this was done, and it is not repeated. Rules in
other files, or written in another form, are not touched.

## Testing rules from the command line

```bash
jjcn execpolicy check --rules <RULES_FILE> [--rules <RULES_FILE>]... [--pretty] \
    [--resolve-host-executables] <COMMAND> [<ARGUMENT>]...
```

| Option | Meaning |
| --- | --- |
| `--rules <RULES_FILE>`, `-r` | A rules file to load. Required. Give it more than once to test several files together. |
| `--pretty` | Print the JSON on several indented lines. |
| `--resolve-host-executables` | For a command written with an absolute path, also try the rules for the bare name, as a session does (see `host_executable`). |

The output is JSON. `matchedRules` lists every rule that matched, each with the words it matched
(`matchedPrefix`), its `decision`, its `justification` if it has one, and `resolvedProgram` if the
match came through a `host_executable` name. `decision` is the strictest of them. When nothing
matches, the output is `{"matchedRules":[]}` with no `decision`.

Loading the files also runs every `match` and `not_match` example, so the command fails and names
the file when an example is wrong or the syntax is broken.

What the command does **not** do, compared with a session:

- It reads only the files you name. It does not read the rules directories, managed rules, or
  Claude Code's settings.
- It does not split a shell call. Test each part on its own: `git push origin main`, not
  `bash -lc "git add . && git push origin main"`.
- It does not apply the approval policy or the built-in dangerous list. "No match" here means
  "the approval policy decides" in a session.

## Running without your rules: `--ignore-rules`

`jjcn exec` has the option `--ignore-rules`. With it, the `.rules` files of `$CODEX_HOME/rules/`
and of the project's `.codex/rules/` are not loaded for that run, and the one-time clean-up of
`default.rules` described above is skipped. Rules in `/etc/codex/rules/`, managed rules, and (jjcn
only) the rules taken from Claude Code's settings still apply. The option cannot be combined with
a remote app server. The interactive `jjcn` has no such option. See [exec.md](./exec.md) for
non-interactive runs in general.

## Limits you should know

Rules are matched on the words of a command, and that has consequences for safety:

- **Only the start of a command is compared.** A rule for `git push` does not meet
  `sudo git push`, `env <NAME>=<VALUE> git push`, `command git push` or `git -C <DIR> push`. A
  `forbidden` rule can be passed that way, and an `allow` rule does not cover those forms.
- **An `allow` rule runs the command outside the sandbox.** Write one only for a command you
  would run yourself without looking.
- **An `allow` rule for `bash`, `zsh` or `sh` allows every script that cannot be split** into
  plain commands: such a script is matched as one call of the shell. It then runs without a
  question, outside the sandbox, and the built-in dangerous list is not applied. Do not write one.
- **The dangerous list is short.** It does not see a forced `rm` behind `xargs`, `find -exec`,
  `find -delete`, `command`, `exec`, `nohup`, `time` or `eval`, in a `dash -c` or `fish -c`
  script, or in a script with a syntax error.
- **A rules file or directory that cannot be read stops the session.** Only a file that does not
  parse is skipped with a warning.
- Every `.codex/rules/` directory between the project root and the working directory is read,
  not only the root's.
- `jjcn execpolicy` is not listed by `jjcn --help`.

## Managed rules

Rules in `requirements.toml` are written as TOML, not Starlark. The matching is the same as for
`prefix_rule`.

```toml
[rules]
prefix_rules = [
  { pattern = [{ token = "git" }, { any_of = ["push", "fetch"] }], decision = "prompt", justification = "Network access to the remote needs a person." },
  { pattern = [{ token = "shutdown" }], decision = "forbidden" },
]
```

- Each element of `pattern` is a table with either `token` (one word) or `any_of` (alternatives).
- `decision` is required and is `"prompt"`, `"prompt-user"` or `"forbidden"`. `"allow"` is not
  accepted here, because these rules are merged with all others and the strictest one wins.
- `"prompt-user"` exists only here. It asks a person, also when approvals are otherwise answered
  by an automatic reviewer.
- `justification` and `canonical_matching` are optional and mean the same as in `prefix_rule`.

## Claude Code's Bash rules (jjcn only)

Claude Code keeps its permission rules in `permissions.allow`, `permissions.ask` and
`permissions.deny` of its settings files, in forms such as `Bash(git status)` or
`Bash(npm run:*)`. jjcn uses them in one of two ways, depending on whether it offers the model
Claude Code's tool set (`[claude] tools` in `$CODEX_HOME/ccn-config.toml`, off by default).

**Tool set off (the default): Bash rules become command rules.** When a session starts, jjcn reads
`permissions` from the user's file `~/.claude/settings.json` (or from the directory that
`CLAUDE_CONFIG_DIR` names) and adds a prefix rule for each `Bash(...)` entry that names a command
prefix:

| In Claude Code's settings | Command rule in jjcn |
| --- | --- |
| `permissions.allow` | `decision = "allow"` |
| `permissions.ask` | `decision = "prompt"` |
| `permissions.deny` | `decision = "forbidden"` |

The text inside `Bash(...)` is split at spaces into the words of the pattern. A `*` or `:*` at the
end is dropped first. So `Bash(git status)`, `Bash(git diff*)`, `Bash(gh pr *)` and
`Bash(npm run:*)` become the patterns `["git", "status"]`, `["git", "diff"]`, `["gh", "pr"]` and
`["npm", "run"]`.

What to know about these rules:

- They behave like rules you wrote yourself. They are combined with your `.rules` files, the
  strictest match wins. One thing differs: an imported `allow` rule settles the question only, as
  in Claude Code. The command still runs in the sandbox, and leaves it only when the call itself
  asks to (which the rule then allows without a question). An `allow` rule of your own `.rules`
  files lifts the sandbox by itself.
- A rule without `*` is a prefix here too. `Bash(git status)` allows only `git status` in Claude
  Code; here it becomes the pattern `["git", "status"]`, which also allows
  `git status <ANYTHING>`.
- Matching is by whole words. `Bash(git push --force*)` becomes `["git", "push", "--force"]`,
  which matches `--force` but not `--force-with-lease`. In Claude Code the same rule matches both.
- Entries that are skipped: rules for other tools (`Read(...)`, `Edit(...)`), a bare `Bash`, and
  any entry that, after the ending is dropped, still contains a `*`, a backslash, a quote
  character, a backtick or one of `$ | & ; < > ( )`, such as `Bash(curl * | sh)`.
- Some `allow` entries are skipped on purpose, because a prefix cannot check the rest of the
  command: prefixes whose command is `find` or one of `watch`, `ionice`, `chrt`, `setsid`,
  `taskset`, `strace`, `ltrace`, `script`, `flock`, `unshare`, `nsenter`, `sandbox-exec`, and
  prefixes that are only a wrapper with no command after it (`Bash(xargs *)`, `Bash(nice *)`,
  `Bash(timeout 30 *)`, `Bash(sudo -u build env *)`). The same entries under `ask` or `deny` are
  taken. A wrapper with a command after it is taken (`Bash(nice make *)` becomes
  `["nice", "make"]`), and so is an `allow` entry for a shell or an interpreter, such as
  `Bash(bash *)` or `Bash(python3 *)`.
- Only the user's file is read. `.claude/settings.json` and `.claude/settings.local.json` of the
  project are not used for command rules.
- They are not written to any `.rules` file, and `jjcn execpolicy check` does not see them. To
  test one, write the equivalent `prefix_rule` into a file and check that.
- When a Claude Code settings file changes during a session, jjcn reads these rules again.
- `--ignore-rules` does not switch them off. `CCN_CLAUDE_COMPAT=0` in the environment does,
  together with everything else jjcn reads from Claude Code's configuration.
- If a `.rules` file has an error, these rules are not applied either (see above).

**Tool set on: the Claude tools apply the rules themselves.** The rules of all three settings
files are then matched the way Claude Code matches them, for every tool, before each call. The
conversion above is not loaded. Your own `.rules` files are still checked for the commands the
`Bash` tool runs: a `forbidden` rule still refuses, and an `allow` rule still runs the command
without a question and outside the sandbox. But a Claude Code `allow` rule that matches the
command takes away the question that a `prompt` rule or the built-in dangerous list would ask,
and the command runs in the sandbox. When the call itself asks to leave the sandbox
(`dangerouslyDisableSandbox`), only a rule of your own `~/.claude/settings.json` allows that as
well; see [sandbox.md](./sandbox.md#claude-code-permission-rules-and-hooks).

The exact treatment of each kind of rule in both modes is in
[claude-compat.md](./claude-compat.md): the row "`permissions`, with the Claude tool set off" under
"Settings", and the section "Permission rules".

## Quick reference

| I want to | Write |
| --- | --- |
| Run a command family without questions (and outside the sandbox) | `prefix_rule(pattern = [...])` |
| Always be asked | `prefix_rule(pattern = [...], decision = "prompt")` |
| Refuse, and tell the model what to do instead | `prefix_rule(pattern = [...], decision = "forbidden", justification = "...")` |
| Accept several words at one position | a list inside `pattern`: `["view", "list"]` |
| Stop rules for `git` from applying to a `git` in an unknown directory | `host_executable(name = "git", paths = [...])` |
| Allow or deny a host behind the network proxy | `network_rule(host = "...", protocol = "https", decision = "allow")` |
| Test a file | `jjcn execpolicy check --pretty --rules <RULES_FILE> <COMMAND>` |
| Undo "don't ask again" | delete the line in `$CODEX_HOME/rules/default.rules` |
