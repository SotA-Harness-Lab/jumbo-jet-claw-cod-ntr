# 回退：回到更早的提示词

<p align="right">
    <a href="../rewind.md">English</a> | <strong>中文</strong>
</p>

输入框为空时，连按两次 Esc，选择一条提示词，然后按 Enter。如果被回退的轮次改动过文件，会显示一个列表，列出这些文件，并询问要恢复代码、恢复对话，还是两者都恢复。

恢复代码会将每个文件恢复到这些轮次中最早一轮之前的状态，并删除这些轮次创建的文件。

只有使用 `Write`、`Edit` 和 `apply_patch` 进行的编辑才会被恢复。以下情况不在恢复范围内：

- 由 shell 命令或手动操作产生的改动；
- 使用 `apply_patch` 删除的非文本文件；
- 大小超过 10 MiB 的文件；
- 远程环境中的编辑。

当某个轮次中的编辑属于后三类时，列表会提示这些文件最终可能无法完全恢复原状。

检查点保存在 `$CODEX_HOME/file-history/<thread>/<turn>.json` 中，仅用户本人可读，且不会随会话结束而删除。如需关闭：

```toml
# ~/.codex/ccn-config.toml
[harness]
file_checkpoints = false
```
