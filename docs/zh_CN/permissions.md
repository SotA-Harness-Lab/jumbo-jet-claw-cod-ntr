# 权限模式

<p align="right">
    <a href="../permissions.md">English</a> | <strong>中文</strong>
</p>

本页介绍工具调用是否会执行，以及相关询问由谁应答。沙箱本身的说明见[沙箱与审批](../sandbox.md)，单条命令的规则见[命令规则](../execpolicy.md)。

## 模式

模式由两项设置共同构成。其一是命令在哪个沙箱中运行，其二是本应询问时由谁应答。

| 模式 | `sandbox_mode` | `approval_policy` | 由谁应答 | 如何选择 |
| --- | --- | --- | --- | --- |
| 只读 | `read-only` | `on-request` | 你 | `/permissions`, `--sandbox read-only` |
| 请求审批 | `workspace-write` | `on-request` | 你 | `/permissions` |
| 代我审批 | `workspace-write` | `on-request` | 先由审查模型，再由你 | `/permissions`, `--approve-for-me` |
| 完全访问 | `danger-full-access`（无沙箱） | `never` | 无人 | `/permissions`, `--dangerously-bypass-approvals-and-sandbox` (`--yolo`) |

`/permissions` 会更改正在运行的会话的模式，并列出 `config.toml` 中的[权限配置方案](../sandbox.md#permission-profiles)。这些选项用于在启动时选择模式。“完全访问”会要求你确认。

## 调用的处理方式

调用会按照表格中第一条匹配的条目处理：

| 调用情形 | 只读，需审批 | 代我审批 | 完全访问 |
| --- | --- | --- | --- |
| 命中 Claude Code 的 `deny` 规则、托管的 `forbidden` 命令规则，或会阻止该调用的 hook | 已停止 | 已停止 | 已停止 |
| 命中 Claude Code 的 `ask` 规则或 hook 的 `ask` | 会询问你 | 会询问你 | 会询问你 |
| 命中托管的 `prompt` 命令规则 | 会询问你 | 由审查模型决定 | 会询问你 |
| 命中 Claude Code 的 `allow` 规则 | 在沙箱中运行 | 在沙箱中运行 | 运行 |
| 命中 `forbidden` 命令规则 | 已停止 | 已停止 | 已停止 |
| 命中 `prompt` 命令规则 | 会询问你 | 由审查模型决定 | 会询问你 |
| 命中 hook 的 `allow` | 在沙箱中运行 | 在沙箱中运行 | 运行 |
| 留在沙箱内 | 运行 | 运行 | 运行 |
| 请求离开沙箱、在可写目录之外写入，或属于强制执行的 `rm`（`rm -rf`） | 会询问你 | 由审查模型决定 | 运行 |
| 被沙箱阻止 | 失败；模型可能会再次发送该调用并请求离开沙箱 | 由审查模型决定是否在沙箱外重试 | （无沙箱） |

`.rules` 文件中的 `allow` 命令规则与 `allow` 这一行不同。其命令无需询问，并在沙箱外运行（参见 [命令规则](../execpolicy.md)）。

## Claude Code 的规则与 hook

规则是 `~/.claude/settings.json`、`.claude/settings.json` 和 `.claude/settings.local.json` 中的 `permissions.allow`、`permissions.ask` 和 `permissions.deny`。每次调用工具前都会检查这些规则，`PreToolUse` hook 的 `permissionDecision` 也按与规则相同的方式处理。

- `deny`：工具不会运行。hook 也无法解除该规则。
- `ask`：无论在哪种模式下，系统都会询问你，而且不会记住你的回答。即使 hook 允许某次调用，`ask` 规则仍会就该调用询问你。
- `allow`：原本会被询问的 `Bash`、`Write` 或 `Edit` 调用会在沙箱中不经询问直接运行；MCP 工具调用则会跳过审批。当你的 `.rules` 文件中的[命令规则](../execpolicy.md)禁止同一命令，或要求就同一命令询问你时，以 `allow` 规则为准，但托管的命令规则不会被它压过。skill 的 `allowed-tools` 和 hook 的 `allow` 也不能优先于命令规则。
- 对于请求离开沙箱（`dangerouslyDisableSandbox`）的调用，只有你自己的 `~/.claude/settings.json` 中的 `allow` 规则才能让它在不经询问的情况下离开沙箱。如果依据的是项目文件中的规则、skill 的 `allowed-tools` 或 hook 的 `allow`，系统会询问你。
- 在[不受信任](../sandbox.md#project-trust)的项目中，项目的 `allow` 规则会被排除在外，而 `deny` 和 `ask` 规则仍然适用。
- 在无人可以询问的情况下，`ask` 规则覆盖的调用会被拒绝，例如在启用沙箱且 `approval_policy = "never"` 时，在使用 `rules` 为 `false` 的细粒度策略时，以及在 `jjcn exec` 中。

凡是规则给出的判定与 Claude Code 不同的情况，都列在 [claude-compat.md](claude-compat.md) 的“权限规则”一节中。

## 完全访问

jjcn 自身不会询问，也不会拒绝。你自己的配置要求询问时，仍会照常询问你。这些询问来自 Claude Code 的 `ask` 规则、hook 的 `ask` 和 `prompt` 命令规则。

`jjcn exec` 无法询问，因此会拒绝这些调用。如果某次运行不能因此停下：

```sh
jjcn exec --dangerously-approve-everything "<PROMPT>"
```

这等同于完全访问，并对上述每次询问都给出肯定答复。`deny` 规则、`forbidden` 规则和会阻止调用的 hook 仍会阻止调用。

## 代我审批

留在沙箱内的调用无需审查即可运行。必须离开沙箱的调用则交由审查模型判断，这是第二次模型运行。除了 `/permissions` 和 `--approve-for-me`，`config.toml` 也能启用该模式：

```toml
approval_policy = "on-request"
approvals_reviewer = "auto_review"    # the default is "user"
```

- **审查模型**会收到到目前为止的对话和待审查的调用，并可以在不联网的情况下运行只读命令来核查。它会给出允许或拒绝的结论，并说明理由。
- **它检查的内容**遵循内置策略，包括：发送到不受信任目的地的私有数据或机密信息、搜索凭据、削弱安全性的持久变更，以及难以撤销的破坏性操作。
- **哪些内容算作你的授权**：你的消息、开发者消息和 `AGENTS.md` 文件，而不是工具输出或文件内容。
- **审查失败或超时**会导致该调用未获批准。
- **当审查模型的上下文占满时**，它的历史记录会被总结一次。如果总结失败或没有腾出空间，该调用仍不会获得批准，下一次审查会启动新的审查模型（[原因](../history.md#the-reviewers-compaction)）。
- **遭到拒绝后**，模型会收到拒绝原因，并被告知不得以其他方式达到相同的目的。
- **连续 3 次拒绝后，或同一轮中最近 50 次审查里有 10 次拒绝后**，终端界面会就该请求询问你，计数也会重新开始。
- **在无人值守的情况下**（`jjcn exec`、子代理），达到该上限时本轮会中断。
- **如果模型被标记为网络安全模型**，第一次拒绝就达到该上限。
- **`/approve`** 最多列出最近 10 次拒绝记录。选择其中一条会记录你对该操作重试一次的批准。这次重试仍要经过审查模型。

`config.toml` 中 `[auto_review]` 的键如下：

| 键 | 含义 | 默认值 |
| --- | --- | --- |
| `model` | 用于审查的模型。使用 ChatGPT 登录时，只有发给 `codex-auto-review` 的请求会被标记为其所属轮次的审查请求；其他模型的请求则作为普通请求发送。 | 使用 API 密钥时为 `gpt-5.6-luna`，使用 ChatGPT 登录时为 `codex-auto-review` |
| `timeout_ms` | 一次审查（含重试）允许的时间，单位为毫秒。`0` 表示不限制。 | `90000` |
| `policy` | 用于替换审查模型内置安全策略的文本。未包含的规则会被移除。 | 内置策略 |
| `circuit_break_action` | 当一轮在拒绝后中断时，`strict` 会添加结构化错误详情。 | `default` |
| `conversation_history_max_output_tokens` | 审查模型查询对话历史时，单次回答的 token 数上限（按估算值计）。 | `4000` |

审查模型本身也是模型，它可能在两个方向上判断失误，还会带来额外的请求。

## 与 Claude Code 对比

- “代我审批”对应 Claude Code 的自动模式。Claude Code 会在连续 3 次拒绝或会话中累计 20 次拒绝后询问你，jjcn 则会在连续 3 次拒绝或同一轮中最近 50 次审查里有 10 次拒绝后询问你。
- “完全访问”对应 `bypassPermissions`。Claude Code 在更改受保护的文件（`.git`、`.claude`、shell 配置文件）前也会询问你，而完全访问不会。
- 在 Claude Code 中，沙箱是模式之外的一项独立设置；而在这里，每种模式都会说明沙箱是否开启。
