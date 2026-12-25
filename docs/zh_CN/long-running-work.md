# 长时间运行的命令与后台工作

<p align="right">
    <a href="../long-running-work.md">English</a> | <strong>中文</strong>
</p>

本文说明 jjcn 如何处理耗时较长、输出较多，或在模型处理其他工作时仍继续运行的命令。文中提到的 `[harness]` 设置位于 `$CODEX_HOME/ccn-config.toml`（参见[配置](../config.md#the-forks-own-file-ccn-configtoml)）。

## 超时后仍继续运行的命令

`Bash` 命令到达超时时间后会在后台继续运行。超时时间默认为 2 分钟，也可以由模型通过 `timeout` 指定，最长不超过 10 分钟。

- 该调用会返回命令的 id 以及截至此时的输出；使用这个 id 调用 `write_stdin` 即可读取剩余输出。
- 命令结束后，模型会收到通知（[后台工作完成后的唤醒](#后台工作完成后的唤醒)）。
- 这条命令中的 `cd` 不会影响下一条命令。
- 如果轮次在调用仍在等待时被中断，命令会被停止。
- 第一个词是 `sleep` 的命令会在超时时间到达时被停止。

`background_on_timeout = false` 会让所有命令在到达超时时间时停止。

## 后台命令的时间限制

在无人值守的会话中，后台命令会在达到时间限制时被停止。

| 会话 | 默认上限 |
| --- | --- |
| TUI（包括使用 `--daemon` 的情况）、`jjcn acp`、`jjcn remote-control`、`jjcn app-server --attended` | 无 |
| `jjcn exec` | 10 分钟 |
| 不带 `--attended` 的 `jjcn app-server` | 30 分钟 |

子代理沿用其运行所在程序的时限。

- 随 `run_in_background` 或 `interactive` 传入的 `timeout` 会取代默认上限，最长可达 2 小时。如果默认值为无，该 `timeout` 不起作用。
- 因超时被移到后台的命令适用默认上限，时间从移入后台时开始计算。
- 若 `BASH_DEFAULT_TIMEOUT_MS` 更大，则会取代默认上限；若 `BASH_MAX_TIMEOUT_MS` 超过 2 小时，则会取代最大上限。
- 两者都从环境变量和 Claude Code 设置文件的 `env` 中读取。
- 达到上限时，命令及其派生的所有进程都会被终止，模型会收到一条 `<background_command_notification>`。随后，`write_stdin` 会返回尚未读取的输出，退出码为 124。

## jjcn 退出时

无论 jjcn 以何种方式结束，它启动的进程都会随之终止。退出、崩溃、终端关闭或 `kill -9`，都是如此。这涵盖 shell 命令、钩子、stdio MCP 服务器、语言服务器、插件辅助程序，以及它们启动的进程。

- 脱离所在进程组（`setsid`、`setpgid`）且父进程已经退出的进程，会在 jjcn 结束后继续存活。
- 钩子成功结束后遗留、仍在运行的辅助程序不会被终止。
- 如果命令需要在 jjcn 退出后继续运行，请通过服务管理器（`launchctl`、`systemd-run`）启动。

## 过长的命令输出保存在文件中

如果 `Bash` 或 `write_stdin` 的输出过长而无法完整显示，模型会看到开头和结尾。最后一行会指出包含完整输出的文件：

```
[Full output saved to: /tmp/ccn-tool-output/<session>/<chunk>.txt - read or search that file
for the part you need instead of running the command again]
```

- 这些文件位于系统的临时目录中，只有用户本人可读。
- 某个会话目录连续一周没有写入后会被删除。
- 对于超过 1 MiB 的输出，文件保留开头和结尾各 512 KiB。
- 如果命令运行在其他机器上，则不会写入任何内容。

`spill_long_output = false` 会关闭此功能。

## 后台工作完成后的唤醒

空闲会话留在后台的工作结束后，该会话会自行开启一个新的轮次。

- **后台命令。** 模型会收到一条 `<background_command_notification>`，其中包含命令、该命令的 `session_id` 和退出码。只要使用该 ID 调用 `write_stdin`，就能返回尚未读取的输出。
- **后台代理。** 派生出的代理完成后，其通知会让空闲的父会话开启一个新的轮次。
- **钩子。** 在 Claude Code 的设置中，带有 `"asyncRewake": true` 的钩子会在后台运行；当退出码为 2 时，模型会以 `<system-reminder>` 的形式收到该钩子的 stderr（或 stdout）。连续出现 8 条此类通知且其间你没有发出任何提示后，后续通知不开启新的轮次，而是在下一个轮次读取；`CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` 可设置另一个数值，将其设为 `0` 则会取消该限制。
- 如果轮次正在运行，通知会被送到该轮次中。
- 子代理、处于 Plan 模式的会话以及用户刚刚中断的会话不会被唤醒，模型会在下一个轮次读取通知。

如需关闭此功能，可在环境变量中设置 `CCN_BACKGROUND_WAKE=0`，或者：

```toml
# $CODEX_HOME/config.toml
[features]
wake_on_agent_messages = false
```

这样设置后，命令不再发送通知，代理或钩子的通知则要等到下一个轮次才会送达。

## Monitor 与定时提示词

有四个工具可以代替轮询，重新调用模型。`background_tools = false` 会将它们一并关闭。

### `Monitor`

`Monitor` 会启动一个长时间运行的命令，并将该命令写入的内容告知模型。

| 参数 | 默认值 | 说明 |
| --- | --- | --- |
| `command` | | 要启动的命令 |
| `description` | | 用几个词说明监控的对象 |
| `timeout_ms` | 300000 | 监控器停止命令的时间；取值范围为 1000 到 1800000 |
| `pattern` | 每一行 | 发送的行需要匹配的正则表达式 |

- 该命令按照后台命令的方式启动，适用相同的审批、沙箱和 `Bash` 权限规则。使用其 `session_id` 调用 `write_stdin` 仍然可以读取它的全部输出。
- 输出行会通过 `<monitor_event>` 消息送达，每 2 秒最多一条，每条消息最多包含 40 行，每行最多 2000 字节；`omitted_lines` 统计其余行数。
- 事件会在空闲会话中开启一个轮次。
- 监控器会在到达超时时间时停止该命令，也会在 100 个事件后停止该命令。
- 监控器接管前一刻写出的行会出现在 `write_stdin` 的输出中，但不会出现在任何事件中。

### `CronCreate`, `CronList`, `CronDelete`

`CronCreate` 会为会话安排一条定时提示词。

| 参数 | 默认值 | 说明 |
| --- | --- | --- |
| `cron` | | 本地时间的表达式，包含 5 个字段，依次为分钟、小时、日、月、星期 |
| `prompt` | | 要发送的文本 |
| `recurring` | `true` | 每次匹配时都发送，或只发送一次 |

- `cron` 接受 `*`、数字、范围、步长和列表。星期日为 0 或 7。同时指定日期和星期时，匹配其中任意一个即可。
- 到期的任务会以 `<scheduled_prompt>` 消息的形式送达，并开启一个轮次；如果此时有轮次正在运行，则会等待该轮次结束。
- 会话结束后，任务就会消失。每个会话最多容纳 50 个任务。
- 周期性任务满 7 天后会进行最后一次运行。
- 如果某个定时计划在未来一年内没有执行时间，就会被拒绝。
- `CronList` 会列出任务及其下一次执行时间；`CronDelete` 会按 id 取消单个任务。
