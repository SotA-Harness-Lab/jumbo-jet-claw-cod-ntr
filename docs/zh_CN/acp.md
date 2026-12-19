# 在编辑器中使用 jjcn：Agent Client Protocol

<p align="right">
    <a href="../acp.md">English</a> | <strong>中文</strong>
</p>

`jjcn acp` 将 jjcn 作为 [Agent Client Protocol](https://agentclientprotocol.com)（ACP）的 Agent 运行。Zed、ZapNG 等 ACP 客户端会将它作为子进程启动，并在自己的界面中显示 jjcn 的回复、工具调用、diff 和审批请求。

该会话就是普通的 jjcn 会话，读取与终端界面相同的配置，也可以用 `jjcn resume <SESSION_ID>` 继续。

## 启动

```shell
jjcn acp
```

客户端会运行这条命令。该进程在标准输入和标准输出上使用 JSON-RPC 2.0 协议，以 ACP 版本 1 进行通信，每行一条 JSON 消息，直到客户端关闭标准输入。日志行会写入标准错误，内容要么只有错误，要么是 `RUST_LOG` 要求的内容。

| 选项 | 作用 |
| --- | --- |
| `--strict-config` | 遇到配置无法识别的设置项时，启动会失败。 |
| `-c`, `--config <KEY>=<VALUE>` | 为当前进程设置一个 `config.toml` 键。可重复指定。 |

## 登录

连接客户端前，先在终端中登录一次。

```shell
jjcn login
```

为进程设置的环境变量 `CODEX_API_KEY` 会用来代替已保存的登录信息。

客户端无法代你登录。使用 OpenAI 自己的端点且未登录时，创建或打开会话、发送提示都会失败，并返回 ACP 错误 `auth_required`（代码 `-32000`）。

## 连接客户端

### Zed

在 Zed 的 `settings.json` 中将 jjcn 添加为自定义 Agent 服务器：

```json
{
  "agent_servers": {
    "jjcn": {
      "type": "custom",
      "command": "<PATH_TO_JJCN>",
      "args": ["acp"],
      "env": {}
    }
  }
}
```

`<PATH_TO_JJCN>` 是 `jjcn` 程序的完整路径（`which jjcn` 会输出该路径）。`jjcn` 这个键就是 Zed 在 Agent 面板中显示的标签。

### ZapNG

ZapNG 会启动它按名称认识的 Agent。要让它将 jjcn 作为其 Codex Agent 启动，可以使用以下任一方式：

- 一份 harness 清单。将 `warp-harness.json` 文件放入 `WARP_HARNESS_SIDECAR` 指定的目录，并将 `jjcn` 程序放在该目录下的 `usr/local/bin/jjcn`：

  ```json
  {
    "schema_version": 1,
    "harness": "codex",
    "acp": { "program": "jjcn", "args": ["acp"] }
  }
  ```

- 在 ZapNG 的 `PATH` 中放置一个名为 `codex-acp` 的程序来运行 `jjcn acp`，例如以下脚本：

  ```shell
  #!/bin/sh
  exec <PATH_TO_JJCN> acp "$@"
  ```

ZapNG 会为该进程设置 `CODEX_HOME` 和 `INITIAL_AGENT_MODE`，jjcn 会遵循这两项设置。

### 其他客户端

配置客户端，使其将 `jjcn acp` 作为 stdio Agent 运行。

## 客户端能做什么

### 方法

| 方法 | 支持情况 |
| --- | --- |
| `initialize` | 返回协议版本 1 和以下能力。 |
| `session/new` | 在给定的 `cwd` 下启动会话，使用客户端的 `mcpServers` 和 `additionalDirectories`。返回 `modes` 和 `configOptions`。 |
| `session/load` | 打开已存储的会话，并在响应前以 `session/update` 通知的形式重放其历史记录。 |
| `session/resume` | 打开已存储的会话，但不重放历史记录。 |
| `session/list` | 列出已存储的会话，按从新到旧排列；给出 `cwd` 时只列出该 `cwd` 下的会话；通过 `cursor` 分页。 |
| `session/close` | 停止该会话的轮次，并释放会话。 |
| `session/prompt` | 运行一个轮次。轮次完成时返回 `end_turn`，被取消时返回 `cancelled`。 |
| `session/cancel` | 中断正在运行的轮次。仍在排队等待的提示会收到 `cancelled` 响应。 |
| `session/set_mode` | 选择权限模式。 |
| `session/set_config_option` | 选择一个配置选项的值，并返回所有选项。 |
| `session/request_permission` | 当某个操作需要审批时，由 jjcn 发送给客户端。 |
| `_session/steering` | 扩展：向正在运行的轮次添加消息。该扩展在 `initialize` 响应中通过 `_meta.steering.supported` 声明。 |

会话 ID 就是 jjcn 会话的 ID，也就是 `jjcn resume <SESSION_ID>` 接收的那个 ID。

在轮次运行期间到达的提示会等待，并在该轮次结束后运行。消息加入正在运行的轮次时，`_session/steering` 返回 `{"outcome": "injected"}`；没有轮次能接收消息时，返回 `{"outcome": "promptRequired"}`，客户端随后会将该消息作为提示发送。

### 提示内容

jjcn 接受文本、图像、资源链接和内嵌文本资源。资源链接会以 Markdown 链接的形式传给模型；内嵌文本资源则会以链接后跟其文本的形式传给模型。音频和内嵌二进制资源会被拒绝，并返回 `invalid_params`。

随会话传入的系统提示会在 `append` 模式下被接受，并添加到 jjcn 自身的指令中；`override` 模式会被拒绝。

### 会话更新

| 更新 | 触发时机 |
| --- | --- |
| `agent_message_chunk` | 回复内容，流式传输。 |
| `agent_thought_chunk` | 推理摘要，流式传输。 |
| `tool_call`, `tool_call_update` | Agent 使用的每个工具：其标题、类型、状态、输入（`rawInput`）、位置和结果。 |
| `plan` | Agent 的待办列表，每次发生变化时。 |
| `usage_update` | 上下文窗口中的 token 数量，以及窗口大小。 |
| `session_info_update` | 会话的标题，在 jjcn 为其命名后。 |
| `current_mode_update`, `config_option_update` | 模式或某个选项发生变化时。 |
| `user_message_chunk` | `session/load` 重放历史记录时，用户之前的消息。 |

工具调用所携带的工具名称和输入，与模型写出的一致。其类型取决于工具：

| 工具 | 类型 | 标题 |
| --- | --- | --- |
| `Bash` | `execute` | 命令 |
| `Read` | `read` | `Read <FILE>`，位置为文件和行号 |
| `Edit`, `Write`, `NotebookEdit` | `edit` | 文件，每个变更块对应一个 `diff` |
| `Grep`, `Glob`, `WebSearch` | `search` | 模式或查询 |
| `WebFetch` | `fetch` | 地址 |
| MCP 工具 | `other` | `<SERVER>: <TOOL>`；名称为 `mcp__<SERVER>__<TOOL>`，`rawInput` 为 `{server, tool, arguments}` |
| 其他 | `other` | 工具名称；子 Agent 的描述、技能的名称 |

shell 命令的输出会在命令结束时以文本内容的形式到达。如果客户端在其能力的 `_meta` 中声明了 `terminal_output`，则会改为实时接收输出。输出会通过 `tool_call_update` 的 `_meta`（`terminal_info`、`terminal_output`、`terminal_exit`）传来，并带有一个标明显示终端的 `terminal` 内容块。

`TodoWrite` 不会作为工具调用显示，其列表就是 `plan` 更新。子 Agent 只会显示为启动它的那一个工具调用；子 Agent 自身的工具调用不会显示，但其审批请求会显示。

### 审批

当工具调用需要审批时，jjcn 会发送 `session/request_permission`，附带该工具调用以及下列选项中本次请求提供的选项：

| 选项 ID | 类型 | 含义 |
| --- | --- | --- |
| `allow_once` | `allow_once` | 是，仅这一次。 |
| `allow_session` | `allow_always` | 是，直到本会话结束。 |
| `allow_rule` | `allow_always` | 是，并始终允许以这种方式开头的命令。 |
| `allow_always` | `allow_always` | 是，始终允许（MCP 工具）。 |
| `reject` | `reject_once` | 否；轮次继续，并告知 Agent。 |
| `reject_and_stop` | `reject_once` | 否，并停止轮次。 |

结果 `cancelled` 会停止轮次。任何不是所提供选项 ID 之一的回答都视为 `reject`。

### Agent 提出的问题

Agent 提出的问题（`AskUserQuestion`）会以 Agent 文本的形式显示，选项带有编号，随后本次提示结束。你的下一条消息就是答案，可以是选项的编号或标签，也可以是其他文本；允许多选的问题则以逗号分隔的列表作答。多个问题按顺序回答，每行回答一个。

### 权限模式

模式会同时以 ACP `modes` 和配置选项 `mode` 的形式提供。

| 模式 ID | Agent 可以执行的操作 |
| --- | --- |
| `read-only` | 读取文件。编辑或运行命令前会先询问你。 |
| `workspace-write` | 在工作区内编辑文件并运行命令。超出工作区前会先询问你。 |
| `agent` | 与 `workspace-write` 相同，但超出工作区的请求会自动审查，而不是展示给你。 |
| `agent-full-access` | 可在任意位置编辑文件并运行命令，可访问网络，且无需询问。 |

新会话会以你的 jjcn 设置所指定的模式启动。将环境变量 `INITIAL_AGENT_MODE` 设为上述某个 ID，新会话就会改用该模式启动。

### 配置选项

| 选项 ID | 类别 | 值 |
| --- | --- | --- |
| `model` | `model` | jjcn 为你的账户提供的模型。 |
| `reasoning_effort` | `thought_level` | 所选模型支持的推理强度。 |
| `mode` | `mode` | 上述权限模式。 |
| `collaboration_mode` | `collaboration_mode` | `default` 执行任务；`plan` 提出计划，不做任何更改。 |

请在轮次之间选择值。

### MCP 服务器

客户端随会话传入的 MCP 服务器会添加到 jjcn 已配置的服务器中，供该会话使用。支持 stdio 服务器和 HTTP 服务器；SSE 服务器会被拒绝。服务器名称可以包含字母、数字、`_` 和 `-`。

## 不支持的功能

- 版本 1 以外的 ACP 版本。
- 通过客户端登录或登出（`authenticate`、`logout`）：请使用 `jjcn login` 和 `jjcn logout`。
- 客户端的文件系统与终端方法（`fs/*`、`terminal/*`）。jjcn 自行读写文件并运行命令，因此看不到编辑器缓冲区中尚未保存的文本。
- 斜杠命令（`available_commands_update`）。
- MCP 服务器要求用户填写或打开的表单和链接（MCP elicitation）会被拒绝。
- 提示中的音频。
- 通过客户端删除或分叉会话。
