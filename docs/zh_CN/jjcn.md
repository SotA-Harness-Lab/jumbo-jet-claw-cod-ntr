# jjcn 的改进

<p align="right">
    <a href="../jjcn.md">English</a> | <strong>中文</strong>
</p>

以下是 jjcn 对 harness 本身所做的改动，每项都在对应主题的页面中说明。[Claude Code 兼容性](../claude-compat.md) 中所述内容同样适用。

| 主题 | jjcn 的行为 |
| --- | --- |
| [长时间运行的命令与后台任务](long-running-work.md) | `Bash` 命令超时后会继续在后台运行；较长的输出会保存到文件中；后台任务结束后，空闲会话会继续运行；模型可以使用 `Monitor`、`CronCreate`、`CronList` 和 `CronDelete`。 |
| [完成工作的轮次](turns.md) | 因达到输出 token 上限而被截断的响应会继续生成，做到一半停下的轮次会被送回继续完成。 |
| [提示缓存](prompt-cache.md) | 每个请求都会尽可能复用前一个请求的内容；`jjcn debug cache-stats` 会显示会话中有多少内容来自缓存。 |
| [折叠历史记录](context-folding.md) | 模型会把历史记录中的若干段折叠成摘要，在会话中搜索，并按 id 读回条目。 |
| [替换模型指令中的部分内容](prompt-sections.md) | 指令中的某一部分可以替换为你自己的文本。 |
| [回退](rewind.md) | 回到更早的提示词时，可以恢复智能体自那以后改动过的文件。 |
| [权限模式](permissions.md)、[沙箱与审批](../sandbox.md) | Full Access 仍会按你自己的规则发起询问；在“Approve for me”模式下，由模型决定；`sudo` 在沙箱外运行，GPU 则在沙箱内工作。 |
| [非交互模式](../exec.md) | 无人值守的运行可使用 `jjcn exec --dangerously-approve-everything`。 |
| [后台服务器](../getting-started.md#the-background-server) | 会话在终端界面中运行，并随终端界面一起结束；`--daemon` 会让会话在后台服务器中运行。 |
| [配置](../config.md#the-forks-own-file-ccn-configtoml) | `ccn-config.toml` 中用于开启或关闭这些功能的 `[harness]` 配置项包括 `git_head_notes`：该配置项会在模型所在的分支或 HEAD 发生变化时通知模型。 |
| [`prompts/`](../../prompts/README.md) | 程序发送给模型的每条提示词各占一个文件。 |
