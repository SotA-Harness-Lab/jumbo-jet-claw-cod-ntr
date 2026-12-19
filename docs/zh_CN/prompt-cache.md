# 提示缓存

<p align="right">
    <a href="../prompt-cache.md">English</a> | <strong>中文</strong>
</p>

模型提供商对请求中与上一次请求开头逐字节相同的部分收费更低，响应也更快。

jjcn 依次发送基础指令、工具定义和对话内容。前两部分在一个上下文窗口内保持不变，也就是从会话开始或某次压缩之后，到下一次压缩为止。

## 共享开头何时结束

- 压缩：下一次请求只共享基础指令和工具定义。
- [折叠](context-folding.md)：下一次请求从缓存中读取，读到第一个被折叠的条目为止。
- 更换模型。
- 某个 MCP 服务器的工具在第一次请求之后才到达。
- 暂停时间超过提供商保留缓存的时长。

## 要等到下一个上下文窗口才生效的变更

为了让工具定义保持不变，这些变更要等到下一次压缩之后或下一个会话才生效：

- 对工具定义所读取的文件所做的修改，包括 `Agent` 工具的 agent 类型，以及 `Bash` 的限制和 Git 指令。
- 在会话运行期间写入的、针对整个工具的拒绝规则。该工具的调用会立即被拒绝；该工具稍后会从提供给模型的工具列表中移除。

技能的 `disallowed-tools` 从不会改变该列表。对它列出的工具的调用会被拒绝（[技能](../skills.md)）。

## 衡量缓存

```sh
jjcn debug cache-stats <ROLLOUT>
```

`<ROLLOUT>` 是某个已保存会话的文件，路径为 `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`。该命令会输出一张以制表符分隔的表格，每个模型请求占一行：

```text
request	model	input_tokens	cached_input_tokens	cached_share
1	gpt-5.2	12000	0	0.0%
2	gpt-5.2	12400	11900	96.0%
compaction	-	-	-	-
3	gpt-5.2	6100	5800	95.1%
total	-	30500	17700	58.0%
```

带有该次折叠 id 的 `fold` 行会标出模型执行折叠的位置。当会话发生过折叠时，后面还会给出第二张表格：

```text
fold	folded_tokens	summary_tokens	next_uncached_input	requests_after
0193ab7c/F1	41230	1480	9000	14
```

| 列 | 含义 |
| --- | --- |
| `cached_share` | `cached_input_tokens` 占 `input_tokens` 的比例。 |
| `next_uncached_input` | 折叠之后的那次请求中未从缓存读取的输入，也就是这次折叠的成本。 |
| `requests_after` | 下一次折叠或压缩之前的请求数，其中每个请求都会读取摘要来代替被折叠的 token。 |

上面的数字仅用于展示表格布局。如果提供商不报告缓存的 token，每一行都会显示 0。

如果某个请求的工具定义与前一个请求不同，该请求会连同所属轮次的 id 一起，以 `info` 级别写入日志。
