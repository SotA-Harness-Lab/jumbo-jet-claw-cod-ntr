# 能把工作做完的轮次

<p align="right">
    <a href="../turns.md">English</a> | <strong>中文</strong>
</p>

轮次本会在两种情况下提前结束，jjcn 会让它继续进行。这两种情况生效时都会给出警告，相关配置都位于 `~/.codex/ccn-config.toml`（参见[配置](../config.md#the-forks-own-file-ccn-configtoml)）：

```toml
[harness]
output_limit_continuations = 3
continue_unfinished = 3
unfinished_judge = true
```

| 配置项 | 默认值 | 含义 |
| --- | --- | --- |
| `output_limit_continuations` | `3` | 因达到输出 token 上限而被截断的响应，连续多少个会被续写。`0` 表示关闭。 |
| `continue_unfinished` | `3` | 仍有工作未完成就停止的轮次，连续多少次会被送回继续执行。`0` 表示关闭，判断模型也会一并关闭。 |
| `unfinished_judge` | `true` | 是否让模型读取最后一条回答，以判断是否还有工作未完成。 |

## 因达到输出 token 上限而被截断的响应

模型会被要求继续生成，并给出更短的响应。该响应已经完成的工具调用和消息都会保留，已经开始输出的文本会按原样保留。达到续写次数上限后，如果响应再次被截断，轮次就会失败，并返回 `Incomplete response returned, reason: max_output_tokens`。

当 `responses.process_mode = "after_complete_response"` 时，被截断的响应不会保留任何内容，模型会重新执行该步骤。

## 在仍有工作未完成时停止的轮次

轮次结束前，jjcn 会检查三种迹象。一旦发现其中一种，它就会要求模型继续执行，或者明确说明需要用户提供什么。这三种迹象分别是：

- **只有 Commentary，没有后续动作。** 最后一条消息宣布了下一步，但之后没有工具调用。
- **计划中仍有未完成的步骤。** 轮次修改了 `TodoWrite` 计划，而其中仍有尚未完成的步骤。该计划的每个版本都会把该轮次送回继续执行一次。
- **回答中留有未完成的工作。** 如果轮次使用过工具，就会有一个模型判断 agent 是否在仍有自己能做的工作时停了下来。

判断模型是 `[hooks.models]` 中指定为 `default` 的模型，或者是会话自身的模型，两者均以低推理强度运行。如果判断模型执行失败或耗时超过一分钟，该轮次就会结束。

一个轮次总共最多会被送回继续执行 4 × `continue_unfinished` 次；发起工具调用的请求会重新开始计算连续次数。轮次真正结束时，Stop hooks 才会运行。

这套机制不适用于 Plan 模式，也不适用于已超过 `maxTurns` 的 subagent，也不适用于 jjcn 自身的会话（审查、压缩、记忆整合、hooks）。对于发送消息时不带 phase 的模型，只能靠它的计划和判断模型来发现。
