# 折叠历史

<p align="right">
    <a href="../context-folding.md">English</a> | <strong>中文</strong>
</p>

在长会话中，模型会用自己撰写的摘要替换掉不再需要的历史片段，并可按 ID 读回原始内容。该功能默认开启。如需关闭：

```toml
# ~/.codex/ccn-config.toml
[harness]
context_folding = false
```

## 工具

该设置向模型提供三个工具：

| 工具 | 作用 |
| --- | --- |
| `fold_history` | 用一个摘要替换一段或多段历史，每段历史由首尾 ID 指定，并同时给出主题和摘要。 |
| `search_history` | 带 `query` 时，列出整个会话中包含查询词的条目；不带 `query` 时，按轮次给出当前上下文窗口的概览。 |
| `read_history` | 按会话记录时的原样，完整返回给定 ID 和范围对应的条目。 |

`search_history` 和 `read_history` 读取会话保存的历史记录（`~/.codex/sessions/`），其中包括压缩时已被摘要的部分。对于没有保存历史记录的会话，这两个工具只能找到其当前上下文窗口中的条目。

## ID 与引用

| 形式 | 表示什么 |
| --- | --- |
| `<session>/<number>` | 历史中的一个条目：一条消息、一次工具调用或一条工具输出。`<session>` 是会话 ID 的最后八位十六进制数字。示例：`0193ab7c/120`。 |
| `<session>/<first>-<last>` | 由若干条目组成的范围。 |
| `<session>/F<number>` | 一条折叠记录。 |
| `FOLD "<id>"` | 一条折叠记录，模型读写时使用这种形式。 |
| `SKILL "<name>"` | 一个[技能](../skills.md)，其文本已被折叠或压缩掉。模型会再次调用该技能，以读取其中的文本。 |

会话被重命名、恢复或压缩后，ID 仍然有效。分叉出的会话拥有自己的 ID，并按原会话的 ID 读取它继承的条目。子代理按父代理的 ID 读取父代理保存的条目。

折叠记录在历史中显示为一行头部，下面是其摘要：

```text
[FOLD "0193ab7c/F3" stands for 0193ab7c/120-158: the test run. Originals: read_history 0193ab7c/F3]
cargo test fails in parse::needle (src/parse.rs:88): expected Needle, got Haystack.
```

当被折叠的片段包含技能文本时，头部会以第二行将其列为 `SKILL "<name>"`。

## 不会被折叠的内容

用户消息、指令以及历史中最近的部分，即最近三次工具调用和至少最近 12,000 个 token，永远不会被折叠。

## 恢复、分叉与回滚

恢复后的会话保留相同的折叠记录。从某个折叠之前的时点分叉出的会话，该折叠所涉及的条目处于未折叠状态；回滚执行该次折叠的那一轮，则会撤销这条折叠记录。

## 压缩

压缩会逐字保留最新的折叠记录，最多保留其中 20,000 个 token，并将较早的折叠记录与对话的其余部分一起摘要。这些折叠记录的原始内容仍可按 ID 搜索和读取。

## 提示缓存

折叠后的请求中，第一个被折叠条目之前的部分会从[提示缓存](prompt-cache.md)中读取，并从该条目起重新发送。`jjcn debug cache-stats <ROLLOUT>` 会显示每次折叠的开销和节省量。
