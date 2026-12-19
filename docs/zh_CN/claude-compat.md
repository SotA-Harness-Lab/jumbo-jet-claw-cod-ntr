# Claude Code 兼容性

<p align="right">
    <a href="../claude-compat.md">English</a> | <strong>中文</strong>
</p>

jjcn 会在 Claude Code 存放配置的位置读取其配置，这些位置包括主目录和各个项目。程序不会复制或设置任何东西。只要下面这些文件存在，就会被使用。

用户的 Claude Code 目录是 `~/.claude`，也可能是启动环境中 `CLAUDE_CONFIG_DIR` 指定的目录，其中包括用于 MCP 的 `.claude.json`。项目配置位于项目的 `.claude` 下。

本文中，“Codex”指本程序。每项功能只归入一个章节。某项功能如果只部分可用，可用的部分会归入下面前两章之一，其余部分归入后两章之一。

| 章节 | 内容 |
| --- | --- |
| 读取的内容 | 所有会被使用的 Claude Code 文件和设置，以及它们各自会变成什么 |
| 与 Claude Code 的差异 | 可用，但行为与 Claude Code 不完全一致的部分 |
| 完全兼容 | 行为与 Claude Code 一致的功能，以及使其如此实现的机制 |
| 尚未实现 | Claude Code 有而本程序欠缺的功能，以及本程序中与之最接近的功能 |
| 不打算做 | 本程序不会做的内容：与 Codex 核心绑定的差异，以及超出其范围的功能 |

各状态单元格的含义如下：

| 单元格内容 | 含义 |
| --- | --- |
| **ccn 状态** | ccn 中相关工作的日期和提交；ccn 是 jjcn 所基于的程序，jjcn 的兼容性改动也取自 ccn |
| **保持现有覆盖** | 该行描述的行为是 ccn 的目标 |
| **留给 jjcn** | 其余部分需要在 harness 中做比 ccn 更深入的工作 |
| **P0**、**P1**、**P2** | 优先级：配置查找、信任与权限；指令，以及借助技能、钩子、工具、代理、MCP 和插件开展的常规工作；输出、呈现与边界情况 |
| **jjcn** | [jjcn](https://github.com/SotA-Harness-Lab/jumbo-jet-claw-cod-ntr) 在该行所述内容之外所做的工作，并注明日期和提交；或它设定的目标：该行所述的全部行为（**完整目标**），或其中指明的子集（**部分目标**）；如果它自身没有对应内容，则记为短横线 |

## Claude Code 的对比基准

Claude Code 每隔几天就会变化，因此关于它的任何说明都只在对应日期内有效。所有表格中的“Claude Code”列最后一次核对是在 **2026-12-15**，依据如下：

| 来源 | 状态 |
| --- | --- |
| Claude Code 的文档，地址为 `https://code.claude.com/docs/en/`（包括 `hooks`、`skills`、`sub-agents`、`mcp`、`memory`、`permissions`、`permission-modes`、`settings`、`settings-reference`、`env-vars`、`sandboxing`、`model-config`、`tools-reference`、`plugins-reference` 页面，以及索引 `https://code.claude.com/docs/llms.txt`） | 以 2026-12-15 当天提供的内容为准，当时其更新日志（`https://code.claude.com/docs/en/changelog`）中的最新版本为 **2.1.347**；更新日志于 2026-12-15 读取，读取范围截至该版本 |
| Claude Code 源码的参考副本 | 状态截至 2026-11-16。未标明对应 Claude Code 的哪个版本，但最早的提交日期为 2026-03-31，介于 2.1.87（2026-03-29）和 2.1.89（2026-04-01）之间；其维护者只引入了少量后续改动，更新日志中从 2.1.89 起新增的功能都曾在该副本中逐一查找 |

两者不一致时，以文档为准；对于只有文档才有的内容，单元格会写“较新版本”，并在文档指明时附上引入该改动的版本。未提及版本的单元格，表示在两者中或仅有源码可查时结果相同。

保持更新的做法：

- 从上述版本到最新版本阅读更新日志，并查阅上述页面了解变化；修正受影响的表格行，为每项新功能新增一行，并在本 fork 或 Claude Code 改变某项功能的归属时，将对应行移到另一章节。
- 随后修改本节中的日期和版本，这一步必须放在最后。该日期表示所有表格都已对照该版本核对过。
- 当本 fork 改变对某项 Claude Code 功能的处理方式时，要在同一个提交中修改对应的行，包括其状态；该提交自身的 id 要等到下一次提交时再写入，因为一个提交无法引用自己。移到“完全兼容”或“与 Claude Code 的差异”章节的行，要连同新状态一起移动。

## 本 fork 自有设置（ccn-config.toml）

本程序独有的设置位于 `$CODEX_HOME/ccn-config.toml`（默认是 `~/.codex/ccn-config.toml`），绝不会写入 Codex 的 `config.toml`。该文件在会话开始时读取，所有键都是可选的。

文件无法解析，或某个键的取值类型不正确时，程序会报告一条启动警告并使用默认值。程序不认识的键或配置节只会在日志中注明。

```toml
[claude.plugins]
# Claude Code plugins to use even when they are found incompatible with Codex
# (see "Which plugins are used"), by their <plugin>@<marketplace> id.
enable = []

[hooks.models]
# Which Codex model judges a `prompt` or `agent` hook in the place of the Claude model its
# handler names (see "Hooks"), and runs a subagent in the place of the Claude model its file
# or the `Agent` call names (see "Subagents"). `default` is for a hook handler that names none.
# default = "gpt-5.5-mini"
# haiku = "gpt-5.5-mini"
# "claude-sonnet-4-6" = "gpt-5.5"

[ui]
# The TUI's language, a BCP 47 tag ("en", "zh-CN"); the system's language when left out.
# language = "zh-CN"

[harness]
# The defaults.
# output_limit_continuations = 3
# continue_unfinished = 3
# unfinished_judge = true
# background_on_timeout = true
# spill_long_output = true
# background_tools = true
# file_checkpoints = true
# unsandboxed_commands = ["sudo", "su", "doas"]
# context_folding = true
# git_head_notes = true

[version]
# The Codex version reported to the service (see "The version reported to the service").
# Set `override` to have that version reported as it is; the program then looks nothing up.
# override = "0.171.0"
# The latest official Codex release. The program writes this key itself.
# upstream = "0.171.0"
```

| 键 | 类型 | 默认值 | 作用 |
| --- | --- | --- | --- |
| `claude.plugins.enable` | 字符串列表 | `[]` | 即使发现不兼容也会使用的 Claude Code 插件 |
| `hooks.models` | 字符串表 | 空 | Claude 模型名称（或其一部分）到 Codex 模型的映射；该 Codex 模型负责判断指定该名称的 `prompt` 和 `agent` 钩子，并运行指定该名称的子代理。`default` 用于未指定名称的钩子 |
| `ui.language` | 字符串 | 系统语言 | TUI 的语言：简体中文（`zh-CN`）或英文；没有对应译文的语言使用英文 |
| `harness.output_limit_continuations` | 整数 | `3` | 在一轮失败之前，连续多少个因达到输出 token 上限而被截断的响应会被续写；`0` 表示从不续写 |
| `harness.continue_unfinished` | 整数 | `3` | 当一轮即将结束时工作尚未完成，连续将其退回继续工作的次数；`0` 表示关闭 |
| `harness.unfinished_judge` | 布尔值 | `true` | 由一个模型（`hooks.models` 中的 `default`，否则为会话使用的模型）阅读即将结束的一轮的最后一条回答，以判断是否还有未完成的工作；`continue_unfinished` 为 `0` 时不作任何判断 |
| `harness.background_on_timeout` | 布尔值 | `true` | 达到超时限制的 `Bash` 命令会留在后台继续运行 |
| `harness.spill_long_output` | 布尔值 | `true` | 对模型来说过长的命令输出会保存在文件中，并告知模型 |
| `harness.background_tools` | 布尔值 | `true` | 向模型提供 `Monitor`、`CronCreate`、`CronList` 和 `CronDelete` |
| `harness.file_checkpoints` | 布尔值 | `true` | 会保留代理编辑所替换的内容，以便在对话中回退时恢复文件 |
| `harness.unsandboxed_commands` | 字符串列表 | `["sudo", "su", "doas"]` | 从一开始就请求脱离沙箱的命令；`[]` 表示关闭 |
| `harness.context_folding` | 布尔值 | `true` | 向模型提供可将历史折叠为摘要、搜索历史并按 id 读回条目的工具 |
| `harness.git_head_notes` | 布尔值 | `true` | 当模型检出的分支或提交发生变化，且不是由模型自己执行的 Git 命令造成时，会告知模型 |
| `version.override` | 字符串 | 未设置 | 原样上报给服务的 Codex 版本；设置后不再查询最新版本 |
| `version.upstream` | 字符串 | 未设置 | 最新的 Codex 官方版本，由程序自行写入，并在未设置 `version.override` 时上报 |

TUI 只在启动时读取一次 `ui.language`；环境变量 `CCN_LANGUAGE` 一旦设置，其优先级高于该配置。

### 上报给服务的版本

服务根据请求中上报的版本决定程序可以使用哪些模型。服务会拒绝使用 ChatGPT 账户、版本为 `0.0.0`（从源码构建的版本）的请求，并提示：“The '<model>' model is not supported when using Codex with a ChatGPT account”。

| `[version]` 中的设置 | 上报的版本 | 对最新官方版本的查询（npm 包 `@openai/codex` 的 `latest`） |
| --- | --- | --- |
| `override` | `override`，原样上报 | 无 |
| 仅设置 `upstream` | `upstream` | 从终端启动时在后台查询，查询结果写入 `upstream` 供下次启动使用；无人值守的启动（脚本中的 `jjcn exec`、后台服务器）不查询 |
| 两者都未设置 | 构建自身的版本 | 每次启动时都会查询。版本为 `0.0.0` 的构建会询问是否等待查询并上报查到的版本；无人可询问的启动会等待，最多 15 秒 |

版本在每个进程中只确定一次，因此正在运行的后台服务器会一直保留自己的版本，直到重启。两者不一致时，TUI 的标题栏会同时显示两者（`v0.0.0, reporting 0.172.0`）；`jjcn --version` 显示构建自身的版本。

## 读取的内容

| Claude Code | 在 Codex 中 | 变更何时生效 |
| --- | --- | --- |
| `~/.claude/skills/` | 用户技能根目录，与 `~/.agents/skills` 并列 | 与其他任何技能根目录相同 |
| 项目的 `.claude/skills/` | 仓库技能根目录，与 `.agents/skills` 并列，位于从项目根目录到工作目录的各级目录 | 与其他任何技能根目录相同 |
| `~/.claude/commands/`、项目的 `.claude/commands/` | 按文件路径命名的技能 | 与其他任何技能根目录相同 |
| `~/.claude/CLAUDE.md` | 追加到全局指令中，位于 `$CODEX_HOME/AGENTS.md` 之后 | 下次请求时 |
| 不带 `paths:` 的 `~/.claude/rules/**/*.md` | 追加在 `CLAUDE.md` 之后，每个目录中的条目按名称排列 | 下次请求时 |
| `CLAUDE.md`、`.claude/CLAUDE.md`、不带 `paths:` 的 `.claude/rules/**/*.md`、`CLAUDE.local.md` | 项目指令，排在项目的 `AGENTS.md` 文件之后 | 加载项目指令时 |
| `~/.claude/projects/<project>/memory/` | Claude Code 关于编写记忆的指令和 `MEMORY.md` 索引，作为项目指令放在最后；该目录在沙箱中可写 | 加载项目指令时 |
| 带 `paths:` 的规则，以及工作目录以下各级目录中的指令文件 | 一旦处理到它们覆盖的文件，就展示给模型 | 立即 |
| `~/.claude/settings.json`、`.claude/settings.json`、`.claude/settings.local.json` 中的 `hooks`（位于工作目录和仓库根目录） | 钩子，与 Codex 自身的钩子并列 | 下次提示或工具调用时 |
| 上述文件中的 `env` | 添加到 Codex 所运行命令的环境中 | 下次提示或工具调用时 |
| 上述文件中的 `effortLevel` | 当 Codex 自身配置未设置时，作为默认推理强度 | 下次会话时 |
| `~/.claude/settings.json` 和受信任项目设置中的 `language` | 当 Codex 自身的开发者提示词未设置时，作为回复语言 | 下次会话时 |
| 上述文件中的 `claudeMdExcludes` | glob 模式覆盖的指令文件、规则和导入项不会被读取 | 加载指令时 |
| 上述三个设置文件中的 `permissions.allow`、`ask`、`deny` | 每次调用前由 Claude 工具集检查 | 下次工具调用时 |
| `~/.claude/settings.json` 中的 `permissions.denyInsteadOfPrompting` | 对于其自身 `ask` 规则原本会提示的调用，Claude 工具集直接拒绝 | 下次工具调用时 |
| `~/.claude/agents/**/*.md`、`.claude/agents/**/*.md` | 代理角色 | 描述在下次会话时生效，指令在每次启动子代理时生效 |
| 设置文件中的 `agent` | 当 `--agent` 未指定名称时，会话运行时使用的子代理 | 下次会话时 |
| `<memory base>/agent-memory/<name>/`、`.claude/agent-memory/<name>/`、`.claude/agent-memory-local/<name>/` | 子代理自身的记忆（`memory:`）：Claude Code 关于编写该记忆的指令及其 `MEMORY.md`，位于子代理提示词之后；该目录在沙箱中可写 | 每次启动子代理时 |
| `~/.claude.json` 中的 `mcpServers`、`.mcp.json` 中已获批准的服务器 | MCP 服务器，与 Codex 自身的 MCP 服务器并列 | MCP 服务器启动时 |
| 在 Claude Code 中安装并启用的插件 | Codex 插件，从其安装路径加载：技能、命令、代理、MCP 服务器、钩子 | 下次会话时 |

## 与 Claude Code 的差异

### 指令与规则

`CLAUDE.md`、`CLAUDE.local.md` 和规则文件。相应的查找和排布方式与 Claude Code 相同（见“完全兼容”）；下面这些行列出的是不同之处。

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 在模型上下文中的位置 | 位于系统提示词之后的一条用户消息，标题为 `Codebase and user instructions are shown below` | 用户的文件放在 `$CODEX_HOME/AGENTS.md` 之后，项目的文件放在项目 `AGENTS.md` 文件之后，两者都放在 Codex 的指令消息中 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **部分目标。** 在支持两种指令格式的同时，为仅使用 Claude 的会话对齐指令顺序与优先级。 |
| 围绕这些文件的说明文字 | 没有 Codex 的这类说明 | 一段简短的引导语会告知模型：全局指令来自 Claude Code，`/<name>` 表示同名技能，其中提到的钩子可能不会在 Codex 中运行 | 完成于 2026-11-17（`13979cd030`）。**保持现有覆盖。** | **部分目标。** 对 Claude 来源使用兼容的提示词，同时保留各提供商特有的上下文。 |
| 大小限制 | Codex 不设限制 | 这些文件不会按 `project_doc_max_bytes` 截断，该设置仍作用于 `AGENTS.md`，而全局指令从不会被截断。Codex 关于 `project_doc_max_bytes`（默认 32 KiB）的启动警告只统计项目的 `AGENTS.md` 文件，该设置确实会截断这些文件；全局指令和 Claude Code 的文件不计入其中。`project_doc_max_bytes = 0` 会把项目的 Claude Code 文件连同 `AGENTS.md` 一起关闭 | 完成于 2026-11-17（`13979cd030`）；警告仅统计 `AGENTS.md`（2026-11-22）。**保持现有覆盖。** Claude Code 也不会截断这些文件；它会针对过大的文件给出警告（见上文“指令与规则”）。 | — |
| 带 `paths:` 的规则或工作目录下某个目录的指令文件何时显示 | 当 `Read` 访问它们覆盖的文件时；在较新版本中，`Edit`、`Write`，以及对单个文件执行 `cat`、`head`、`tail`、`sed -n` 或 `grep` 也会触发（2.1.293） | 每次工具调用之后，会针对 `Read`、`Write` 或 `Edit` 指定的文件、`Bash` 命令读取的文件（以 Codex 命令解析器识别出的为准，如 `cat`、`sed -n`、`head` 等），以及 `grep` 或 `rg` 在只指定一个文件时搜索的那个文件（同一命令中出现 `cd` 之后不算）显示 | 完成于 2026-11-21。**保持现有覆盖。** 本 fork 已经把 Claude Code 较新版本计入的文件，以及其他 shell 命令触及的文件一并算入。 | — |
| 这类文件以何种方式显示 | 随触发它的那次读取一起显示 | 每个会话显示一次，以开发者消息的形式呈现，标题与其他指令文件相同 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **完整目标。** 为按需指令对齐消息形态和重载生命周期。 |
| 按需显示的过大文件 | 超过大小限制（40,000 个字符）的嵌套 `CLAUDE.md` 只加载开头部分（2.1.309）；即使文件超出剩余上下文，也仍会附加 | 每个按需显示的文件都会在 40,000 个字符处截断，并附上一行说明它已被截断；若截断后的文件仍大于剩余上下文，则不会附加该文件，而是用一行文字指明它，并说明在发生一次压缩后处理它覆盖的文件时，它就会显示 | 完成于 2026-11-21。**保持现有覆盖。** 超出剩余上下文的文件会把对话推入一次压缩；持续指明该文件，直到它覆盖的文件被再次处理，就能让这一轮继续下去。 | **部分目标。** 在提供商暴露所需预算时，对齐附加和截断规则。 |
| 在何处生效 | 任何位置 | 仅当会话环境在本机运行时 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **部分目标。** 通过兼容的执行器文件 API 支持远程发现。 |
| 项目文件对工作目录之外路径的 `@<path>` 引入 | 用户批准该项目的外部引入后才会加载，且只询问一次 | 从不加载 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **部分目标。** 通过显式的信任与审批处理来解析外部指令引入。 |
| `AGENTS.md` | 较新版本（2.1.277 起）在找不到 `CLAUDE.md` 时读取它 | 始终读取，并排在 `CLAUDE.md` 文件之前，因为它是 Codex 自己的指令文件 | 已完成（上游 Codex）。**保持现有覆盖。** | **部分目标。** 为 Claude 风格的会话提供仅使用 Claude 指令源的选项。 |
| 还有哪些情况算作处理某个文件 | 提示词中用 `@` 指明的文件，以及 IDE 中打开的文件 | 仅限工具调用 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **部分目标。** 在路径元数据可用时，识别相关的 IDE 和附件事件。 |
| `claudeMdExcludes` | 合并后的绝对路径 glob 会依据链接路径或其目标，跳过指令文件、规则和引入项。无法排除托管指令 | 用户 glob 作用于用户指令。用户设置和受信任的本地项目设置作用于项目指令与按需规则。项目设置作用于本地会话；托管设置仍不在该加载器的范围内 | 完成于 2026-11-22。**P0 部分完成。** 共享指令加载器会在读取文件之前应用这些排除规则 | **部分目标。** 将项目设置应用于初始的用户指令加载，并在托管设置可用时使用托管排除规则。 |
| `CLAUDE_CONFIG_DIR` | 选择用户配置与状态目录。可在启动环境、用户设置或托管设置中设置。较新版本（2.1.347）随后不会从 `~/.claude` 加载任何指令。该目录的 `CLAUDE.md` 可以引入 `@~/.claude/CLAUDE.md`，其 `rules` 可以链接到 `~/.claude/rules` | 启动环境会为设置、权限、指令、钩子、技能、子代理、插件、自动记忆以及 `.claude.json` 中的 MCP 条目选择该目录；随后不再读取 `~/.claude` 的 `CLAUDE.md` 和规则，与 2.1.347 相同 | 完成于 2026-11-22。**P0 部分完成。** 由启动器覆盖 | **部分目标。** 在启动时解析用户或托管设置中声明的重定向。 |
| 针对大型指令文件（超过 40,000 个字符）的警告 | 在启动时显示；较新版本会让阈值随模型的上下文窗口按比例调整（2.1.169） | 针对用户文件和项目文件，Claude Code 的警告（`Large CLAUDE.md file detected (N chars > 40,000)` 及相应文件）会作为启动警告的一部分显示；阈值保持为 40,000 个字符 | 完成于 2026-12-01 | — |

### 技能、斜杠命令及其调用

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 哪些文件夹算作技能 | `<root>/<name>/SKILL.md`，位于根目录下一级；会跟随目录符号链接；同一技能若经两条路径到达，只列出一次 | Codex 的规则：最多下探六层嵌套文件夹，跟随目录符号链接，跳过隐藏文件夹（如 `.trash`）；通过符号链接可从两个根目录到达的技能只列出一次 | 完成于 2026-11-17（`13979cd030`）。**保持现有覆盖。** Codex 的规则能找到 Claude Code 能找到的每个技能；沿用这些规则，Codex 自身用户放在更深层的技能也能保留。 | — |
| 使用的 frontmatter 字段 | `name`、`description`、`when_to_use`、`arguments`、`argument-hint`、`allowed-tools`、`model`、`effort`、`context`、`agent`、`hooks`、`paths`、`disable-model-invocation`、`user-invocable`、`version`、`shell` | `disable-model-invocation`、`description`、`when_to_use` 和 `arguments`（见“完全兼容”）；`user-invocable`、`argument-hint`、`paths`、`allowed-tools`、`hooks`、`context: fork`（搭配 `agent`、`model` 和 `effort`）、内联运行技能的 `model` 和 `effort`、`shell` 和 `background`（见下文）；其余字段见“尚未实现” | 完成于 2026-11-17（`2471894159`）。**保持现有覆盖。** 剩余字段都列在“尚未实现”中，各有各的状态。 | **部分目标。** 支持需要改动调用方式、钩子或代理生命周期的字段。 |
| `disable-model-invocation: true` | 技能不会提供给模型 | 相同，除非技能的 `agents/openai.yaml` 中有显式的 `allow_implicit_invocation` 另作规定；`$<name>` 仍可运行它 | 完成于 2026-11-17（`2471894159`）。**保持现有覆盖。** 这一例外属于 Codex 自己为该技能提供的文件中的设置；Claude Code 技能没有这个文件，除非作者自行添加。 | — |
| 参数中的 shell 运算符和 glob | 丢弃 | 保留为普通词 | 完成于 2026-11-17（`0d118bdf09`）。**保持现有覆盖。** | **部分目标。** 经由获授权的 shell 调用路径，匹配文档所述的参数展开行为。 |
| 并非本机文件的技能（Codex 的云端技能和远程环境技能） | 有自己的类别：从 claude.ai 同步的技能，以及较新版本（2.1.331）中来自 MCP 服务器的技能（见“尚未实现”下的“来自 MCP 服务器的技能”） | 不会像 Claude Code 那样展开技能 | 完成于 2026-11-17（`0d118bdf09`）。**保持现有覆盖。** | **部分目标。** 通过受支持的远程执行器解析并展开技能。 |
| 内置命令与同名技能 | 技能会取代内置命令（但不取代其别名） | 内置命令优先 | 完成于 2026-11-17（`0d118bdf09`）。**保持现有覆盖。** | **完整目标。** 在 jjcn 命令注册表中应用 Claude 的命令优先级。 |
| `${CLAUDE_SESSION_ID}` | Claude Code 的会话 ID | Codex 线程的 ID | 完成于 2026-11-17（`0d118bdf09`）。**保持现有覆盖。** | **部分目标。** 为 jjcn 自有会话使用稳定的、兼容 Claude 的会话标识。 |
| 采用 Codex 自身插件格式的插件命令 | 不适用 | 这类插件在安装时会保留 Codex 根据其命令生成的技能；Claude Code 插件的命令永远不会被复制 | 完成于 2026-11-18（`c58a3409c6`）。**保持现有覆盖。** | **部分目标。** 通过 jjcn 插件加载器和命令注册表同时支持两种插件格式。 |
| 技能列表向模型展示的内容量 | 占上下文窗口的 1%（`SLASH_COMMAND_TOOL_CHAR_BUDGET`），每个条目的 `description` 和 `when_to_use` 截断到 1,536 个字符 | Codex 自有的技能列表预算 | 完成于 2026-11-17（`aac85b1fcf`）。**保持现有覆盖。** | **部分目标。** 针对受支持模型的上下文大小，采用兼容的预算。 |
| 随程序附带的技能 | Claude Code 内置的技能；较新版本新增了 `/code-review`（2.1.147，2.1.152 起支持 `--fix`；从 2.1.333 起，本地评审会遵循默认分支根目录下的 `REVIEW.md`，从 2.1.334 起还会遵循已提交改动所在目录及其各级上级目录中的 `REVIEW.md`）和 `/less-permission-prompts`（2.1.111） | Codex 自有的系统技能；不包含 Claude Code 的技能 | 已完成（上游 Codex）。**保持现有覆盖。** | **部分目标。** 在可维护的前提下，随程序提供等效的本地内置技能。 |
| 技能名称 | 在参考源码中，技能名称取文件夹名，frontmatter 中的 `name` 只是显示名称；文档则把 `name` 描述为用户输入的名称；较新版本会忽略长度超过 256 个字符的 `name`（2.1.292），也会忽略包含 `<`、`>`、不可见字符、改变文字方向的字符或类似空白字符的 `name`，并且若技能的文件夹名含有这些字符，就不会提供该技能（2.1.299） | frontmatter 的 `name`，没有 `name` 时取文件夹名。技能名与文件夹名不一致时，这里会以 `/<name>` 称呼它。名称超过 64 个字符会导致技能无法加载；不过不会检查这些字符 | 完成于 2026-11-17（`2471894159`）。**保持现有覆盖。** 文档没有列出它称为不可见或类似空白的字符，因此无法依据文档匹配这项检查。 | — |
| 模型自行调用的技能 | 模型会用技能名称和参数调用 `Skill` 工具，并按 `/<name> <args>` 的方式获得展开后的技能内容 | 行为相同。`Skill` 接受 `skill` 和 `args`，会拒绝启用了 `disable-model-invocation` 的技能以及不是本机文件的技能，并在结果中返回 `Launching skill: <name>` 和展开后的文本；而在 Claude Code 中，这段文本会作为单独的一条消息加入 | 完成于 2026-11-20（`f987126bd2`）。**保持现有覆盖。** | **部分目标。** 在受支持的会话模式和技能来源下，提供等效的调用能力。 |
| `Skill(<name>)` 权限规则 | 技能名称，或用 `<name>:*` 表示前缀；较新版本还会匹配技能的别名和显示名称，并且 `Skill(anthropic-skills:*)` 和 `Skill(claude-ai:*)` 只覆盖从 claude.ai 同步的技能（2.1.282、2.1.283） | 精确的本地名称，以及 `Skill(name *)` 或 `Skill(name:*)` 前缀。前缀会在命名空间边界处匹配。保留的云端前缀不匹配本地技能 | 完成于 2026-11-20（`f987126bd2`）。完成于 2026-11-22。**P0 部分完成。** 本地前缀匹配 | **部分目标。** 在技能元数据提供别名和显示名称时进行匹配，并在受支持的情况下区分同步技能。 |
| 技能文本中的 `${CLAUDE_EFFORT}`，以及通过 `Skill` 工具调用内置命令 | Claude Code 会在技能文本中填入当前 effort 级别（2.1.120），并通过 `Skill` 工具提供部分内置命令（2.1.108） | 模型提供 effort 时，被调用的技能会得到当前步骤生效的 effort。技能文本还会得到与钩子相同的项目目录。`Skill` 工具提供本地技能 | 完成于 2026-11-22。**P1 部分完成。** 技能文本展开 | **部分目标。** 在普通技能之外同时提供受支持的内置命令。 |
| 在提示符中退出 | 在提示符中单独输入 `exit`、`quit`、`:q`、`:q!`、`:wq`、`:wq!`、`/exit` 或 `/quit`（忽略两边的空格）即可退出；即使有轮次正在运行，也会直接退出，不会把输入发送或排队。有工作正在运行时，较新版本会先在 `Background work is running` 对话框中询问，列出正在运行的工作，并让用户选择停止工作并退出，或将会话移到后台 | TUI 中也会识别这些词。没有任务运行时立即退出。使用内嵌应用服务器（默认）时，其余情况会弹出对话框，列出退出时会停止的内容（正在进行的轮次、其他会话和子代理、侧边对话、后台终端），并提供“留下”或“退出并停止任务”两个选项；使用本地守护进程时，正在运行的轮次会看到 Codex 自己的菜单（取消该轮次、将其放到后台运行，或停止它并退出） | 完成于 2026-11-20（`3ff4bc95e1`）。**保持现有覆盖。** | — |
| 提示开头的多个技能（`/skill-a /skill-b <text>`） | 较新版本（2.1.199）会加载开头的每个技能，最多 5 个 | 第一个技能会展开，该行余下的内容（包括其余技能名）都作为它的参数 | 完成于 2026-11-17（`0d118bdf09`）。**留给 jjcn。** TUI 和请求路径都只接受一个开头技能；要支持多个，两处都需要改动 | **完整目标。** 匹配链式调用、展开和参数边界。 |
| 会话运行期间发生变化的技能 | 技能文件发生变化时会重新加载；较新版本只响应 `.md` 文件（2.1.144），并且不查看 `.trash`（2.1.314） | Codex 的应用服务器会在 `.md` 文件、文件夹或技能根目录发生变化时重新加载；其他文件，以及根目录下隐藏文件夹（`.trash`、`.pixi`）、`__pycache__` 或 `node_modules` 中的内容，都不计入。在 Linux 上，这些文件夹也不会被监视，因此这些目录不占用文件监视句柄；在 macOS 和 Windows 上，每个根目录由一次监视覆盖 | 完成于 2026-11-21。**保持现有覆盖。** 文件夹本身的变化仍计入，因为删除技能文件夹时可能只报告该文件夹的变化；在 macOS 和 Windows 上，系统会整体监视每个根目录，隐藏文件夹中的变更在到达时会被跳过 | **完整目标。** 匹配 Claude 的技能刷新时机和会话行为。 |
| 工作目录之下各目录中的 `.claude/skills` | 启动时不加载；首次读取或编辑该目录或其下某个文件时才会找到，查找范围覆盖到工作目录为止的每一层目录，除非 git 忽略了该目录；找到后会在本会话余下时间内保留。较新版本会把与其他技能重名的技能称为 `<dir>:<name>`（2.1.178），排除位于 `~/.claude/plugins` 和 `--plugin-dir` 插件中的技能（2.1.321、2.1.325）；开启 Bash 沙箱时，只从会话启动所在的目录加载（2.1.319） | 查找方式相同，项目被标记为不受信任时除外。技能会在一次工具调用操作该目录中的文件后被找到（这些文件会触发按需规则），`~/.claude/plugins` 中的技能会被排除；从下一次模型请求起，它们会被列为项目技能。与其他技能重名的技能，用相对于工作目录的目录名来命名（`apps/web:deploy`，完成于 2026-12-01）；TUI 的斜杠弹出菜单不显示这些技能（`$<name>` 和 `Skill` 工具能找到它们）；Codex 的沙箱不会改变它们的查找位置 | 完成于 2026-11-21。**留给 jjcn。** 剩余部分涉及沙箱以及 Claude Code 自身进程的插件目录 | — |
| `user-invocable: false` | 技能会从斜杠菜单中隐藏，也不会在输入 `/<name>` 时运行；模型仍然可以使用它；只有字面量 `true` 才会让带该字段的技能保持用户可调用 | TUI 中行为相同，它会从技能的 `SKILL.md` 读取该字段。技能不会出现在斜杠弹出菜单中，输入 `/<name>` 会得到未知命令。`$<name>` 仍可附加该技能；使用远程应用服务器时，TUI 无法读取其中的文件，因此每个技能都可由用户调用 | 完成于 2026-11-21。**留给 jjcn。** 远程应用服务器需要在协议的技能元数据中包含该标志 | **完整目标。** 在所有用户调用路径和客户端模式中应用该标志。 |
| `argument-hint` | 输入 `/<name> ` 后会在输入框中作为提示显示；被 YAML 解析为列表的值（`[topic: foo \| bar]`）会被转成文本。带有 `arguments` 的技能，在输入以空格结尾时，会显示仍需输入的参数名（`[environment] [tag]`） | 在 TUI 的斜杠弹出菜单中显示在技能名之后（`/deploy <environment>`），从技能的 `SKILL.md` 读取，列表或映射保持书写原样；输入 `/<name>` 和一个空格后，它会在输入框中灰显，同时像 Claude Code 那样显示 `arguments` 中仍需输入的参数名 | 完成于 2026-11-21；在输入框中显示的部分于 2026-12-01 完成。**保持现有覆盖。** | — |
| 技能 frontmatter 中的 `paths` | 技能不会出现在模型的列表、`Skill` 工具和 `/` 菜单中，直到其 glob 规则覆盖的某个文件被操作（路径相对于工作目录，按规则中的 `paths:` 解释）为止，之后在本会话余下时间内都会提供该技能 | 模型的列表、`Skill` 工具和 `$<name>` 也是如此，触发按需规则的文件也算作已被操作；TUI 的斜杠弹出菜单从一开始就列出该技能 | 完成于 2026-11-21。**留给 jjcn。** TUI 的斜杠弹出菜单需要会话的激活状态，而协议不携带该状态 | **完整目标。** 在发现、补全和调用环节一致地按路径应用激活规则。 |
| 技能 frontmatter 中的 `allowed-tools` | 它列出的工具和规则（可为字符串，按括号外的空格和逗号拆分；也可为列表）在调用该技能的那一轮中无需询问即可运行，无论通过 `/<name>` 还是 `Skill` 工具调用；`${CLAUDE_SKILL_DIR}` 和 `${CLAUDE_PROJECT_DIR}` 会被填入规则；deny 和 ask 规则仍然优先 | Claude 工具集同样会为通过 `$<name>` 附加的技能遵循这些授权。适配器会在 Bash 规则中填入 `${CLAUDE_SKILL_DIR}`，并把主工作目录作为 `${CLAUDE_PROJECT_DIR}` 填入。deny 和 ask 仍然优先 | 完成于 2026-11-21。完成于 2026-11-22。**P0 部分完成。** 项目目录展开使用与钩子相同的目录 | **部分目标。** 通过 jjcn 权限层，对兼容的原生工具应用作用域过滤。 |
| `context: fork`，以及 `agent`、`model` 和 `effort` | 技能文本（已填入参数）会成为类型为 `agent` 的子代理的提示词（未指定类型时为 `general-purpose`），并使用技能的 `model` 和 `effort`；子代理的回答会以 `Skill "<name>" completed (forked execution).` 返回，即使用户输入的是 `/<name>` 也是如此；该技能的 `allowed-tools` 会在子代理中生效 | 通过 `Skill` 工具实现相同行为，并委托给 `Agent` 工具（因此仅在 Codex 的多代理工具开启时可用）；`model` 会通过 `ccn-config.toml` 的 `[hooks.models]` 映射为 Codex 模型，没有匹配条目时省略该字段。用户通过 `/<name>` 或 `$<name>` 调用的技能仍会内联运行，而分叉出的技能不会把 `allowed-tools` 授予子代理。子代理是否在后台运行，见下文 `background` | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 使用受支持的代理和模型设置，对齐调用生命周期和后台行为。 |
| `skillOverrides`、`disableSkillShellExecution`、`disableBundledSkills` 和 `CLAUDE_CODE_DISABLE_BUNDLED_SKILLS`（较新版本） | 已应用 | `skillOverrides` 会在加载技能时应用：`"off"` 禁用技能，`"user-invocable-only"` 禁止模型调用技能，`"name-only"` 只列出技能而不显示描述；插件的技能不受影响。`disableSkillShellExecution` 会用 `[shell command execution disabled by policy]` 替换技能中的每条 shell 命令（Codex 没有内置技能或托管技能，Claude Code 对这类技能不做处理）；Codex 没有可供 `disableBundledSkills` 和 `CLAUDE_CODE_DISABLE_BUNDLED_SKILLS` 关闭的 Claude Code 内置技能 | 完成于 2026-12-01（`"name-only"` 取自文档摘要）。 | `disableSkillShellExecution` 于 2026-12-15 完成。 |
| 跨越上下文压缩的技能 | 已调用技能的文本会被放回，最近调用的排在前面，每段截断到前 5,000 个 token，总计 25,000 个 token；较新版本会告诉模型哪些技能被截断，以便模型重新加载它们（2.1.347） | Codex 自有的压缩机制不了解技能 | **留给 jjcn。** | 完成于 2026-12-10。模型通过 `Skill` 工具调用的技能，会保留为调用它的那次调用，并用一段引用代替技能文本：`SKILL "<name>" was invoked here`，其中说明其指令仍然约束它所覆盖的工作，以及 `Skill` 工具会再次读取它。后续工作需要该技能时，模型会重新调用它并拿到完整文本；放回的文本在技能超过 5,000 个 token 时会被截断，在后续工作用不到该技能时则会填满新窗口。若一次折叠纳入了技能文本，也会用同样的方式标出该技能（[折叠历史](context-folding.md)）。参见[技能](../skills.md#when-the-context-is-compacted-or-folded)。 |
| 技能 frontmatter 中的 `disallowed-tools` | 较新版本（2.1.152）会在技能处于活动状态时移除这些工具 | 对它所列工具的调用会被拒绝，并返回包含该技能 `disallowed-tools` 的消息，直到用户的下一条消息为止；模型调用该技能时也是如此。该工具仍会保留在向模型提供的工具列表中，以便请求保持其缓存前缀（[提示缓存](prompt-cache.md)） | 完成于 2026-12-01 | — |
| 技能 frontmatter 中的 `hooks` 及钩子上的 `once` | 在技能通过 `/<name>` 或 `Skill` 工具被调用时注册，并在本会话余下时间内保留；`context: fork` 技能不注册任何钩子，预加载到子代理中的技能也不注册。`once: true` 会在处理程序首次成功运行后将其移除；运行失败或触发拦截时则会保留。钩子会把技能所在文件夹视为 `CLAUDE_PLUGIN_ROOT`，并与设置文件中同一钩子的副本一起运行。较新版本（2.1.304）允许同一来源（项目、用户、各插件）的技能在一个会话中最多注册 1,024 个钩子，这些钩子的匹配器总长度最多为 16,384 个字符；超过任一上限的技能不会注册它的任何钩子。项目技能的钩子会等待工作区被信任 | 不运行。最接近的是设置文件中的钩子，它们会在整个会话中运行 | **留给 jjcn。** | 完成于 2026-12-15。对 `/<name>`、`$<name>` 和 `Skill` 工具也是如此；这些钩子在设置文件的钩子之后运行，并且在再次读取设置文件后仍然保留。项目技能的钩子会像项目设置文件中的钩子一样，等待 Codex 信任该项目。通过 `/<name>` 输入、在对话中运行的 `context: fork` 技能会注册其钩子。再次调用某个技能时，会替换它先前注册的钩子。这些钩子不会列在 Codex 的钩子中。参见[技能](../skills.md#frontmatter-fields)。 |
| Shell 注入（```` ```! ```` 代码块和内联 ``!`command` ``） | 技能被调用时，每条命令都会经过 `Bash` 的权限检查（技能的 `allowed-tools` 会被放行，且无需询问任何人）并运行，其输出会替换该命令，输出不会再被进一步扫描；被拒绝、需要审批或执行失败的命令会使技能停止，并给出 `Shell command failed for pattern "..."` 或 `Shell command permission check failed for pattern "..."`；在自动模式下，需要审批的命令会留给 Claude 先运行（较新版本，2.1.326）；这些命令会并行运行 | 通过 `Skill` 工具或 `/<name>` 调用的技能也是如此。每条命令都是在会话的沙箱和审批策略下的一次 `Bash` 调用，且不运行 `PreToolUse` 钩子；凡是要询问的操作都会被拒绝，包括在沙箱外重试。通过 `/<name>` 调用时被停止的技能会将其消息显示为警告，模型也不会被询问。自动模式即 Codex 的“Approve for me”（`approvals_reviewer = "auto_review"`）。命令会逐条运行；到达时限仍在运行的命令，按 `Bash` 在此处的处理方式处理。通过 `$<name>` 附加的技能会原样保留其命令 | **留给 jjcn。** | 完成于 2026-12-15 |
| 内联运行技能的 `model` 和 `effort`、`shell`、`background`（较新版本，2.1.218） | 以 `/<name>` 调用技能时，`model` 在该轮次内生效；Claude 调用该技能时，会话会沿用当前模型。`effort` 在该轮余下时间内生效。开启 PowerShell 工具时，`shell: powershell` 会通过 PowerShell 工具运行命令，否则使用 `bash`。`context: fork` 技能会在后台运行，除非设置了 `background: false`；但在 VS Code 聊天面板中、使用 `-p` 时、在 Agent SDK 中、设置 `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` 时、同一技能的上一次调用仍在运行时，以及对于计划任务，仍会等待 | `model` 会通过 `ccn-config.toml` 的 `[hooks.models]` 映射为 Codex 模型，没有匹配条目时省略该字段；`effort` 按子代理的方式映射（`max` 为 `xhigh`）。无论 `step_model_switching` 是否开启，两者都会像轮次设置更新那样改变正在运行的轮次。命令始终通过 `Bash` 运行，因为 Codex 没有 PowerShell 工具。分叉出的技能会在 `jjcn exec` 中、在为程序启动的应用服务器中、在 VS Code 客户端中，以及设置 `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` 时等待；在后台运行时，`Skill` 调用会返回 `Agent` 工具关于代理已启动的通知 | **留给 jjcn。** | 完成于 2026-12-15 |
| 返回较早的提示词 | 检查点会把文件和对话恢复到较早的提示词处 | 在输入为空时按两次 Esc 可选择一个提示词。如果被撤销的轮次改动了文件，TUI 会询问是恢复代码、恢复对话，还是两者都恢复。只有在本地工作区中通过 `Write`、`Edit` 和 `apply_patch` 所做的编辑会被恢复，且仅限不超过 10 MiB 的文本文件；前提是 `[harness]` 下的 `file_checkpoints` 处于开启状态（见[回退](rewind.md)） | **留给 jjcn。** | 完成于 2026-11-20（`39f6a93cc3`）。 |

若要向 Codex 完全隐藏某个 Claude Code 技能（例如只在 Claude Code 中才有意义的技能，或与某个 Codex 技能重复的技能），可在 `config.toml` 中将其禁用：

```toml
[[skills.config]]
name = "<SKILL_NAME>"
enabled = false
```

### 钩子

Codex 的钩子引擎采用与 Claude Code 的 `hooks` 键相同的结构，因此设置文件中的钩子可以按原样运行。不同之处如下：

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `CLAUDE_CODE_ENTRYPOINT` | 由启动它的方式设置（`cli`、`claude-vscode`、`sdk-ts` 等），没有启动方式时为 `sdk-cli` | TUI 中为 `cli`，`jjcn exec` 下为 `sdk-cli`（与 `claude -p` 相同），IDE 中为 `claude-vscode`；模型启动的子代理继承其所在进程的值（已于 2026-12-01 完成）；其他会话（评审、压缩、MCP 和自定义客户端）不设置任何值 | 完成于 2026-11-17（`df06fbae01`）。**保持现有覆盖。** 其余会话没有可命名的 Claude Code 对应会话。 | — |
| 输入中的 `session_id` | Claude Code 的会话 id | Codex 的线程 id | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **部分目标。** 为归 jjcn 管理的会话使用稳定的、兼容 Claude 的会话标识。 |
| 工具名称 | Claude Code 的工具 | 使用相同的名称，并沿用 Claude Code 的输入和 `tool_response`（见“完全兼容”）；Codex 自身 `hooks.json` 中匹配 `exec_command` 或 `apply_patch` 的钩子不会对这些工具运行。匹配器中的 `Task` 也会匹配 `Agent`。`Write`、`Edit` 或 `NotebookEdit` 调用的 `PermissionRequest` 会携带该工具的名称和输入 | 完成于 2026-11-17（`c14ae9210a`）。**保持现有覆盖。** | **部分目标。** 在 jjcn 分发器中，为受支持的原生钩子名和 Claude 钩子名保持并行路由。 |
| `Notification` | 用于权限提示（`permission_prompt`）、空闲提示（`idle_prompt`，在回复后约 60 秒，且用户此后未输入、也没有后台代理仍在运行时发送）、`auth_success`、MCP 征询（`elicitation_dialog`、`elicitation_complete`、`elicitation_response`；较新版本还有 `elicitation_url_dialog`）、较新版本的 `agent_needs_input`（后台会话开始等待用户输入）以及其他通知；在桌面通知之前会等待该通知 | 当 Codex 请求用户做出以下操作时发送：批准某条命令（`permission_prompt`，消息为 `Codex needs your permission to use Bash`）、批准某个补丁（`... to use apply_patch`）或批准更多权限（`... to use request_permissions`），以及一次 MCP 征询（`elicitation_dialog`，URL 场景为 `elicitation_url_dialog`）。当征询的答案返回服务器时会发送 `elicitation_response`（已于 2026-12-01 完成）。子代理的提示，以及它的 `request_user_input`（已于 2026-12-01 完成），则改发 `agent_needs_input`，并以该代理的昵称（或角色）作为 `title`。`idle_prompt`（消息为 `Codex is waiting for your input`）会在未被打断的一轮结束 60 秒后，在 TUI 和 IDE 中发送，除非已有另一轮开始，或仍有子代理在运行；仅输入而不发送不会推迟它，因为 Codex 只能看到已发送的内容。不等待该通知 | 完成于 2026-11-21。**留给 jjcn。** `idle_prompt` 和其他通知需要 TUI 和核心所不具备的计时器与事件。 | **部分目标。** 增加受支持的通知事件以及与之匹配的载荷。 |
| `Notification`、`PostToolUseFailure`、`StopFailure`：处理程序类型 | `Notification` 和 `StopFailure` 支持命令、HTTP 和 MCP 工具处理程序。`PostToolUseFailure` 还支持 prompt 和 agent 处理程序 | 从 Claude 设置中加载的钩子也会运行这些相同的类型。HTTP 钩子使用配置的 URL 和请求头策略。这些处理程序不会出现在 `/hooks` 列表中 | 完成于 2026-11-22。**P1 部分完成。** 基于设置的分发。 | **部分目标。** 在钩子 UI 中列出这些处理程序，并在其他受支持的来源中应用相同的分发逻辑。 |
| `PostToolUseFailure`、`PermissionDenied`、`TaskCreated`、`TaskCompleted` 和 `TeammateIdle` 的 `prompt` 与 `agent` 处理程序 | 结合各事件对应的上下文运行 | `PostToolUseFailure` 使用现有的判定器，并将其理由与工具错误一起提供给模型 | 完成于 2026-11-22。**P0 部分完成。** `PostToolUseFailure`。 | **部分目标。** 按各事件文档中所述的上下文分发其余四个事件。 |
| `PostCompact` 的 `compact_summary`、`SessionStart` 的 `agent_type`；`PermissionRequest` 的 `permission_suggestions` 所建议的内容；较新版本中的 `effort.level`（2.1.133，钩子环境中带有 `$CLAUDE_EFFORT`）、`PostToolUse` 和 `PostToolUseFailure` 的 `duration_ms`（2.1.119）、`Stop` 和 `SubagentStop` 的 `background_tasks` 与 `session_crons`（2.1.145）、恢复会话时 `SessionStart` 的陈旧程度与重新缓存成本（2.1.251）、工具、权限和 `Stop` 钩子中的 `model` 与 `context_window.context_window_size`（2.1.345），以及 MCP 工具的 `PreToolUse`、`PermissionRequest`、`PostToolUse`、`PostToolUseFailure` 和 `PermissionDenied` 中的 `mcp_server`（服务器的 `name` 和 `source`，自 2.1.337 起还有 `built_in`）（2.1.274） | 存在于输入中 | 本地 responses 压缩会把其生成的纯文本 `compact_summary` 提供给本地 Claude 钩子。Codex 会发送空的 `permission_suggestions` 数组；不会发送 `mcp_server` | 完成于 2026-11-22。**P0 部分完成。** 添加了可用的本地压缩摘要。 | **部分目标。** 增加受支持的代理与模型元数据、执行耗时、后台任务与调度状态、工具调用的 MCP 服务器，以及权限建议。 |
| `PostToolUseFailure` | 工具调用失败时发送 | 相同，但 `error` 设为出错的具体原因；`is_interrupt` 始终为 `false`，因为被取消的调用不会运行钩子。对于失败的 shell 命令，Codex 自身的 `PostToolUse` 钩子仍会运行 | 完成于 2026-11-17（`df06fbae01`）。**保持现有覆盖。** 在 Codex 中，被取消的调用不会运行钩子，因此 `is_interrupt` 没有其他可报告的内容。 | **完整目标。** 通过工具生命周期报告中断及其他已定义的失败。 |
| `StopFailure` | 当一轮因 API 错误结束时发送，`error` 为 `rate_limit`、`billing_error`、`authentication_failed`、`invalid_request`、`server_error`、`max_output_tokens`、`unknown` 之一（较新版本有更多种类），并带有 `last_assistant_message` | 当一轮以错误而非回答结束时发送，`error` 为 `rate_limit`、`billing_error`、`authentication_failed`、`invalid_request`、`server_error`、`unknown` 之一，`error_details` 为 Codex 显示的消息，并带有 `last_assistant_message`；找不到模型属于 `invalid_request` | 完成于 2026-11-17（`df06fbae01`）。**保持现有覆盖。** 在 Codex 中，输出 token 用完不会导致一轮因错误结束，因此没有 `max_output_tokens` 可报告。 | — |
| `if`，当工具输入中没有可与规则内容匹配的部分时 | 钩子不运行：只有 `Bash`、`Read`、`Edit`、`Write`、`Glob` 和 `Grep` 以及形态与它们一致的输入才进行内容匹配 | 钩子会运行并自行判断，以免守卫类钩子悄悄停止触发 | 完成于 2026-11-19（`358f5dc8ca`）。**保持现有覆盖。** | **部分目标。** 在分发器拥有结构化文件数据时，对原生编辑输入应用钩子条件。 |
| `type: "prompt"` 和 `type: "agent"`：使用哪个模型 | 处理程序的 `model`，或一个小型、快速的 Claude 模型；较新版本（2.1.330）接受在 `prompt` 钩子的 `model` 中使用别名 `haiku` 和 `sonnet`，并在该模型不可用时回退到会话模型（2.1.300） | 处理程序的 `model` 指定的是 Claude 模型，Codex 无法运行它。`ccn-config.toml` 的 `[hooks.models]` 指定由哪个 Codex 模型代为判定：使用与该名称完全对应的条目，否则使用其名称包含在该模型名称中的最长条目（`haiku` 覆盖 `claude-haiku-4-5`），名称比较不区分大小写。没有 `model` 的处理程序使用 `default` 条目。若没有任何条目匹配，则忽略 `model`，由会话自身的模型进行判定；当该条目的模型无法使用（其请求失败，或它没有给出回答）时，也会由会话自身的模型判定一次。别名也按同样的方式查找，因此 `haiku` 和 `sonnet` 这两个条目可为其所用 | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 通过已配置的提供商解析钩子模型别名。 |
| `type: "prompt"`：请求 | 一次请求，关闭思考，回答需符合 JSON schema；不运行任何工具 | 一次不带工具的请求，回答需符合 JSON schema；模型支持该级别时使用低推理强度，否则使用其默认值 | 完成于 2026-11-20（`d7bc2a1b13`）。**保持现有覆盖。** | **部分目标。** 使用受支持的模型控制项，匹配判定请求与结果的结构。 |
| 对话内容，供 `Stop` 或 `SubagentStop` 的 `prompt` 处理程序使用 | 放在提示词之前，包含模型发起和收到的工具调用与结果 | 作为会话的用户消息和助手消息放在提示词之前，每次工具调用及其结果都写成文本（`<tool_call name="...">` 和 `<tool_result>`），因为判定器的请求不提供工具；推理内容和指令会被省略。`agent` 钩子则改为读取对话记录 | **留给 jjcn。** | 完成于 2026-12-15。 |
| `transcript_path` | Claude Code 自身的对话记录，位于 `~/.claude/projects/<project>/<session id>.jsonl`，会话结束后保留 | 采用 Claude Code 格式的对话记录（每行一条记录：提示词、回复的文本和思考内容、`tool_use` 与 `tool_result` 块、以 `compact_boundary` 和摘要表示的压缩），位于 `$CODEX_HOME/claude-transcripts/<thread id>.jsonl`；每次钩子运行前都会根据 Codex 的 rollout 更新到最新状态，并在会话结束时删除。它记录实际发生的内容，但历史记录中的折叠（见 `docs/context-folding.md`）不在其中。子代理的对话记录是它自己的文件，带有 `isSidechain` 及其 `agentId`，并且是 `SubagentStop` 的 `agent_transcript_path`。工具结果不携带 `toolUseResult`，也不携带 `is_error`，因为 rollout 不保留调用是否失败的信息；压缩记录不携带 `compactMetadata` | **留给 jjcn。** | 完成于 2026-12-15。 |
| `type: "agent"`：验证器 | 运行自己的循环，使用会话的工具（子代理、Plan 模式或提问时没有工具），关闭思考，处于从不询问的权限模式，未被任何规则允许的调用都会被拒绝。其提示词会指明对话记录文件 | 一个具有只读权限、不请求任何审批的子会话。它的每一步都携带 Codex 的完整工具定义，而且启动需要一点时间，因此相比每次工具调用都会触发的事件，它更适合每轮运行一次的 `Stop`。其内部不运行任何 `prompt` 或 `agent` 钩子 | 完成于 2026-11-19（`57b49d1405`）。**保持现有覆盖。** | **部分目标。** 为验证器代理提供各自的生命周期和与之匹配的工具集，同时保留只读策略。 |
| `type: "agent"`：限制 | 50 轮 | 在未得到回答的情况下启动 50 次工具调用，达到后将其结束且不阻塞；一轮中同时发起多个调用时，在这里会计入更多次 | 完成于 2026-11-20（`d7bc2a1b13`）。**保持现有覆盖。** | **部分目标。** 匹配受支持的验证器轮次限制以及已定义的超时结果。 |
| `type: "http"`：网络路径 | 启用沙箱时经过 Claude Code 的沙箱网络代理，位于公司代理之后时同样如此（2.1.339） | 直接由 Codex 发出，不经过 Codex 的沙箱网络代理 | 完成于 2026-11-19（`57b49d1405`）。**保持现有覆盖。** | **部分目标。** 通过当前生效的网络策略应用受支持的 HTTP 钩子路由。 |
| 反复拦截的 `Stop` 钩子 | 较新版本在钩子连续 8 次让该轮继续后，会覆盖下一次拦截，每次工具调用后重新计数（`CLAUDE_CODE_STOP_HOOK_BLOCK_CAP`）；参考源码没有此限制 | 它可以连续 8 次阻止同一轮结束；下一次拦截不会被采纳，并会给出警告说明这一点。该次数是固定的 | 完成于 2026-11-19（`d3e0b4a47f`）。**保持现有覆盖。** | **完整目标。** 匹配重复 Stop 钩子的行为及可配置的限制。 |
| 退出码 2 | 含义由具体事件决定：对于 `PreToolUse`、`UserPromptSubmit`、`Stop` 和 `SubagentStop`，无论 stderr 内容是什么都会拦截，stderr 为空时以 `No stderr output` 作为原因；对于 `PermissionRequest`，该退出码不被采纳，审批流程继续（拒绝是一个 `deny` 决定）；对于 `PostToolUse` 和 `PostToolUseFailure`，工具已经运行，stderr 会提供给模型；对于 `SessionStart`、`Notification`、`StopFailure`、`SessionEnd` 等事件，stderr 只会显示出来 | 这些事件的处理相同，区别在于：`Stop` 或 `SubagentStop` 钩子只有在向 stderr 写入原因时才会拦截。对于 `PermissionRequest`，该钩子会显示为失败，并注明退出码 2 在该事件中不构成拒绝 | 完成于 2026-11-21。**保持现有覆盖。** 剩下的部分会改变一轮如何继续，这属于 jjcn 的范围。 | **完整目标。** 通过 jjcn 的钩子与审批生命周期，按事件应用退出码 2。 |
| `PermissionRequest` 拒绝时的 `interrupt` | 停止 Claude：该轮立即结束，就像用户中断它一样，仍在运行的工具调用会被取消 | 该调用被拒绝；该轮在当前步骤的其他工具调用完成后结束，模型在下一轮会读到 `PermissionRequest:<tool> hook stopped continuation: <message>` | 完成于 2026-12-15。 | — |
| `PostToolUse`：`Bash` 或 MCP 工具之外其他工具的 `updatedToolOutput` | 该值必须符合工具的输出结构，并会按照工具展示自身结果的方式展示给 Claude；不符合结构的值可能使 Claude 仍得到原始输出 | 字符串或内容块按原样读取；其他值会以其 JSON 形式交给模型 | 完成于 2026-12-15。 | — |
| `type: "prompt"`：`PreToolUse` 和 `PostToolUse` 之外的事件中条件未满足时 | 取决于事件：`Stop` 和 `SubagentStop` 会把原因反馈回去，除非回答还设置了 `impossible: true`；`UserPromptSubmit` 会发出警告并结束该轮；`PostToolUseFailure` 会把原因作为工具错误返回 | 拦截方式与命令的退出码 2 在该事件中的处理相同；不会读取 `impossible` | 完成于 2026-11-19（`57b49d1405`）。 | **完整目标。** 按事件应用 `prompt` 判定与权限行为。 |
| `PermissionRequest` 的 `type: "agent"` | 不运行；`prompt` 处理程序会运行，且条件未满足不会产生效果 | 会运行，且条件未满足不会产生效果，与 `prompt` 处理程序相同，因为退出码 2 不会拒绝权限请求 | 完成于 2026-11-19（`57b49d1405`）；无效果的处理于 2026-11-21 完成。**保持现有覆盖。** | **完整目标。** 让受支持的 agent 判定参与 `PermissionRequest`。 |
| `disableAllHooks` | 取设置文件合并后的值，后加载文件中的 `false` 会撤销先前文件中的 `true`；托管设置中的钩子保持开启，除非这些设置将其关闭 | 三个文件中任意一个为 `true`，就会关闭所有钩子 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **完整目标。** 按照 Claude 的作用域优先级应用 `disableAllHooks`。 |
| 作为正则表达式的 `matcher` | JavaScript 的语法 | Rust 的 `regex` 语法：不支持环视和反向引用 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **完整目标。** 在有界匹配范围内支持 Claude 钩子匹配器使用的正则表达式特性。 |
| `SessionEnd` | `reason` 为 `clear`、`resume`、`logout`、`prompt_input_exit` 或 `other`；钩子获得 1.5 秒时间（`CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS`） | `reason` 始终为 `other`；命令处理程序获得 1 秒，或其 `timeout` 最长 3 秒 | 完成于 2026-11-17（`80c1279420`）。**留给 jjcn。** 这些原因需要 TUI 和核心说明会话为何结束。 | **完整目标。** 在各退出路径上匹配 `SessionEnd` 的原因与超时处理。 |
| 输入中的 `model` 和 `turn_id` | `SessionStart` 提供 `model`；不提供 `turn_id` | 大多数事件都提供 `model`，而属于某轮的事件还提供 `turn_id`，即 Codex 轮次的 id | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** 这些字段比 Claude Code 提供的更多；不读取它们的钩子不会受到影响。 | — |
| Claude Code 沙箱中的命令处理程序 | 启用沙箱时在网络关闭、文件系统开放的状态下运行 | 在 Codex 的沙箱之外运行 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **部分目标。** 通过 jjcn 受支持的沙箱和审批路径运行钩子。 |
| `PreCompact` 钩子打印的内容 | 会添加到生成摘要的指令中，每个钩子的文本在 10,000 个字符处截断，并带有标记 | 在 Codex 自行生成摘要时行为相同；由模型提供商执行的压缩（远程压缩）没有可添加这些内容的指令 | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 将钩子输出传入接受指令的压缩流程。 |
| `CLAUDE_ENV_FILE` | 对于 `SessionStart`、`Setup`、`CwdChanged` 和 `FileChanged`，提供一个文件，其文本会在之后每条命令执行前运行 | 用于 `SessionStart` 和 `CwdChanged`；文件中的赋值（`NAME=value`、`export NAME=value`，以及 `export -p` 打印出的 `declare -x NAME=value` 形式）会加入会话后续命令（`Bash`）的环境中。值的读取方式与 shell 相同，引号和 `~` 也包括在内；`$NAME` 和 `${NAME}` 从命令的环境中取值，因此 `export PATH="$PATH:./node_modules/.bin"` 会追加到该命令的 `PATH`；含有其他任何 shell 代码（其他命令、命令替换、`${NAME:-...}`）的行会被跳过 | 完成于 2026-11-21。**留给 jjcn。** Codex 没有 `Setup` 或 `FileChanged` 事件可用于传递该文件。 | **完整目标。** 支持文档中所述的按事件处理环境文件的行为。 |
| 输入中的 `permission_suggestions` 和 `custom_instructions` | `PermissionRequest` 中 Claude Code 建议的规则更新；`PreCompact` 中随 `/compact` 给出的指令 | 这两个字段都会提供，但前者始终为空列表，后者始终为 `null`，因为 Codex 两者都没有 | 完成于 2026-11-20（`f987126bd2`）。**保持现有覆盖。** | **完整目标。** 从审批请求中暴露真实的权限建议和可用的自定义指令。 |
| `CwdChanged` | 当主对话中的 shell 命令更改工作目录时运行，并带有 `old_cwd` 和 `new_cwd`；没有匹配器。它的钩子可以写入 `CLAUDE_ENV_FILE`，其中的变量会传递到后续命令，直到下一次变更将其清除；`watchPaths` 设置 `FileChanged` 监视的内容 | 当 `Bash` 更改下一次调用起始的目录时行为相同。`watchPaths` 和 `systemMessage` 会被忽略 | 完成于 2026-12-01 | **部分目标。** `FileChanged` 和 `watchPaths`。 |
| `CLAUDE_CODE_SIMPLE` | 不运行任何钩子 | Claude Code 设置文件或插件中的钩子都不运行；Codex 自身的钩子（`config.toml`、`hooks.json`）仍会运行 | 完成于 2026-12-01 | — |
| `command`、`http` 和 `mcp_tool` 处理程序上的 `onFailure` | 较新版本：`"block"` 会让失败、超时或无法启动的处理程序阻止该操作，`"continue"` 则让它继续执行（`command` 和 `http` 自 2.1.295 起，`mcp_tool` 自 2.1.328 起） | 相同：设置为 `"block"` 时，无法启动、超时、失败（HTTP 错误、MCP 失败）、以 0 或 2 之外的退出码退出，或打印无法解析的 JSON 的处理程序，都会按退出码 2 处理（对 `PermissionRequest` 即拒绝）；不适用于 `Stop`、`SubagentStop` 或在后台运行的处理程序。MCP 工具在 `PreToolUse` 和 `UserPromptSubmit` 上的非空回答不计为失败 | 完成于 2026-12-01 | — |
| `Interrupt` | 较新版本（2.1.335）：当中断结束主对话的一轮时运行（`Esc`、停止请求、导致该轮结束的拒绝、回退），在 Claude Code 退出过程中不运行。输入包含 `source`（`user`、`session`、`system`；也是 `matcher` 匹配的对象）、`reason`（`stop`、`permission_denied`、`rewind`、`other`）以及可选的 `via`（`terminal`、`client`）。除 `terminalSequence` 外，输出和退出码都会被忽略；`async` 和 `asyncRewake` 会被忽略；不运行 `prompt` 或 `agent` 处理程序；默认 30 秒 | Codex 自身的同名事件：在主线程的一轮被中断时运行，从不在子代理中运行。输入不包含 `source`、`reason` 和 `via`（包含 `turn_id` 和 `model`），也不会应用 `matcher`，因此每个处理程序都会运行。输出中的 `systemMessage` 会作为警告显示。命令处理程序获得 1 秒，或其 `timeout` 最长 3 秒 | 已完成（上游 Codex）。**留给 jjcn。** | **完整目标。** 让 `Interrupt` 获得 Claude Code 的输入字段、`source` 匹配器和 30 秒超时，并在 Claude Code 结束一轮的所有方式下运行它。 |
| `asyncRewake` | 命令处理程序在后台运行，受其 `timeout` 限制；当它以退出码 2 退出时，其 stderr（stderr 为空时为 stdout）会作为系统提醒到达模型，并唤醒空闲会话；较新版本在连续唤醒 8 次后会停止唤醒，该次数由 `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` 设置（2.1.333）。在 `Interrupt` 上会被忽略 | 除 `SessionEnd` 外的每个事件都相同；在 `SessionEnd` 下，处理程序像普通处理程序一样运行。该提醒会写明钩子的事件和工具（`PostToolUse:Write hook blocking error from command "<COMMAND>": <OUTPUT>`），而 Claude Code 对每个事件都写 `Stop`。子代理、处于 Plan 模式的会话、用户刚刚中断的会话，以及关闭了唤醒的会话（[long-running-work.md](long-running-work.md)）会在它们的下一轮读取该提醒 | 完成于 2026-12-15 | — |
| 作为命令处理程序输出第一行的 `{"async": true}` | 钩子从该处起在后台继续运行，没有时间限制；事件会像钩子没有输出任何内容就结束那样继续，而钩子之后打印的 JSON 输出中的 `systemMessage` 和 `additionalContext` 会到达模型 | Claude Code 的设置文件和插件中的命令处理程序也同样如此，而且对除 `SessionEnd` 外的每个事件都生效；Codex 自身 `hooks.json` 中的钩子不会打印这一行。在后台运行、退出码不为 0 的钩子会显示为失败的钩子 | 完成于 2026-12-15 | — |

`prompt` 或 `agent` 钩子可能会对每次工具调用运行，因此至少要在 `[hooks.models]` 中把 `default` 和 `haiku` 映射到一个小型 Codex 模型。

### Claude 工具集

提供给模型的是 Claude Code 自己的工具，因此 Claude Code 配置中的 钩子 匹配器和工具名可以一一对应。这一点没有对应的设置项。

这些工具所代表的 Codex 工具不会提供给模型，调用其中任何一个都会返回 `unsupported call: <name>`：`exec_command`、`apply_patch`、`update_plan`、`view_image`、`request_user_input`、`spawn_agent`、`list_mcp_resources`、`read_mcp_resource` 以及独立网页搜索；如果提供了 `SendMessage`，还会包括 `send_input` 和 `resume_agent`，或 v2 的 `followup_task`。

每个 Claude 工具都使用 Claude Code 的参数和描述，将工作交给它所替代的 Codex 工具，再把 Claude Code 的结果文本交给模型。审批提示与策略、沙箱、命令规则、事件、TUI 以及本轮的 diff 仍由 Codex 负责。

每个工具的组成如下：

| Claude 工具 | 替代 | 委托给 Codex | 由该层补充 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- | --- |
| `Bash` | `exec_command` | 负责运行命令（带超时的一次性执行；`run_in_background` 作为留在后台运行的进程；`interactive` 作为终端中的进程），以及 shell、审批、沙箱、命令规则和事件；由 `apply_patch` heredoc 构成的命令会作为补丁应用 | 参数（`command`、以毫秒计的 `timeout`，默认 2 分钟、最多 10 分钟；`description`；`run_in_background`；`dangerouslyDisableSandbox`，以 `sandbox_permissions: "require_escalated"` 发送，描述作为理由；Codex 的 `interactive`、`prefix_rule` 和 `additional_permissions` 见下一张表）；结果文本：输出经裁剪并截断到模型的限制，失败命令的 `Exit code N` 及其输出，以及 `(Bash completed with no output)`；`cd` 留下的工作目录沿用到下一条命令 | 完成于 2026-11-17（`c14ae9210a`）；工作目录完成于 2026-11-20（`897f7f4914`）；`exec_command` 的参数、Windows 指引以及 Guardian 的审查完成于 2026-12-07。**保持现有覆盖。** | **部分目标。** 通过 jjcn 执行器覆盖任务句柄、通知与超时生命周期。 |
| `Read` | `view_image` | 在当前轮次沙箱下通过执行器文件系统读取；把图片（`png`、`jpg`、`jpeg`、`gif`、`webp`）交给 `view_image` | 参数（`file_path`、`offset`、`limit`、`pages`、`allow_large`；图片的 `detail`，见下一张表）；从 1 开始的 `N<TAB>line` 编号；未指定 `limit` 时 256 KB 的限制；25,000 token 的限制；拒绝二进制文件和目录；空文件与短文件提醒；“文件不存在”消息；逐个单元格处理 notebook；逐页处理 PDF，使用 poppler 的 `pdftoppm` 和 `pdftotext` | 完成于 2026-11-17（`c14ae9210a`）；notebook 和 PDF 完成于 2026-11-20（`897f7f4914`）；环境与 `detail` 完成于 2026-12-07。**保持现有覆盖。** | **部分目标。** 覆盖当前启用的提供商所支持的其余文件格式与大小行为。 |
| `Write` | `apply_patch` | 以补丁形式写入，使文件得到内容的精确字节；审批、沙箱、补丁事件、本轮的 diff 和回退由 Codex 负责 | 参数（`file_path`、`content`）；已有文件须先读取且此后未被改动的规则；各类消息 | 完成于 2026-11-17（`c14ae9210a`）；环境与 Guardian 的审查完成于 2026-12-07。**保持现有覆盖。** | **完整目标。** 通过 jjcn 的文件与审批流水线匹配直接写入的结果与编码行为。 |
| `Edit` | `apply_patch` | 像 `Write` 那样写入，并保留文件原有的行尾符 | 参数（`file_path`、`old_string`、`new_string`、`replace_all`）；精确匹配（找不到时拒绝，或在未指定 `replace_all` 且找到多处时拒绝）；先读规则；各类消息 | 完成于 2026-11-17（`c14ae9210a`）；环境与 Guardian 的审查完成于 2026-12-07。**保持现有覆盖。** | **完整目标。** 通过 jjcn 的文件流水线匹配文件编辑的输出与补丁语义。 |
| `Glob` | 无（随 `Bash` 提供） | 列出并排序，方式是经 `exec_command` 运行 `rg --files --glob <pattern> --sort=modified --no-ignore --hidden`（沙箱、审批、命令规则、事件）；目录检查通过执行器文件系统完成 | 参数（`pattern`、`path`）；将绝对模式的目录部分和其余部分拆分；前 100 个文件和截断说明；缩短工作目录内的路径；`No files found`；“目录不存在”和“不是目录”消息 | 完成于 2026-11-18（`092e61dcc8`）；环境完成于 2026-12-07。**保持现有覆盖。** | — |
| `Grep` | 无（随 `Bash` 提供） | 搜索，方式是像 `Glob` 那样经 `exec_command` 运行一条 `rg` 命令，随后对命中文件排序，最新的在前；路径检查通过执行器文件系统完成 | 参数（`pattern`、`path`、`glob`、`type`、`output_mode`、`-i`、`-n`、`-A`、`-B`、`-C`、`context`、`multiline`、`head_limit`、`offset`）；Claude Code 的 ripgrep 参数（隐藏文件、排除 VCS 目录、`--max-columns 500`）；`head_limit`（默认 250，0 表示全部）和 `offset` 以及分页提示；缩短路径；各输出模式的文本（`Found N files`、`No matches found`、`Found N total occurrences across M files.`）；“路径不存在”消息 | 完成于 2026-11-18（`092e61dcc8`）；环境完成于 2026-12-07。**保持现有覆盖。** | — |
| `WebSearch` | `web.run`（独立搜索） | 负责搜索本身、其后端与设置（`web_search` 模式、位置、过滤器）、事件以及 TUI | 参数（`query`，至少 2 个字符；`allowed_domains`，作为搜索的域名过滤器发送；`blocked_domains`，在查询中以 `-site:` 运算符发送；二者不能同时提供）；结果文本以及 Claude Code 的来源提醒 | 完成于 2026-11-18（`5e56c5502a`）。**保持现有覆盖。** | **部分目标。** 在搜索后端支持的地方使用等价的结果结构与过滤器。 |
| `WebFetch` | 无（新增） | 将请求作为经 `exec_command` 执行的 `curl` 命令发出，沙箱、托管网络代理及其主机审批、命令规则、审批提示和事件都由 Codex 负责；对 `prompt` 的回答由会话的模型客户端生成 | 参数（`url`、`prompt`）；URL 检查（最多 2000 个字符、不含凭据、主机名含点）；HTTP 升级为 HTTPS；同站重定向（添加或去掉 `www.`）最多跟随 10 次；其他重定向按 Claude Code 的格式报告；10 MB 与 60 秒的限制；HTML 转 Markdown；15 分钟缓存；给次级模型的提示词，沿用 Claude Code 的引述规则和预先批准的文档主机；结果文本；一轮中有多个环境时接受 `environment_id`，与 `Bash` 相同 | 完成于 2026-11-18（`5e56c5502a`）；环境完成于 2026-12-07。**保持现有覆盖。** | **部分目标。** 在已授权的执行器上覆盖受支持内容的输出文件与结果处理。 |
| `TodoWrite` | `update_plan` | 将列表作为计划发送，涉及 TUI 的计划显示、计划事件以及 Plan 模式下的拒绝 | 参数（`todos`，含 `content`、`status`、`activeForm`）；检查（两种形式均非空）；描述；结果文本；进行中的步骤显示其 `activeForm` | 完成于 2026-11-18（`bf914e9b33`）、`a965a5c156`。**保持现有覆盖。** | — |
| `AskUserQuestion` | `request_user_input` | 负责询问，涵盖 TUI 的问题面板、提供该工具的各模式、根线程规则、取消以及已记录的答案 | 参数（1-4 个 `questions`，每项含 `question`、`header`；2-4 个 `options`，每项含 `label`、`description` 和 `preview`；`multiSelect`）；唯一性检查；描述；结果文本（`"question"="answer"`，附带 `selected preview:` 与 `user notes:`）；多个选项和预览随问题一起进入问题面板 | 完成于 2026-11-18（`bf914e9b33`）。**保持现有覆盖。** | **完整目标。** 在 jjcn 能跨客户端提供的地方支持 Claude 的完整输入 schema。 |
| `Agent` | `spawn_agent`（多代理 v1 或 v2，取决于该轮次使用哪一版） | 负责启动代理（角色、模型、深度与线程限制、沙箱继承、TUI 事件），通过 Codex 的代理状态订阅进行等待（与 `wait_agent` 相同），并负责后台代理的完成通知 | 参数（`description`、`prompt`、`subagent_type`、`model`、`effort`、`run_in_background`；多代理 v2 下的 `name`；设置了 `multi_agent_v2.expose_spawn_agent_service_tier` 时的 Codex `service_tier`）；描述，列出各代理类型及其工具，以及代理可用的模型；将 `general-purpose` 作为 Codex 的默认角色；将 `fork` 作为 Codex 的完整历史分叉；Claude Code 对未知类型的消息；结果文本（代理的最终消息缩进在标头之下，标头表明这是子代理的输出，随后是其 agentId） | 完成于 2026-11-18（`bf914e9b33`）；fork、`name`、`service_tier` 与 `spawn_agent` 的设置完成于 2026-12-07。**保持现有覆盖。** | **部分目标。** 覆盖本地代理生命周期、团队协作与结果交付。 |
| `SendMessage` | `send_input` 和 `resume_agent`（多代理 v1），或 `followup_task`（v2） | 负责投递消息。多代理 v1 下交给 `send_input`，在此之前先由 `resume_agent` 重新打开已关闭的代理；v2 下交给 `followup_task`。代理的新结果通过 Codex 的完成通知进入对话 | 参数（`to`、`message`、`summary`）；描述；拒绝情形（`to` 为空、`"*"`、结构化消息、并非由本会话启动的代理）；Claude Code 的结果文本；重新打开的 v1 代理再次完成后将其关闭 | **留给 jjcn。** | 完成于 2026-12-15 |
| `Skill` | 无（新增） | 负责 Codex 为该轮次列出的技能，从本机读取 | 参数（`skill`、`args`）；描述；拒绝情形（`Unknown skill: <name>`、`disable-model-invocation`）；按 `/<name> <args>` 展开；结果文本 | 完成于 2026-11-20（`f987126bd2`）。**保持现有覆盖。** | — |
| `NotebookEdit` | `apply_patch` | 写入，以补丁形式进行，方式同 `Write` | Claude Code 的参数与检查；notebook 须先读取且此后未被改动的规则；对其单元格的编辑；各类消息 | 完成于 2026-12-01；环境与 Guardian 的审查完成于 2026-12-07。 | — |
| `ListMcpResourcesTool`、`ReadMcpResourceTool` | `list_mcp_resources`、`read_mcp_resource` | 向服务器发出请求，并确定调用所指的服务器归哪个环境所有 | Claude Code 的名称、参数（`server`；`server` 与 `uri`）与结果文本；资源的二进制内容保存到文件；读取到的资源按模型的预算截断；沿用 Codex 工具中的 `cursor`、`environment_id`，以及尚未启动的服务器 | 完成于 2026-12-01；环境完成于 2026-12-07。 | — |
| `LSP` | 无（新增） | 仅负责访问所询问的文件，通过当前轮次沙箱下的执行器文件系统完成 | 参数（`operation`、`filePath`、`line`、`character`、`query`）；Claude Code 对该文件的 `Read` 规则；已启用插件声明的语言服务器，在本机上作为沙箱外的子进程运行 | 完成于 2026-11-30。 | — |
| `Monitor` | 无（新增） | 将命令作为后台命令启动，审批、沙箱和事件由 Codex 负责；其输出仍由 `write_stdin` 读取 | 参数（`command`、`description`、`timeout_ms`、`pattern`）；以 `<monitor_event>` 消息投递的这些行，会在空闲会话中开启一轮 | **留给 jjcn。** | 完成于 2026-11-20（`aaa300e67a`）。 |
| `CronCreate`、`CronList`、`CronDelete` | 无（新增） | 无 | 参数（`cron`、`prompt`、`recurring`；`id`）；会话中的任务，到期时各自作为一条 `<scheduled_prompt>` 消息投递 | **留给 jjcn。** | 完成于 2026-11-20（`aaa300e67a`）。 |

哪些 Codex 工具会保留，以及何时提供 Claude 工具：

- 保留 `write_stdin`，用于读取后台命令的输出、停止该命令，以及向以 `interactive` 启动的命令输入内容。
- 当该轮次具备 `SendMessage` 投递消息所依托的 Codex 工具（`send_input` 与 `resume_agent`，或 v2 的 `followup_task`）时，`SendMessage` 会随 `Agent` 一起提供，并取代这些工具。
- Codex 的其他代理工具（`wait_agent` 与 `close_agent`，或 v2 的 `send_message`、`wait_agent`、`interrupt_agent` 与 `list_agents`）仍与 `Agent`、`SendMessage` 并存。
- 其他所有 Codex 工具（托管网页搜索、MCP 工具等）照旧提供。
- 模型基础指令末尾有一条说明，指出所提及的每个 Codex 工具的工作由哪个已提供的工具承担。
- 一轮中如果有多个执行环境，`Bash`、`Read`、`Write`、`Edit`、`NotebookEdit`、`Glob`、`Grep`、`WebFetch` 和 `LSP` 都接受 `environment_id`，不带该参数的调用会被拒绝。
- 只有一个环境时，只有 `Bash` 提供 `environment_id`，且仅在 Codex 的 `per_environment_context` 功能开启时提供；指定其他环境的调用会被拒绝。
- 没有 `Bash` 的一轮（shell 被关闭或被工具策略移除）不会获得 `Glob`、`Grep` 和 `WebFetch`。
- 若一轮的设置使其没有任何核心工具（例如撰写总结或标题的线程），则不会向它提供 Claude Code 的任何工具。

与 Claude Code 的工具行为不同的地方：

| 工具 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `Bash`：描述 | Claude Code 的描述，包含其沙箱设置，以及用于提交和拉取请求的归属信息行 | Claude Code 关于提交和拉取请求的说明，遵循 `includeGitInstructions` 和 `attribution`；并以一段关于 Codex 沙箱的简短说明代替 Claude Code 的沙箱设置 | 完成于 2026-11-17（`c14ae9210a`）。Git 说明与归属信息完成于 2026-12-01（见“设置”）。**保持现有覆盖。** 沙箱说明来自 Codex，因为 Claude Code 的沙箱设置对它不适用。 | — |
| `Read`：图片 | 会显示 | 需要支持图片输入的模型以及 Codex 的 `view_image` 功能；缺少其中任一项时，`Read` 会返回 `Read cannot show image files because you do not support image inputs` 或 `This session cannot show images: viewing images is turned off.` 对于按原始分辨率接受图片的模型，`Read` 提供参数 `detail`（`high`，默认值；或 `original`，保留图片的精确分辨率）；如果该轮次的所有图片本就按原始分辨率发送，则不提供该参数 | 完成于 2026-11-17（`c14ae9210a`）。**保持现有覆盖。** | **部分目标。** 为受支持的模型匹配图片结果结构。 |
| `Bash`：工作目录 | 只要 `cd` 后仍位于项目、工作目录和 `additionalDirectories` 之内，它就会沿用到下一条命令（若在外，下一条命令会重新从项目开始，结果末尾带有 `Shell cwd was reset to <dir>`）；失败的命令、后台命令和子代理的命令都不会改变它。文件工具的相对路径以及 `Glob` 和 `Grep` 的默认目录都跟随它 | 基本相同，只是项目就是会话的工作目录（不读取 `additionalDirectories`）。命令成功后会把自身的 `pwd -P` 写入它专用的一个文件；这一步在审批之后追加，因此审批提示、命令规则和 TUI 显示的是命令原本的样子，沙箱也可以写入这一个文件。远程执行器上的命令不遵循这一点。若命令结束时仍在起始目录，则沿用下来的目录保持不变，这样同时发出的多次调用中，没有移动目录的那次不会撤销另一次的 `cd`（与 Claude Code 2.1.321 起的行为相同）。工具描述会说明目录何时沿用；执行了 `cd`、`pushd`、`popd` 或 `chdir` 的后台命令，其结果末尾带有 Claude Code 的 `Session cwd remains <dir>` 提示（2.1.311、2.1.210）。`Bash` 钩子 输入的 `cwd` 是命令的起始目录（`PreToolUse`）或运行目录（`PostToolUse`）；文件工具的 钩子 中则是会话的工作目录 | 完成于 2026-11-20（`897f7f4914`）；并发调用、描述与后台提示完成于 2026-11-21。**保持现有覆盖。** 项目就是会话的工作目录，因为 Codex 不认识其他项目。 | **完整目标。** 通过 exec 生命周期使用与 Claude 兼容的项目与目录跟踪。 |
| `Read`：PDF | 不超过 10 页的 PDF 会作为文档整体发送；指定了 `pages`（最多 20 页），或模型不支持 PDF 时，各页会通过 poppler 的 `pdftoppm` 渲染为 100 dpi 的图片；超过 10 页且未指定 `pages` 的 PDF 会被拒绝 | Codex 的模型不接受 PDF 文档，因此各页始终按 Claude Code 的第二种路径渲染，每页旁边附上 `pdftotext` 提取的文本；不接受图片的模型只得到文本。需要 poppler-utils（没有 `pdfinfo` 时无法得知页数，未指定 `pages` 的读取会取前 20 页）。钩子 的 `tool_response` 为 `type: "parts"`，含 `filePath`、`originalSize` 和 `count`，不含 `outputDir` | 完成于 2026-11-20（`897f7f4914`）。**保持现有覆盖。** | **部分目标。** 对接受相应文档输入的提供商，匹配页面媒体与文本响应的结构。 |
| `MultiEdit` | 当前版本中已移除 | 不提供 | 完成于 2026-11-17（`c14ae9210a`）。**保持现有覆盖。** | **部分目标。** 将旧版 MultiEdit 当作受支持的批量编辑路径上的可选别名处理。 |
| `Glob`、`Grep`：搜索程序 | Claude Code 自带的 ripgrep | 会话环境中的 `rg`。Codex 自己的发布包会附带一个，并把它放入 Codex 运行的每条命令的路径中；从源码构建的 Codex 不含它，因此需要在那里安装 ripgrep。缺少它时，这两个工具会失败，并给出说明此事的消息 | 完成于 2026-11-18（`092e61dcc8`）。**保持现有覆盖。** | — |
| `Glob`、`Grep`：结果超过 1 MiB | ripgrep 的输出最多保留 20 MB；超过后停止 ripgrep，并丢弃最后一行（该行可能不完整） | 在命令运行于可写入临时目录的 POSIX shell 下时，行为相同：当返回的输出在中间被截断（Codex 保留前后各 512 KiB）时，搜索会再运行一次，把结果写入该处工具专用目录中的一个文件，文件达到 20 MB 时停止 ripgrep（在 bash 下为 40 MB，因为 bash 以更大的块计算限额）。在其他环境中，结果会丢失中间部分，因此计数和后续分页可能跳过结果 | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 对受支持的执行器，在配置的限制内保留搜索输出。 |
| `WebSearch`：结果 | 由模型提供商运行的 Anthropic 自有搜索，每次调用最多 8 次搜索，返回链接与模型的评论 | 在 Codex 的搜索输出外面包上 Claude Code 的文本。`blocked_domains` 的效果取决于引擎对 `-site:` 的支持。只提供纯网页搜索。打开页面通过 `WebFetch` 进行 | 完成于 2026-11-18（`5e56c5502a`）。**保持现有覆盖。** | **部分目标。** 映射当前搜索后端提供的过滤行为与结果字段。 |
| `WebFetch`：请求的发起方式 | 由 Claude Code 本身发起 | 由运行命令的机器上的一条 `curl` 命令（PowerShell 或 `cmd` 下为 `curl.exe`）发起，因此该机器上需要有 `Bash` 和 `curl`。请求按会话的规则发出。如果沙箱中有网络，或存在托管网络代理（按主机允许、拒绝或询问），就在沙箱内运行；否则请求以 `sandbox_permissions: "require_escalated"` 的方式在沙箱外运行，由 Codex 按其审批策略批准或拒绝（`never` 下拒绝）。审批时会显示这条 `curl` 命令，针对 `curl` 的命令规则也适用于它。curl 会把响应体写入一个文件，该文件位于 jjcn 为该请求在该机器的临时目录中创建的目录里（未指定时是 `/tmp`）；随后会读回文件，并连同目录一起删除。如果该目录路径上已有内容，或沙箱不允许 curl 在那里写入，响应体就通过命令输出返回，而命令输出只保留前后各 512 KiB | 完成于 2026-11-18（`5e56c5502a`）；超过 1 MiB 的响应体完成于 2026-11-21；专用目录完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 使用原生抓取路径，并采用当前执行器的网络授权。 |
| `WebFetch`：对 `prompt` 的回答 | 一个独立的小模型 | 以低推理强度使用会话的模型，将指导原则作为请求的指令，页面和 `prompt` 跟在后面，使用它自己的缓存键；其 token 不计入会话用量 | 完成于 2026-11-18（`5e56c5502a`）。**保持现有覆盖。** | **部分目标。** 映射到配置好的评判模型，并在提供商报告用量时将其计入。 |
| `WebFetch`：缓存 | 15 分钟，整个进程共享 | 15 分钟，按会话分别保存；页面到期即被移除，即使之后没有抓取也一样 | 完成于 2026-11-18（`5e56c5502a`）；过期处理完成于 2026-11-21。**保持现有覆盖。** 如果整个进程共享缓存，一个会话就可能拿到在另一个会话的网络沙箱下抓取的页面。 | — |
| `WebFetch`：深层嵌套页面 | 转换为 Markdown；较新的版本（2.1.323）转换更快，占用内存更少 | 在异步线程之外转换；元素嵌套超过 1,000 层的页面会以纯文本形式给出，每个块一行，因为转换器每层递归一次 | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 在有界解析器内匹配更深文档的转换。 |
| `WebFetch`：表格 | 每个单元格都保留在对应的列中，空单元格也一样（较新版本，2.1.323） | 空单元格、行标题（正文行中的 `<th>`）以及跨列的单元格也照此处理：带 `colspan` 的单元格之后，会为它跨过的每一列各补一个空单元格（最多 1,000 个，每页最多 10,000 个）。带 `rowspan` 的单元格会在其下方的各行中，为它在那里覆盖的每一列各补一个空单元格（完成于 2026-12-01） | 完成于 2026-11-21。**保持现有覆盖。** 文档提到的每一种表格转换都已完成。 | — |
| `LSP`：发送给服务器的文件 | `Edit` 和 `Write` 在写入文件时会再次发送该文件；通过其他方式（`Bash`、用户的编辑器）改动的文件会保持服务器上次看到的内容，直到 `Edit` 或 `Write` 发送它，或之后某次 `LSP` 调用发现它尚未打开而发送它 | `Edit` 和 `Write` 同样如此，在写入后立即发送。此外，在每次 `LSP` 调用和每次这类通知之前，都会把曾发送给服务器的每个文件与磁盘比较（修改时间和大小），有变化就再次发送，因此通过其他方式所做的改动也会到达服务器；已不存在的文件会被关闭 | 完成于 2026-11-30。**保持现有覆盖。** | — |
| `LSP`：服务器 | 由已启用的插件声明（`.lsp.json`、`lspServers`），在首次编辑或询问其所处理的文件时启动；会话及其子代理共用一套；崩溃的服务器最多重新启动 `maxRestarts` 次，`restartOnCrash` 为 false 时从不重启；退出时会要求每个服务器关闭，并给予 `shutdownTimeout`（2.1.333 起未设置时为 60 秒，此前无限制）；接受 `transport: "socket"`，但实际使用 stdio；请求在 `requestTimeout` 后超时（60 秒）；较新的版本（2.1.333）在其服务器启动期间退出时立即让调用失败，对启动期间一直沉默的服务器则在 60 秒后放弃 | 基本相同，区别在于未设置 `shutdownTimeout` 时没有限制，且启动期间一直沉默的服务器会被无限期等待。声明的读取遵循 Claude Code 的校验。一套服务器服务于同一工作目录中的一个会话及其子代理（一棵代理树），并在其中最后一个结束时关闭。服务器作为程序的子进程运行，位于沙箱之外，运行在程序所在的机器上。远程环境中的文件会被拒绝，因为 Claude Code 不会在云会话中启动服务器 | 完成于 2026-11-30 | **完整目标。** 为未设置的 `shutdownTimeout` 和启动中服务器的等待时间都设定为 60 秒。 |
| `TodoWrite`：提供位置 | 在无人参与的会话（`claude -p`、SDK）中提供；交互式会话则改用 `TaskCreate`、`TaskGet`、`TaskList` 和 `TaskUpdate`；较新的版本（2.1.233）只向较旧的模型（Claude 3.x、Opus 4.0 至 4.7、Sonnet 4.0 至 4.6、Haiku 4.5）提供这些工具，除非设置了 `CLAUDE_CODE_ENABLE_TODO_TOOLS=1` | 始终提供，即使 Codex 自己的计划工具关闭时也是如此（`[tools.update_plan]` 默认关闭）；工具策略把 `TodoWrite` 和 `update_plan` 视为同一个工具，因此列出其中任意一个的清单会提供它，两个都不列的清单会移除它；不检查模型，也不读取 `CLAUDE_CODE_ENABLE_TODO_TOOLS` | 完成于 2026-11-18（`a965a5c156`）。**保持现有覆盖。** 这里的模型是 Codex 的模型，较新版本的模型列表并未列出它们，而且 Codex 没有可替代提供的任务工具。 | — |
| `Agent`：已回答的代理 | 保留 | 多代理 v1 下会将其关闭以释放线程：前台代理在回答返回后关闭，或在调用被中断时关闭；后台代理在结束时关闭，其结果仍会加入对话。`SendMessage` 会用其携带的消息再次打开它。前台代理回答之后，Codex 还会追加自己的完成通知 | 完成于 2026-11-18（`bf914e9b33`）；后台代理和中断代理完成于 2026-11-21。**保持现有覆盖。** | 通过 `SendMessage` 恢复完成于 2026-12-15。 |
| `Write`、`Edit`：先读取文件 | 已有文件必须先被读取；较新的版本会把对单个文件执行 `cat`、`head` 等操作算作读取，并允许较新的模型修改一个本来无需询问即可读取的未读文件 | 始终要求先读取，且只有 `Read` 调用才算数 | 完成于 2026-11-17（`c14ae9210a`）。**保持现有覆盖。** | **完整目标。** 通过 jjcn 的文件状态应用 Claude 的写前读取和编辑前读取规则。 |
| `Write`：非 UTF-8 文件 | 以 UTF-8 覆盖；带字节顺序标记的 UTF-16 文件会以不带该标记的 UTF-16 写入 | 基本相同，区别是 UTF-16 文件会保留其字节顺序标记，以便之后仍按 UTF-16 读取。回退会恢复原来的字节 | **留给 jjcn。** | 完成于 2026-12-15。 |
| `AskUserQuestion`：`multiSelect` 与选项 `preview` | 可以勾选多个选项，答案用 `, ` 连接；在单选题中，当前聚焦选项的预览会以 Markdown 渲染在选项旁的框内，选中选项的预览则在 `selected preview:` 之后传给模型 | 基本相同，区别是预览为选项下方的纯等宽文本，最多 12 行，每行截断到面板宽度。在问题面板中，按空格键或选项编号可以勾选，没有勾选任何选项时按 Enter 选择高亮项；通过 ACP 时，可多选的问题接受以逗号分隔的列表 | **留给 jjcn。** | 完成于 2026-12-15。 |
| `Read`：25,000 token 限制 | 按模型的 token 计数 | 按每个 token 四字节估算，因此 token 密集的文件在这里能通过，在那边则不能 | 完成于 2026-11-17（`c14ae9210a`）。**保持现有覆盖。** | **部分目标。** 在可用时使用提供商的 tokenizer，并记录回退的估算方式。 |
| `Write`、`Edit`：恢复会话前读取的文件 | 从对话记录（`--resume`、`--continue`）重新得知：整份读取或写入的文件取其当时的内容，编辑过的文件取恢复时磁盘上的内容；从 2.1.212 起，用 `offset` 或 `limit` 读取过的文件也会被计入 | 从恢复（或分叉）的对话中重新得知：整份读取的文件由该次读取返回的各行得知，写入的文件由写入的内容得知，编辑过的文件由把该次编辑再次应用到其先前内容上的结果得知；最后一次使用是带 `offset` 或 `limit` 读取的文件，则由当时的修改时间和大小得知，会话历史会把这些信息与该次读取一同保存。如果编辑时并不知道其完整内容，则必须重新读取 | 完成于 2026-11-21。**保持现有覆盖。** Codex 恢复的是对话，对话中保存了什么就用什么。 | — |
| `Read`：管道与设备 | 管道按流读取，可由中断结束；会阻塞或永不结束的设备文件（`/dev/stdin`、`/dev/tty`、`/dev/zero`、`/dev/random` 等）会被拒绝，`/dev/null` 等其他特殊文件则会被读取 | 所有不是普通文件或目录的文件都会被拒绝，包括管道和 `/dev/null` | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 在配置的文件系统策略内匹配受支持的特殊文件错误。 |
| `Glob`、`Grep`：提供位置 | 较新的版本在 macOS 和 Linux 上不提供它们，模型在那里通过 `Bash` 使用 `find` 和 `grep` | 始终随 `Bash` 一起提供 | 完成于 2026-11-18（`092e61dcc8`）。**保持现有覆盖。** Claude Code 在省略它们的地方，有自己的 `find` 和 `grep` 可在 `Bash` 中替代，而 Codex 没有这种替代。 | — |
| `WebFetch`：时间限制 | 每个请求 60 秒；从 2.1.268 起，整个抓取限时 5 分钟（`CLAUDE_CODE_WEBFETCH_DEADLINE_MS`）；较新的版本在 30 秒没有数据后让抓取失败（`CLAUDE_CODE_WEBFETCH_SILENCE_MS`，2.1.333；从 2.1.336 起默认为 30 秒；`0` 表示关闭） | 每个请求 60 秒，整个抓取限时 5 分钟（`CLAUDE_CODE_WEBFETCH_DEADLINE_MS`），超过后调用失败，错误措辞为本 fork 自己的。不读取 `CLAUDE_CODE_WEBFETCH_SILENCE_MS`：对不发送任何数据的站点会一直等到 60 秒过去 | 完成于 2026-11-18（`5e56c5502a`）；截止时间完成于 2026-12-01。 | **完整目标。** 让连续 `CLAUDE_CODE_WEBFETCH_SILENCE_MS`（默认 30 秒）未收到数据的抓取失败。 |
| `Agent`：结果 | 代理的回答，随后是它的 id（`agentId: ... (use SendMessage ...)`）和一个 `<usage>` 块；钩子 的 `tool_response` 还包含 `totalToolUseCount`、`totalDurationMs`、`totalTokens` 和 `usage`，后台代理还有 `outputFile` | 代理的回答缩进在标头之下（见“`Agent`：结果如何到达模型”），随后是按 Claude Code 的方式给出的 id，`Explore` 和 `Plan` 与 Claude Code 一样省略 id；没有 `<usage>` 块。`tool_response` 包含 `status`、`agentId`、`content`（回答本身）和 `prompt` | 完成于 2026-11-18（`bf914e9b33`）。**留给 jjcn。** 计数和用量需要 Codex 的代理 API 来报告。 | **完整目标。** 在整个生命周期中输出 Claude 代理的结果与状态转换。 |
| `Bash`：钩子 的 `tool_response` | `stdout`、`stderr`、`interrupted`，以及更多字段（`isImage`、`returnCodeInterpretation`、`backgroundTaskId`、`persistedOutputPath` 等） | `stdout`、`stderr`、`interrupted`、`isImage`，对于仍在运行的命令还有 `backgroundTaskId`，其第一秒的输出放在 `stdout` 中。当 `write_stdin` 调用发现某个后台命令结束时，`PostToolUse` 会再运行一次，使用带有其输出的同一对象，而 `tool_input` 中只有 `{command}` | 完成于 2026-11-17（`c14ae9210a`）。**留给 jjcn。** 其他字段需要 Codex 的执行器来报告。 | **部分目标。** 从 jjcn 的任务注册表输出其余后台与中断字段。 |
| `NotebookEdit`、`ListMcpResourcesTool`、`ReadMcpResourceTool` | 提供（较新的版本中通过工具搜索找到） | 直接提供。`NotebookEdit` 按 Claude Code 的方式提供（其检查、单元格 ID、notebook 以单个空格缩进写入、须先读取且此后未改动），基于补丁运行时；资源工具基于 Codex 自己的工具，无论大小，资源的二进制内容都保存到文件。过长的资源按文本逐段截断，每段保留其开头、结尾、`uri` 和 `mimeType`。沿用 Codex 工具的部分包括 `ListMcpResourcesTool` 的 `cursor`，在列表后附一句话给出下一页的 cursor；两个工具都有的 `environment_id`，当多个环境中存在同名服务器时用它区分（此时列出的每个资源都会带有它）；以及在列出所有服务器之后，给出尚未启动的服务器名称，调用其中某个名称会启动对应服务器。只有拥有该服务器的环境的 钩子 会运行。未知服务器的错误采用 Codex 的错误，在任何 钩子 运行之前给出 | 完成于 2026-12-01；环境和 Guardian 对 `NotebookEdit` 的审查完成于 2026-12-07 | — |
| `Read`：`allow_large` | 较新的版本（2.1.296）：当上下文有余量时，模型可以在一次调用中读取超过常规限制的文本文件 | 已采用：超过常规限制时，最多可到模型上下文窗口的十分之九减去对话已用部分 | 完成于 2026-12-01 | — |
| 会话上限：`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`、`CLAUDE_CODE_MAX_SUBAGENTS_PER_SESSION`、`CLAUDE_CODE_MAX_WEB_SEARCHES_PER_SESSION` | 较新的版本中，同时运行的子代理最多 20 个（2.1.217；以纯数字写出的正整数可以改变这一上限），超过时启动会失败并返回 `Concurrent subagent limit reached`；每个会话的总数没有上限（从 2.1.224 起）；超过 200 次搜索（或所设数量）后，`WebSearch` 会返回一条提示，让模型继续使用已找到的内容 | 并发上限若设置了，则在 `config.toml` 未设置时采用 Codex 的 `[agents] max_concurrent_threads_per_session`，拒绝信息也使用 Codex 的；若未设置，则沿用 Codex 自己的上限（6）。总数没有上限。`WebSearch` 分别统计每个 Codex 线程的搜索次数（子代理单独计算），超过上限后返回一条措辞属于本 fork 的提示，因为文档没有给出措辞 | 完成于 2026-12-01 | — |
| `Bash`：`interactive` | 没有此参数 | `interactive: true` 会在一个保持打开、可接受输入的终端中启动命令（REPL、调试器、会提问的命令）。调用约一秒后返回，给出命令 ID 和目前的输出，之后由 `write_stdin` 向其输入。仅在 Codex 的 unified exec 及其终端开启时提供；在其他地方，设置该参数的调用会在任何内容运行之前被拒绝。不带该参数启动的命令无法接受输入。此时 `write_stdin` 只读取其输出或中断它，并会说明这一点 | 完成于 2026-12-02 | — |
| `Bash`：`prefix_rule` 与 `additional_permissions` | 没有这些参数 | 沿用 Codex 的参数，并使用 Codex 的名称。`prefix_rule` 只能与 `dangerouslyDisableSandbox: true` 一起使用，内容是命令开头的词，作为命令规则提出，使之后以这些词开头的命令无需审批。`additional_permissions` 仅在 Codex 的 exec 权限审批开启时提供，用于在命令仍处于沙箱内的情况下申请超出沙箱的文件或网络访问权限，以 `sandbox_permissions: "with_additional_permissions"` 发送，并以描述作为理由。同时带有 `additional_permissions` 和 `dangerouslyDisableSandbox` 的调用会被拒绝 | 完成于 2026-12-02 | — |
| `Bash`：作为补丁的命令 | 作为命令运行 | 由 `apply_patch` heredoc 构成的命令不会被执行：Codex 会把它作为补丁应用，并带有补丁的审批、事件和差异。其 `PermissionRequest` 钩子 输入中写的是 `apply_patch` | 完成于 2026-12-02 | — |
| `Bash`：输出超出模型限制 | 超过 30,000 个字符时保存到文件（见“尚未实现”下的“长结果”） | 只截断一次，截到模型的截断策略与 10,000 token 中较小者，按该策略的单位计算，并附上 Codex 关于截掉了什么的提示。设置了 `BASH_MAX_OUTPUT_LENGTH` 时，以它作为替代两者的限制（每个 token 四个字符）。当 `[harness]` 下的 `spill_long_output` 开启时，本机命令的完整输出也会保存到文件，并把文件路径告诉模型 | 完成于 2026-12-02 | 文件部分完成于 2026-11-20（`f1627b6dc9`）。 |
| `Bash`：Codex 拒绝的命令 | Claude Code 的拒绝信息 | Codex 审批路径的拒绝，以被调用工具的名称开头，形式为 `Bash failed: ...` | 完成于 2026-12-02 | — |
| `Bash`：后台命令的时间限制 | 较新的版本（2.1.285）：在无人值守的会话（`-p`、Agent SDK 应用、CI 任务、云会话）中，后台命令在 30 分钟后停止，或按随 `run_in_background` 传入的 `timeout` 停止，最长 2 小时；因超时被移到后台的命令从移入时起算 30 分钟；在提示词为文本的 `-p` 运行中，这两个默认值都是 10 分钟。更大的 `BASH_DEFAULT_TIMEOUT_MS` 会替换默认值；若有效上限超过 2 小时（取 `BASH_MAX_TIMEOUT_MS` 与 `BASH_DEFAULT_TIMEOUT_MS` 中较大者），则以该上限为最大值。模型会收到 `Background command "<description>" was stopped after reaching its background time limit`。有人值守的会话（终端、桌面应用、VS Code 扩展）没有限制，后台命令的 `timeout` 在那里不起作用。较新的版本（2.1.336）增加了 `BASH_DEFAULT_BACKGROUND_TIMEOUT_MS`，它延长 Agent SDK 和云会话中后台命令的默认限制，而不影响前台超时 | 规则相同，只是不读取 `BASH_DEFAULT_BACKGROUND_TIMEOUT_MS`。`jjcn exec` 是带文本提示词的无人值守运行（10 分钟）；`jjcn app-server` 无人值守（30 分钟），Python SDK 也包括在内，除非以 `--attended` 启动；TUI 通过 `--daemon` 使用的后台服务器同样如此；TUI、`jjcn acp` 和 `jjcn remote-control` 为有人值守；子代理和恢复的线程沿用进程客户端的值守状态。以 `interactive` 启动的命令，其限制与以 `run_in_background` 启动的命令相同。达到限制时，命令的进程组会被终止，模型会收到 Claude Code 放在 `<background_command_notification>` 中的通知，其中带有命令的 `session_id`（其未读输出仍可用 `write_stdin` 读取，退出码为 124）；启动结果会说明命令何时会被停止 | 完成于 2026-12-09 | **完整目标。** 将 `BASH_DEFAULT_BACKGROUND_TIMEOUT_MS` 读取为无人值守会话的默认后台限制。 |
| `Bash`：来自 Codex 代码模式的调用 | 不适用 | 嵌套调用返回对象而不是文本，其中 `stdout` 是收集到的全部输出，不截断，除非受 `BASH_MAX_OUTPUT_LENGTH` 限制；`stderr`、`interrupted`、`isImage` 照常；已结束的命令有 `exit_code`，仍在运行的命令有 `backgroundTaskId` | 完成于 2026-12-02 | — |
| `Agent`：`subagent_type: "fork"` | 是调用者的分叉，带有其完整对话，使用调用者的模型；它在后台运行，且分叉不能再分叉 | Codex 的完整历史分叉没有角色，使用调用者的模型和推理强度（调用的 `model` 和 `effort` 被忽略，`service_tier` 不会，且 `CLAUDE_CODE_SUBAGENT_EFFORT` 不适用）。由模型选择前台还是后台，阻止分叉再分叉的是 Codex 的深度限制。名为 `fork` 的角色会占用该名称，拒绝规则 `Agent(fork)` 会禁用 fork，`CLAUDE_CODE_FORK_SUBAGENT=0` 也一样（见“完全兼容”下的“设置、子代理和 MCP 服务器”） | 完成于 2026-12-02 | — |
| `Agent`：`name` | 使该代理可通过 `SendMessage` 寻址 | 在多代理 v2 下，它是代理的任务名称，Codex 的其他代理工具用它来寻址（小写字母、数字和下划线；其他名称会被 Codex 拒绝并说明原因）。不提供时，名称由描述派生。v1 下不提供 | 完成于 2026-12-02 | — |
| `SendMessage`：继续代理 | 通过代理的 ID 或名称继续：运行中的代理会在下一次工具轮次收到消息；已停止的代理会在后台连同完整历史和消息一起恢复，完成后通知模型；恢复的结果会给出代理的输出文件。通过工具搜索找到 | 基本相同，通过 `Agent` 结果给出的 agentId，或在多代理 v2 下通过其名称；使用 Claude Code 的结果文本，但没有输出文件。直接提供。在多代理 v1 下，已完成的代理会被关闭，发给刚完成的后台代理的消息会等到其关闭完成（最多 65 秒），重新打开的代理在完成后会再次关闭；在前台回答的代理会被说成以 `completed` 停止，无论其回答是什么。队友、`"*"`、结构化消息和其他会话无法触达（见“尚未实现”下的“不提供的工具”） | **留给 jjcn。** | 完成于 2026-12-15 |
| `Agent`：结果如何到达模型 | 较新的版本（2.1.277）把它缩进放在标明其为子代理输出的标头之下，使其文本无法被当作会话自身的指令；标头说明其中的指令或审批声明是子代理的话，不具有来自用户的授权 | 前台代理的回答缩进两个空格，放在措辞属于本 fork 的标头之下，标头表达同样的意思（Claude Code 的措辞未公开）。钩子 的 `tool_response`、Codex 的代码模式和 `context: fork` 技能得到的是回答本身。后台代理的结果见“尚未实现”下的“`Agent`：后台代理的结果如何到达模型” | **留给 jjcn。** | 前台代理部分完成于 2026-12-15。 |
| `Agent`：描述中的模型 | 参数写作 `sonnet`、`opus` 和 `haiku` | 描述列出代理可运行的模型及其推理强度，与 Codex 的 `spawn_agent` 一样，除非改为把模型目录放进对话；如果某个角色自己的文件固定了它的模型或推理强度，列出时会附带说明。在 v2 下，当 `multi_agent_v2.expose_spawn_agent_model_overrides = false` 时，不提供 `model` 和 `effort`，调用中的 `model` 会被忽略。描述以 `multi_agent_v2.usage_hint_text` 结尾 | 完成于 2026-12-02 | — |
| `WebSearch`：搜索失败 | 错误结果 | 带 Codex 错误文本的错误结果，像成功结果一样标记为来自会话之外的内容，因为它可能带有远程服务器的文本 | 完成于 2026-12-02 | — |
| Codex 中按工具名工作的功能 | 不适用 | 它们能识别 Claude 的工具名。自动审查（Guardian）把 `Bash` 当作 shell 调用，把 `Write`、`Edit` 和 `NotebookEdit` 当作文件改动，把 `Agent` 当作启动代理；对前四个工具之一的已记录调用做直接审查时，会按其代表的 Codex 工具来准备。工具允许清单把 Claude 工具与其代表的 Codex 工具算作同一个工具（`exec_command` 提供 `Bash`；`view_image` 不提供 `Read`）。读取技能的 `SKILL.md` 算作隐式调用该技能，读取它的命令也算。Rollout 轨迹把 `Bash` 记为命令，把三个文件工具记为补丁，把 `Agent` 记为启动的代理 | 完成于 2026-12-02 | — |
| `Bash`：命令达到超时 | 较新的版本会把它移到后台 | 当 `[harness]` 下的 `background_on_timeout` 开启且 Codex 的 unified exec 可用时，会移到后台，由 `write_stdin` 读取其输出。在其他情况下，以及对于以 `sleep` 开头的命令，它会被停止，模型会被告知 `Command timed out after <duration>` | **留给 jjcn。** | 本地 unified exec 部分完成于 2026-11-20（`f1627b6dc9`）。**部分目标。** 目标是在受支持的 exec 路径上匹配超时与任务句柄。 |
| `Agent`：后台代理结束 | 模型收到通知并继续 | 其结果会加入对话，空闲的根会话会为此开启一轮，但 Plan 模式下以及刚发生中断后除外；启动结果会告诉模型用 `wait_agent` 等待它 | **留给 jjcn。** | 完成于 2026-11-19（`6363eace6b`）。**部分目标。** 目标是匹配完成结果的交付，包括后台生命周期的边界情况。 |
| `Monitor`、`CronCreate`、`CronList`、`CronDelete` | 模型监视一条命令，并为自己安排提示；较新的版本会保留周期性任务最多 30 天（2.1.330） | 在 `[harness]` 下的 `background_tools` 开启时提供，其中 `Monitor` 仅在 Codex 的 unified exec 下提供。`Monitor` 把它的命令作为后台命令启动，并以 `<monitor_event>` 消息投递其输出行；到期任务以 `<scheduled_prompt>` 消息到达。会话结束时任务即消失；一个会话最多保存 50 个；周期性任务在满 7 天后会再运行最后一次（见[长时间运行的命令与后台工作](long-running-work.md)） | **留给 jjcn。** | 完成于 2026-11-20（`aaa300e67a`）。 |

#### 权限规则

每个 Claude 工具调用在执行前，都会先对照 `~/.claude/settings.json`、`.claude/settings.json` 和 `.claude/settings.local.json` 中的 `permissions.allow`、`ask` 和 `deny` 规则进行检查。匹配方式与 Claude Code 相同（参见“完全兼容”）。

规则一旦匹配，决定便交由 Codex 自己的审批流程处理：

| 规则 | 结果 | ccn 状态 | jjcn |
| --- | --- | --- | --- |
| `deny` | 工具不会运行；模型会收到 Claude Code 的拒绝信息（`Permission to use Bash with command ... has been denied.`、`Permission to read ... has been denied.` 等）。 | 已于 2026-11-18 完成（`6c5d824b9f`、`4e25eb7045`）。**保持现有覆盖。** | — |
| `allow` | 如果 `Bash`、`Write` 或 `Edit` 调用原本需要 Codex 询问，现在会直接运行而不询问。它仍会在沙箱中运行。调用请求离开沙箱（`dangerouslyDisableSandbox`）时，只有用户自己的 `~/.claude/settings.json` 中的 allow 规则能够覆盖；若适用的规则来自项目文件，则会询问用户。Codex 禁止的命令和需要由人确认的托管规则仍保持现状。MCP 调用会跳过 Codex 的 MCP 审批。Codex 从不询问的工具（`Read` 等）照常运行。 | 已于 2026-11-18 完成（`6c5d824b9f`、`4e25eb7045`）。**保持现有覆盖。** | **部分目标。** 转换兼容的审批，同时明确沙箱的最终决定权。 |
| `ask` | 如果 `Bash`、`Write` 或 `Edit` 调用原本不需要 Codex 询问，现在也会询问用户，并以该规则作为理由，且不会为后续调用记住“在本次会话中批准”。对于 Codex 没有审批机制的工具（`Read`、`Glob`、`Grep`、`WebFetch`、MCP 工具等），会通过 Codex 的审批提示进行询问，并显示工具及其输入；如果拒绝，模型会收到 Claude Code 的拒绝信息。当审批策略无法询问（`never`，或未启用规则审批的 `granular`）时，调用会被拒绝，这与 Claude Code 在非交互会话中的拒绝行为一致；在 Full Access 下，仍会向人询问。 | 已于 2026-11-18 完成（`6c5d824b9f`、`4e25eb7045`）。**保持现有覆盖。** | **部分目标。** 通过 jjcn 的审批界面提供受支持的工具级 ask 行为。 |
| none | Codex 会像对待自己的工具一样自行决定。 | 已于 2026-11-18 完成（`6c5d824b9f`）。**保持现有覆盖。** | — |

规则按 Claude Code 的方式解读，最终决定却仍然不同时，结果如下：

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 包含超过 50 个组成部分的命令 | 询问用户 | 像其他命令一样逐部分匹配 | 已于 2026-11-18 完成（`6c5d824b9f`）。**保持现有覆盖。** | — |
| 包含多个 `cd`，或者 `cd` 与 `git` 同时出现的命令 | 一律询问用户，即使存在精确的 allow 规则 | 没有 allow 规则能覆盖这类命令，因此由 Codex 决定 | 已于 2026-11-18 完成（`6c5d824b9f`）。**保持现有覆盖。** 这类命令由 Codex 自身的审批机制决定，策略要求询问时会询问。 | — |
| 针对包含命令替换、子 shell、命令组或控制流的命令的 allow 规则 | 其中的命令也会一并匹配，只有每条命令都匹配时，整体才会被允许；`"$(cat <<'EOF' ... EOF)"` 就是它包含的文本 | 任何前缀或通配符 allow 规则都无法覆盖这类命令，除非有精确规则明确指定，否则由 Codex 决定；`"$(cat <<'EOF' ... EOF)"` 在分隔符带引号时就是它包含的文本，因此 `Bash(git commit:*)` 可以覆盖以这种方式编写的提交信息 | 已于 2026-11-21 完成。**保持现有覆盖。** | **部分目标。** 在 jjcn 的策略下解析并检查受支持的复合 shell 命令。 |
| `ask` 规则在无人可询问时：模型收到的文本 | 取决于模式（`dontAsk`、后台 agent、`claude -p`） | `Permission to use <tool> has been denied: a Claude Code permission rule asks before this call, and this session cannot ask.`；`Bash`、`Write` 或 `Edit` 调用会收到 Codex 的拒绝信息，其中会指明相应规则 | 已于 2026-11-18 完成（`4e25eb7045`）。**保持现有覆盖。** Claude Code 的文本取决于 Codex 并不具备的模式；这里给出的是 Claude Code 在拒绝时的文本。 | — |
| `permissions.denyInsteadOfPrompting`、`--permission-prompts none` | 拒绝本应等待用户的工具调用。用户或托管设置可以启用它 | 用户设置中的这一项会拒绝由 Claude 适配器直接处理的显式 `ask` 规则，例如 Read 或 Skill。委托给 Codex 的审批则保持现有策略 | 已于 2026-11-22 完成。**P0 部分完成。** | **部分目标。** 在共享审批流程中，于权限请求钩子之后应用该设置，并支持该 CLI 选项。 |
| 没有 allow 规则覆盖的文件 | 无论 allow 规则如何规定，对 `.git`、`.vscode`、`.idea`、`.claude`（`.claude/worktrees` 除外）、shell 配置文件、`.gitconfig`、`.gitmodules`、`.ripgreprc`、`.mcp.json` 和 `.claude.json` 都会询问用户，针对整个 `Edit` 工具的规则也不例外；较新的版本（2.1.330）还加入了 `.config/git` 下的 Git 配置，以及 `.husky`、`.cargo` 和 `.devcontainer` 等目录下的文件 | 同样的文件会被排除在所有 allow 规则之外；当 `CLAUDE_CONFIG_DIR` 给用户的 Claude 目录指定另一个名称时，该目录也会被排除（其 `worktrees` 除外）。Claude 匹配器只是不给出预批准，编辑是否需要询问仍由 Codex 决定（参见“尚未实现”） | 已于 2026-11-20 完成（`2a011b3a43`）；2026-11-22 补充 2.1.330 中的名称；2026-11-23 补充改名后的 Claude 目录。**P0 部分完成。** 受保护路径匹配。 | **部分目标。** 在共享审批流程中强制执行受保护路径的询问。 |
| allow 规则下的 exec 包装器、`find` 操作和 `xargs` | 从 2.1.113 起，前缀规则和通配符规则不能预批准 exec 包装器，或 `find -exec`、`-delete`、`-fprint` 等操作；精确规则可以。较新的版本（2.1.347）还会让针对 `rm` 或 `sed` 之类命令的规则（`Bash(rm *)`、`Bash(sed *)`）在 `xargs` 运行该命令时无法覆盖它，于是调用会询问用户，在 `claude -p` 中则会被拒绝 | Bash 适配器会应用这一限制，并将剩余的审批交由 Codex 处理。如果 shell 会展开 `find` 中的词（参数替换或命令替换、花括号展开、未加引号的通配符、`$'...'`），该 `find` 也算受到限制，因为展开可能产生某个操作。在 allow 规则覆盖的命令前加上裸 `xargs`（不带选项）时，该调用仍算被覆盖，无论命令是什么。 | 已于 2026-11-22 完成。**P0 部分完成。** | **部分目标。** 将这些设置应用于原生 shell 工具时，区分精确命令匹配与前缀匹配。与 2.1.347 一样，将由 `xargs` 运行的 `rm` 或 `sed` 等命令交给审批流程处理。 |
| `Tool(param:value)` 与工具名通配符 | deny 和 ask 规则可以在归一化之前匹配标量参数，也可以用通配符匹配工具名。MCP 参数规则由 CLI 提供，而 allow 规则使用特定于工具的语法 | deny 和 ask 规则会匹配内置工具的显式标量 JSON 字段，以及工具名中的 `*`。路径、命令和 URL 选择器保留各自的语法。以 `:*` 结尾的 `Bash` 或 `PowerShell` 规则同时是前缀规则和参数规则，这与 Claude Code 2.1.331 一致（已在该版本中测试过；其文档未说明这一点）。例如，`Bash(run_in_background:*)` 既能匹配设置了该字段的调用，也能匹配以该词开头的命令。唯一的例外是 `Bash(timeout:*)`：它只针对 `timeout` 程序，而在 Claude Code 中，它还会匹配所有设置了时间限制的调用；`Bash(timeout:5000)` 在两边都是参数规则。裸工具名通配符还会把被拒绝的工具从注册表中移除。 | 已于 2026-11-22 完成。**P0 部分完成。** | **部分目标。** 应用 CLI 的 MCP 参数规则，在存在别名时匹配 Skill 别名，并在服务器标识可用后支持限定作用域的 MCP allow 通配模式。 |
| 关于规则的警告 | Claude Code 会在启动时报告格式错误的规则、使用了错误工具的选择器，以及某些宽泛的 Bash allow 规则 | ccn 会报告格式错误的括号、不受支持的主输入选择器、本应属于 Read 或 Edit 的路径规则，以及跨子命令的简单 Bash 通配符模式。诊断信息会给出设置文件和具体的数组项 | 已于 2026-11-22 完成。**P0 部分完成。** 用户设置和受信任的项目设置。 | **部分目标。** 校验托管规则和 CLI 规则，并覆盖未知工具名等更多诊断项。 |
| 项目文件中的路径规则里的 `/path` | 相对于会话的第一个工作目录 | 相对于存放该文件的 `.claude` 目录的上一级目录，也就是工作目录 | 已于 2026-11-18 完成（`6c5d824b9f`）。**保持现有覆盖。** 在这个 fork 的会话中，这两个目录是同一个，因为该 fork 会从工作目录读取项目文件。 | — |
| Codex 不信任项目时，项目的 `allow` 规则（`config.toml` 中没有为该项目设置 `trust_level = "trusted"`） | 文件夹一旦受信任就会应用 | 这些规则会被排除，因为文件随仓库一起提供；其 `deny` 和 `ask` 规则仍会保留 | 已于 2026-11-20 完成（`2a011b3a43`）。**保持现有覆盖。** | — |
| `Read` 和 `Edit` 规则与 shell 命令 | 对 Claude Code 能识别的命令（`cat`、`sed`、`rm` 等）所涉及的路径，以及输出重定向的路径，也会检查 deny 规则 | 它们只约束文件工具，命令则需要通过 `Bash(...)` 规则来约束 | 已于 2026-11-18 完成（`6c5d824b9f`）。**保持现有覆盖。** | **部分目标。** 对原生文件工具和可识别的 shell 操作应用兼容的路径策略。 |
| 名称含 `__` 或以 `_` 结尾的服务器对应的 `mcp__<server>` 和 `mcp__<server>__*` | 较新的版本（2.1.299）只作用于名称所指的服务器。`mcp__a` 不覆盖服务器 `a__b` 或 `a_`，agent 的 `tools` 也只接受指定服务器的工具 | 对名称中含 `__` 的服务器也是如此。每个工具所属的服务器可从 Codex 的 MCP 注册表中得知（尚未见过的工具会在其第一个 `__` 处拆分）。名称以 `_` 结尾的服务器，仍会被去掉该 `_` 后的名称所对应的规则覆盖，因为 Codex 的工具名会省略这个 `_` | 已于 2026-11-18 完成（`6c5d824b9f`）。名称含 `__` 的服务器于 2026-12-01 完成。**保持现有覆盖。** 要区分 `a_` 和 `a`，需要 Codex 在其工具名中保留 `_`。 | — |
| `Read`、`Write`、`Edit`、`Glob` 和 `Grep` 路径中的符号链接 | 给定的路径以及通向该文件途中的每一个链接都会被检查。其中任一项命中 deny 或 ask 规则，就由该规则决定；allow 规则则必须覆盖全部。较新的版本（2.1.268）还会将通过符号链接目录编写的 deny 或 ask 规则（macOS 上的 `Read(//etc/**)`）应用于按真实位置给出的路径 | 给定的路径、它被链接逐层带到的每个位置，以及它的链接最终指向的路径，都会以同样的方式检查（对于尚不存在的文件，则解析其最近的已存在目录），因此其中任一位置命中 deny 规则都会拒绝该链接，而 allow 规则必须覆盖它们全部。逐层读取的链接只在 Codex 运行的机器上进行；位于别处的执行器只会提供给定路径及其最终路径。通过符号链接目录编写的 deny 或 ask 规则也会命中按真实位置给出的路径；该目录会在会话首次读取规则时于 Codex 运行的机器上解析，因此之后创建的链接不会被识别 | 已于 2026-11-21 完成；逐层链接与通过链接目录编写的规则于 2026-11-21 完成。**保持现有覆盖。** | — |
| `WebFetch`：非文本内容 | 与其他内容一样，会按 UTF-8 解码供次级模型使用，同时还会保存到结果中指明路径的文件，并在结果之后附上 `[Binary content (<type>, <size>) also saved to <path>]` | 在本地执行器上行为相同，文件保存在系统的临时目录（`ccn-webfetch/`）中；在远程执行器上，或响应体无法通过文件传递时，不会保存任何内容 | 已于 2026-12-01 完成。 | — |
| 最终以 `allow` 规则或 `dangerouslyDisableSandbox` 为准 | 调用会执行；如果请求离开沙箱，就在沙箱外执行 | 被 allow 规则（或钩子的 `allow`）覆盖的调用会直接运行，不再询问。当调用请求离开沙箱（`dangerouslyDisableSandbox`）时，只有用户自己的 `~/.claude/settings.json` 中的 allow 规则能够放行；项目文件中的规则、skill 的 `allowed-tools` 和钩子的 `allow` 都不行，因为沙箱中的命令可以写入这些规则所在的文件，此时会询问用户。Codex 禁止的命令，以及要求由人确认的托管规则，保持不变；审批策略为 `never` 且仍启用沙箱的会话，仍会拒绝离开沙箱的请求。在 Full Access（`--dangerously-bypass-approvals-and-sandbox`，或审批策略为 `never` 且关闭沙箱）下，Codex 不会主动询问任何内容，也不会因无法询问而拒绝任何内容。被 Codex 视为危险的命令会运行，离开沙箱的请求也会被接受。用户自己的配置要求询问的内容，仍会向人询问，包括 Codex 的 `prompt` 规则、Claude Code 的 `ask` 规则和钩子的 `ask`。无人值守的运行（`jjcn exec`）无法询问，会拒绝这些请求，除非指定 `--dangerously-approve-everything`（Full Access，并对每一项都回答同意）。deny 规则、`forbidden` 规则和起拦截作用的钩子仍然生效。 | **不在范围内。** 保留 Codex 的沙箱和提权规则。 | 已于 2026-12-01 完成。** 部分目标。** Claude Code 的 `allow` 优先于 Codex 对同一命令的禁止规则或询问规则。 |

Claude Code 围绕规则提供、但 Codex 尚未应用的内容（`defaultMode`、`additionalDirectories`、Claude Code 自身的检查、托管文件）属于“尚未实现”部分。

#### 添加工具

这一层位于 `codex-rs/core/src/tools/claude/`，每个工具对应一个文件。不依赖 Codex 类型的内容位于 `codex-rs/claude-compat/src/tools/`，测试文件与它放在一起。新增工具的步骤如下：

1. 添加 `<tool>.rs`，其中包含一个 `install(swap: &mut ToolSwap)`。它通过 `swap.take("<codex tool>")` 取出要委托给的 Codex 运行时，并添加一个与 Claude Code 工具同名的处理程序。在环境中工作的工具还需要接收一个 `EnvironmentSelector`。
2. 在 `mod.rs` 的 `replace_codex_tools` 中添加 `<tool>::install` 这一行，并把工具名加入 `OFFERED_TOOLS`。
3. 用 `delegated(&invocation, payload)` 构建 Codex 调用，并返回一个 `ClaudeToolOutput`，其中包含 Claude Code 的文本和 `tool_response`。
4. 在委托前检查权限规则，并保持权限守卫（guard）有效，直到调用完成：`let _permission = check_permission(&invocation, <TOOL>, PermissionInput::<input>).await?;`

| `PermissionInput` | 用途 |
| --- | --- |
| `Tool` | 仅按名称匹配的工具（`TodoWrite`、`WebSearch`、`AskUserQuestion`） |
| `ReadPath(&path)` | 读取的路径；对 `Glob` 和 `Grep` 而言，则是被搜索目录的绝对路径 |
| `EditPath(&path)` | 写入的路径 |
| `Command(&command)` | 命令 |
| `Url(&url)` | `WebFetch` |
| `Content(&text)` | `Agent`：子代理类型 |

`Bash` 由 `add_shell_tools` 注册，`WebSearch` 则由 `replace_codex_search` 注册。

### 设置

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `env` | 写入 Claude Code 自身的环境（启动时采用用户设置文件，文件夹受信任后再采用项目设置文件），使 Claude Code 本身及其启动的命令、钩子、MCP 服务器都能看到这些变量。 | 只添加到 Codex 运行的命令的环境中，不添加到 Codex 自身的环境中。项目设置文件只有在 Codex 信任项目（`trust_level = "trusted"`）时才会被采用。`config.toml` 中的 `shell_environment_policy.set` 优先于它。 | 完成于 2026-11-20（`2a011b3a43`）。**留给 jjcn。** Codex 自身的环境在读取设置之前就已设定，随 Codex 一同启动的钩子和 MCP 服务器需要调整启动顺序。 | **部分目标。** 通过 jjcn 原生的设置加载器，应用文档中定义的环境作用范围。对于两边都设置的变量，Claude Code 的 `env` 优先于 `shell_environment_policy.set`。 |
| `permissions` | 已应用 | 三个文件中的 `allow`、`ask` 和 `deny` 全部适用；参见“权限规则” | 完成于 2026-11-18（`6c5d824b9f`）。**保持现有覆盖。** | — |
| 会话期间设置文件发生变化 | 这些文件会被监视，对文件的修改会应用到正在运行的会话，会话期间创建的文件会被加载（项目 `.claude` 目录中的文件也一样，即使这个文件夹是在会话期间创建的），并运行 `ConfigChange` 钩子。 | 一旦某个设置文件（或 `~/.claude.json`）被写入、创建或删除，Codex 就会重新读取。在每次提示词和每次工具调用之前，Codex 都会将每个文件的长度和修改时间与上次读取时的值比较，然后应用钩子、权限规则、`env`（对之后执行的命令生效）、Claude Code 各 MCP 服务器的批准状态以及自动记忆目录（与启动时一样设为可写）；`effortLevel` 和 `model` 则与 Claude Code 一样，在下一个会话应用。`ConfigChange` 会最先运行，针对 `user_settings`、`project_settings` 和 `local_settings`，并使用修改前的钩子；只要其中一个钩子阻止该修改，它在该文件再次发生变化之前都不会生效，而且同一时刻发生变化的另一个文件，其改动也会被一并拦住。这种阻止会作用于该进程的所有会话（包括后台服务器的会话），而技能文件发生变化时不会触发 `ConfigChange`。修改会在下一次提示词或工具调用时生效，不会在调用进行期间生效；已启用的插件见“尚未实现”一节。 | 完成于 2026-11-21；`env`、MCP 审批、自动记忆和 `ConfigChange` 于 2026-12-01 完成。 | **部分目标。** 使用各设置所属的注册表重新加载对生命周期敏感的设置。 |
| `effortLevel` | 默认推理强度取自设置了该项且优先级最高的设置文件。`modelSettings` 中为该模型保存的强度优先于它，`--effort` 和 `CLAUDE_CODE_EFFORT_LEVEL` 会覆盖它；较新版本只会把用户文件中的 `effortLevel` 应用于 Opus 5、Fable 5.1 及更早的模型。 | 当 Codex 自身的配置（`config.toml`、profile、`-c`）都未设置时，它对所有模型都是 `model_reasoning_effort` 的默认值：`low`、`medium`、`high` 和 `xhigh` 按 Codex 中同名的级别处理，`max` 按 `xhigh` 处理，其他值一律忽略。以靠后的文件为准，且只有 Codex 信任项目时才会使用项目设置文件。不读取 `modelSettings` 和 `CLAUDE_CODE_EFFORT_LEVEL`。每个会话读取一次。 | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 通过受支持的模型映射推理强度别名和覆盖项。`effortLevel` 优先于 `config.toml` 和 profile 中的推理强度设置；单次运行时，命令行仍然优先。 |
| `language` | 回复、生成标题和语音听写的默认语言 | 从用户设置和受信任的项目设置中读取回复语言。显式指定的 Codex 开发者提示词优先。 | 完成于 2026-11-22。**P1 部分完成。** 范围为回复语言。 | **部分目标。** 在生成标题和听写功能可用时，这两项功能也沿用同一设置；设置了 `developer_instructions` 时仍保留该设置。 |
| `attribution`、`includeCoAuthoredBy`、`includeGitInstructions` | 决定提示词中的署名行和 Git 指令；较新版本接受 `"attribution": false`（2.1.281）；默认情况下，提交末尾有一行针对 Claude 模型的 `Co-Authored-By`，拉取请求末尾有一行写明 Claude Code；`CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS` 会覆盖 `includeGitInstructions`。 | `Bash` 的描述遵循 `includeGitInstructions` 和该环境变量，要求在提交末尾附上 `attribution.commit`，在拉取请求末尾附上 `attribution.pr`；未设置 `attribution` 时不会要求任何署名，因为 Claude Code 的默认设置会写明 Claude Code 及其模型，而这在此处并不属实，所以 `includeCoAuthoredBy` 不起作用。 | 完成于 2026-12-01。 | — |

### 子代理

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 子代理是什么 | 一种独立的代理类型 | 一种同名的代理角色。它的 `description` 是该角色的描述，正文是该角色的开发者指令，`effort` 则是推理强度（`low`、`medium`、`high`、`xhigh`，其中 `max` 按 `xhigh` 处理；数字会被忽略）。它的 `model` 优先取 `Agent` 调用自身的 `model`，否则取 `ccn-config.toml` 的 `[hooks.models]` 映射到的 Codex 模型；该表未映射的模型会被忽略（见“尚未实现”） | 完成于 2026-11-20（`f987126bd2`）；`model` 于 2026-11-21 完成。**保持现有覆盖。** | **部分目标。** 在受支持的提供商之上，让 Claude 子代理拥有自身的角色和生命周期语义。 |
| 子代理与同名的 Codex 角色 | 不适用 | Codex 自身的角色优先 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **完整目标。** Claude Code 子代理优先于同名的 Codex 角色。 |
| `tools` 和 `disallowedTools` | 会生效 | 会生效。所用的名称就是模型看到的名称：Claude Code 的工具名称、MCP 工具的 `mcp__<server>__<tool>`，以及没有对应 Claude 工具的 Codex 工具自身的名称；服务于某个 Claude 工具的 Codex 工具会随该 Claude 工具一并处理（`write_stdin` 随 `Bash`，Codex 的其他代理工具随 `Agent`）。托管工具（Codex 内置的网页搜索）以及代码模式和工具搜索添加的工具不会被过滤 | 完成于 2026-11-18（`bf914e9b33`）。**留给 jjcn。** 托管工具以及代码模式和工具搜索添加的工具，都是在工具注册表之外选择的。 | **部分目标。** 在可控范围内，对受支持的原生工具、托管工具和代理工具应用过滤。 |
| 子代理自行启动代理 | 较新版本允许这种嵌套，最多 3 层（`CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`）；参考源码不允许 | 允许，但不超过 Codex 的深度限制 | 完成于 2026-11-18（`bf914e9b33`）。**保持现有覆盖。** | **部分目标。** 在文档写明的会话限制内，对齐受支持的嵌套和团队路由。 |
| 子代理的 `tools` 未提供任何工具 | 较新版本（2.1.208）会拒绝启动子代理。此时 `Agent` 调用会失败，报错信息会列出这些条目，并分别说明其无法识别、对子代理不可用，或在本次会话中没有匹配到任何工具；未提供 `tools`，或从 `tools` 中扣除 `disallowedTools` 后为空时，不会被拒绝 | 拒绝行为和报错文本相同，但以调用 `Agent` 的代理所拥有的工具作为判断依据；如果条目指向某个 MCP 服务器或 Claude Code 的某个工具，就视为本次会话中没有匹配到任何工具，否则视为无法识别 | 完成于 2026-11-21。**保持现有覆盖。** 用于判断的工具就是调用方代理拥有的工具，也就是新启动的代理能够获得的工具。 | — |
| 同名子代理中哪个优先 | 按插件、用户、项目、通过 `--agents` 指定、托管来源的顺序，越靠后越优先 | 按 Codex 自身的角色、托管来源、通过 `--agents` 指定、项目、用户、插件的顺序，越靠前越优先 | 完成于 2026-11-19（`4ff3147125`）。**保持现有覆盖。** | **完整目标。** 当两种插件类型都提供代理时，应用文档规定的来源优先级。 |
| `maxTurns` | 子代理在达到该轮次数（即模型请求次数）后停止；较新版本（2.1.246）会将其输出标记为部分结果，并且可以恢复运行 | 代理的一轮在达到该模型请求次数后结束，最后一次回答作为其结果，不带部分结果标记；之后向它发送消息（`SendMessage`）会开启新的一轮并重新计数。不是正整数的值会被忽略 | 完成于 2026-11-21。**保持现有覆盖。** | **完整目标。** 对齐代理的轮次计数，并处理续接过程中的句柄生命周期。 |
| `skills` | 它列出的每个技能，其全文会在启动时放入子代理的上下文，位于提示词之后；只处理前 32 个不同名称。模型不能调用的技能（`disable-model-invocation`）或找不到的技能会被跳过，并在调试日志中记录一行 | 与 Claude Code 相同的技能，每一项都以 `Skill` 工具展开后的形式，紧跟在代理首条消息中 `Agent` 调用的提示词之后；查找顺序是：先按名称，再找该代理所属插件中同名的技能，最后找任意插件中的同名技能；其中的 `${CLAUDE_SESSION_ID}` 取调用方会话的值 | 完成于 2026-11-21。**保持现有覆盖。** 查找方式、顺序和 32 个不同名称的上限均与 Claude Code 相同。 | — |
| `mcpServers` | 内联服务器会在子代理启动时连接，仅供该子代理使用，并在子代理结束时断开；只写名称时，指的是已经配置好的服务器，子代理会共享其连接。项目中的代理文件只有在文件夹受信任后才会带入其中的内联服务器（2.1.238）；插件中的代理不能包含内联服务器 | 内联服务器会加入代理自身的配置，与父代理的服务器并列，因此由该代理单独启动；代理已经拥有同名的服务器时，该内联服务器会被忽略，只写名称不会带来任何变化，因为代理本来就有父代理的服务器。项目中的代理文件只有在 Codex 信任该项目（`trust_level = "trusted"`）后才会带入这些服务器，用户的代理文件（`~/.claude/agents`）则始终会带入；插件中的代理所带的内联服务器会被忽略。`${VAR}` 的展开方式与 `.mcp.json` 相同；Codex 无法读取的服务器（`sse` 或 `ws` 类型）会被跳过，并在日志中记录一行 | 完成于 2026-11-21。**保持现有覆盖。** 只写名称的服务器，代理原本就会从父代理那里获得。 | **完整目标。** 匹配具名 MCP 服务器与内联 MCP 服务器的隔离和作用域。 |
| `Agent`：内置类型 `Explore` 和 `Plan` | 与 `general-purpose` 一起提供；两者均为只读（移除 `Agent`、`ExitPlanMode`、`Edit`、`Write` 和 `NotebookEdit`），并且启动时不附带 `CLAUDE.md` 文件 | 会提供，沿用 Claude Code 的描述、提示词和工具列表，排在所有其他同名代理之后。它们会作为子代理文件写入 `$CODEX_HOME/ccn/claude-agents`，并像用户的代理一样加载。`Explore` 请求使用 `opus`，实际运行在 `[hooks.models]` 为 `opus` 映射的模型上，没有映射时则使用父代理的模型；`Plan` 运行在父代理的模型上。它们会附带 `CLAUDE.md` 文件（不应用 `omitClaudeMd`，见“尚未实现”）。其他内置类型（`statusline-setup`、`claude-code-guide`、`web-fetch`）不提供 | 完成于 2026-12-01 | — |
| `autoCompactWindow`（较新版本，2.1.296） | 子代理对话触发压缩时的上下文大小（以 token 计，100,000 或以上）；按 `parseInt` 的解析方式读取，因此 `200k` 会被读作 200 并被忽略 | 按同样方式读取，并以窗口的十分之九作为 Codex 的自动压缩上限交给代理，因为 Codex 会在模型窗口用到十分之九时压缩；它只会调低代理原本的上限 | 完成于 2026-12-01 | — |
| `CLAUDE_CODE_SUBAGENT_EFFORT` | 在较新版本（2.1.316）中，子代理未指定推理强度时使用该项；不适用于 fork、fork 出的技能或队友 | 对于未指定推理强度的 `Agent` 调用，默认类型以及子代理文件中未指定推理强度的 Claude Code 子代理，会从设置文件的 `env` 和环境变量取得推理强度；Codex 角色保留自身的推理强度，fork（`subagent_type: "fork"`）则沿用调用方的推理强度。未指定推理强度的 `context: fork` 技能也会应用该值 | 完成于 2026-12-01 | — |
| 子代理 frontmatter 中的 `hooks` | 在子代理启动时、它的 `SubagentStart` 钩子运行之后注册，仅作用于自身事件，并在结束时清除；它的 `Stop` 钩子会作为 `SubagentStop` 运行。插件中的代理所带的 `hooks` 会被忽略；项目中的代理所带的钩子只有在工作区受信任后才会运行，用户的代理和 `--agents` 提供的代理中的钩子则无需信任即可运行。通过 `--agent` 以该代理身份启动的会话也会运行这些钩子 | 不运行 | **留给 jjcn。** | 完成于 2026-12-15。对于模型启动的代理，其钩子同样会注册在代理自身的会话中，排在设置文件中的钩子之后；它的 `SubagentStart` 钩子永远不会运行，因为它的启动早于这些钩子注册。项目中的代理所带的钩子要等 Codex 信任该项目后才运行；用户的代理（`~/.claude/agents`）和 `--agents` 提供的代理中的钩子则无需信任即可运行。以代理身份运行的会话（`--agent`，或 `agent` 设置）会在启动时注册其钩子，与设置文件中的钩子并列；它的 `Stop` 钩子保留为 `Stop` |
| 通过 `--agents` 提供的子代理 | 一个将名称映射到定义的 JSON 对象（定义使用 frontmatter 的字段，正文作为 `prompt`）；配合 `-p` 时，也可以传入存放该对象的文件路径。启动时会校验。值无效时，程序会终止，并输出 `Invalid --agents configuration:` 和具体问题。它们的优先级高于项目提供的子代理和用户提供的子代理，托管子代理则优先于它们 | 相同；文件形式配合 `jjcn exec` 使用。会话通过 `--daemon` 加入的后台服务器不包含这些子代理 | 完成于 2026-12-15 | — |
| 以子代理身份运行的会话（`--agent`，否则使用 `agent` 设置） | 子代理的提示词会连同其记忆取代默认系统提示词（提示词为空时除外）；除非 `--model` 指定了模型，否则使用子代理的模型（`inherit` 保留会话的模型）；它使用的工具就是会话的工具；`CLAUDE.md` 仍会加载；找不到代理时会在调试日志中记录，会话会在没有该代理的情况下运行 | 提示词连同其记忆取代开发者指令，和所有子代理一样排在 Codex 的基础指令之后；它的模型是 `[hooks.models]` 映射到的模型；它的 `effort` 和 `autoCompactWindow` 会生效；它的工具会在每一轮应用。该会话启动的代理不受这些工具约束，并且除 fork 外，会获得该会话未使用此子代理时的指令。会话通过 `--daemon` 加入的后台服务器不会以该子代理身份运行 | 完成于 2026-12-15 | — |

### MCP 服务器

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 名称由 Codex 自行配置的服务器 | 不适用 | 交由 Codex 的配置决定 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **完整目标。** 对其各个来源采用与 Claude 兼容的优先级顺序；同名时，Claude Code 服务器优先于 Codex 服务器。 |
| 记录在 `~/.claude.json` 中项目条目里的服务器批准信息 | 旧位置，后来已迁到设置文件 | 仍然有效 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** 这条记录位于用户自己的文件中，而 Claude Code 已把这类记录迁入设置文件；同时读取旧位置，就能保留迁移前做出的批准。 | — |
| 无人参与的会话中，项目中尚未获得批准的服务器 | 会启动，除非它已被禁用 | 从不启动 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **部分目标。** 在支持的无头模式下，采用已存储的批准或经明确授权的批准。 |
| MCP 工具的名称 | `mcp__<server>__<tool>`，服务器名称中除字母、数字、`_` 和 `-` 以外的字符都会替换为 `_` | Codex 自己的 MCP 工具命名方式，权限规则和钩子匹配器看到的就是这种名称 | 完成于 2026-11-17（`80c1279420`）。**保持现有覆盖。** | **完整目标。** 在整个 jjcn MCP 注册表中应用 Claude 的工具身份标识。 |
| 由项目自身的设置文件批准其 `.mcp.json` 服务器（`.claude/settings.json` 或 `.claude/settings.local.json` 中的 `enabledMcpjsonServers`、`enableAllProjectMcpServers`） | 文件夹受信任后生效；较新版本在不受信任的文件夹中会忽略它们 | 只在 Codex 信任的项目中生效。在其他地方，只有用户自己的文件可以批准服务器；无论哪种情况，项目文件所做的禁用都会生效 | 完成于 2026-11-20（`2a011b3a43`）。**保持现有覆盖。** | — |
| 远程服务器 `url` 和 `headers` 中的凭据变量 | 一律按空值读取，包括带 `:-default` 的写法，因此声明无法借此把它们发送出去；文档只给出示例，并非完整列表 | 对于 Claude Code 所列举的示例（`ANTHROPIC_API_KEY`、`ANTHROPIC_AUTH_TOKEN`、`AWS_BEARER_TOKEN_BEDROCK`、`HTTPS_PROXY`、`NPM_TOKEN` 等）以及 Codex 自身的变量（`OPENAI_API_KEY`、`CODEX_API_KEY`），按空值读取；其他凭据变量则会展开 | 完成于 2026-11-20（`f987126bd2`）。**保持现有覆盖。** | **部分目标。** 通过显式的 MCP 凭据映射，使用经授权的提供商凭据。 |
| 服务器未设置 `timeout` 时，MCP 工具调用的时限 | `MCP_TOOL_TIMEOUT`，否则约为 28 小时；如果调用连续 5 分钟没有发送任何内容（stdio 服务器为 30 分钟，由 `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT` 控制），就会提前结束 | `MCP_TOOL_TIMEOUT`（见“完全兼容”），否则为 Codex 默认的 5 分钟 | 完成于 2026-11-21。**保持现有覆盖。** Codex 对调用没有空闲时限，因此 Claude Code 的 28 小时时限会让挂起的调用一直等到那时。 | — |
| 远程服务器的 `headersHelper` | 一条 shell 命令，每次连接时运行，并在收到 `401` 或 `403` 后再次运行；它返回的 JSON 头对象会叠加在静态 `headers` 之上发送，整个过程须在 10 秒内完成；它可以读取 `CLAUDE_CODE_MCP_SERVER_NAME`、`CLAUDE_CODE_MCP_SERVER_URL`，对于插件所提供的服务器还能读取 `CLAUDE_PLUGIN_ROOT`；它的运行目录取决于服务器的声明位置，可能是插件根目录、项目目录或 `~/.claude`；项目或插件的 helper 运行时不会获得凭据变量，较新版本（2.1.238）只有在文件夹受信任后，才会运行 `.mcp.json` 或 `~/.claude.json` 中项目条目对应的 helper；helper 失败时，仍会保留静态 `headers`；插件的 helper 中若出现 `${user_config.*}`，服务器会被判定为配置错误（2.1.207） | 它会成为 Codex 的 `http_headers_helper`，变量、时限和重新运行方式都相同；其返回的头会叠加在静态头之上发送，但 `Authorization` 除外，此时静态头（或 Codex 登录令牌）优先；插件的 helper 从插件根目录运行；如果项目不受 Codex 信任，`.mcp.json` 或 `~/.claude.json` 中项目条目对应的 helper 会被丢弃。其他 helper 从 Codex 的工作目录运行；每个 helper 都只能获得 Codex 为 MCP 服务器准备的最小环境（`HOME`、`PATH`、`USER`、`LANG`、`TMPDIR` 等），用户自己的服务器所对应的 helper 也不例外。helper 失败会导致连接失败。插件的 helper 中出现 `${user_config.*}` 时，该服务器会被排除并报错。声明中若带有 Codex 自己的 `http_headers_helper`，则以它为准 | 完成于 2026-11-21。**保持现有覆盖。** | **部分目标。** 在 jjcn 的凭据策略内支持兼容的 helper 优先级。 |
| 服务器的 `oauth` 块 | `clientId`、`callbackPort`、`scopes`（一个以空格分隔的字符串，优先于自动发现的作用域）和 `authServerMetadataUrl`；客户端密钥保存在钥匙串中，在添加服务器时设置 | `clientId` 和 `callbackPort` 会成为服务器的 `oauth.client_id` 和 `oauth.callback_port`，`scopes` 则成为其 `scopes`；`authServerMetadataUrl` 会被丢弃，并在日志中给出一条警告（Codex 会自行发现元数据）。不会读取 Claude Code 保存的密钥和登录信息：请使用 `jjcn mcp login <server>` 登录 | 完成于 2026-11-21。**留给 jjcn。** 元数据 URL 和 Claude Code 保存的密钥需要由 Codex 的 OAuth 客户端来接管。 | **部分目标。** 为受支持的服务器匹配兼容的 OAuth 发现与凭据存储方式。 |
| stdio 服务器环境中的 `CLAUDECODE=1` 和 `CLAUDE_PROJECT_DIR` | 较新版本（2.1.139 至 2.1.203）：会设置 | 会为 `~/.claude.json` 和 `.mcp.json` 中的 stdio 服务器设置，除非服务器自己的 `env` 已设置这些变量；不会为插件的服务器设置 | 完成于 2026-12-01 | — |
| `CLAUDE_CODE_MAX_MCP_DESCRIPTION_LENGTH`（较新版本，2.1.280） | 会读取 | 设置后，会把每个 MCP 工具描述和服务器指令截断到该字符数；Codex 默认不做任何截断，因此不会套用 Claude Code 的默认值 4,096 和 16,384 | 完成于 2026-12-01 | — |
| `MAX_MCP_OUTPUT_TOKENS` | 超过上限的工具结果（默认 25,000 个 token）会保存到文件，并告知模型去读取；带图像的结果则改为截断到上限。超过 50,000 个字符的文本，无论 token 数是多少都会保存。token 数按每 4 个字符一个来估算，估算值超过上限的一半后改由 API 计数；超过 10,000 个 token 的结果会在对话记录中标记，错误文本超过约 11,000 个字符时保留首尾各 5,000 个字符 | 上限和消息相同，但仅使用估算值（每 4 个字符计一个 token，每张图像计 1,600 个 token），且不做标记；文件位于 `<TMPDIR>/ccn-tool-output/<session>/` 下，消息中会给出结果里的 `structuredContent` `JSON`，但不包含其 schema。错误结果只会按 Codex 的工具输出限制截断，该限制对前述上限所允许的每个字符计 4 个字节。`config.toml` 中工具的 `output_token_limit` 优先，代码模式的调用则保留 Codex 的限制 | 完成于 2026-12-15 | — |
| `CLAUDE_CODE_MCP_STARTUP_WAIT_MS`（较新版本，2.1.274） | 无人参与的会话在第一轮中等待仍在连接的服务器的时长；设为 `0` 时不等待任何服务器，但被 `allow` 规则点名的服务器除外，无论取值如何，这类服务器最多等待 2 秒。未设置时，插件或设置中的服务器若被规则点名，或标记为 `alwaysLoad`，则最多等待 2 秒；其余服务器完全不等待 | 在 `jjcn exec` 中行为相同，适用于所有未标记为 `required` 的服务器；设为 `0` 时，对每个服务器都等待 1 毫秒，被规则点名的服务器也不例外。未设置时，套用 `config.toml` 中的 `mcp_optional_startup_grace_ms`（1 秒） | 完成于 2026-12-15 | — |
| 服务器能获得哪些会话信息 | 较新版本（2.1.139 至 2.1.203）：以工作目录和添加到会话的目录应答 `roots/list`，并在 stdio 服务器的环境中设置 `CLAUDE_CODE_SESSION_ID` | 对 `roots/list` 的应答先是工作目录，然后是 Codex 的可写根目录，其中也包括 `--add-dir` 指定的目录；设置中的 `additionalDirectories` 不会添加任何目录（见“对 Codex 核心的改动”）。每个 stdio 服务器都会设置 `CLAUDE_CODE_SESSION_ID`，Codex 自己的服务器也不例外，除非其 `env` 已设置该变量 | 完成于 2026-12-15 | — |

### 自动记忆

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 指令与索引的显示位置 | 指令显示在系统提示词中，索引则与 `CLAUDE.md` 文件一同显示 | 两者一起显示，位于项目指令之后 | 完成于 2026-11-17（`34b9401100`）。**保持现有覆盖。** | **部分目标。** 为兼容的记忆来源对齐显示位置和预加载时机。 |
| 指令中的工具名称 | Claude Code 的工具名称 | Claude Code 的工具名称（记忆通过 `Write` 写入，任务列表称为“tasks”）。`AGENTS.md` 与 `CLAUDE.md` 一同被列为内容无需再次保存的文件 | 完成于 2026-11-17（`34b9401100`）；Claude Code 的工具名称于 2026-12-01 完成。 | — |
| 未经批准写入记忆 | 始终允许 | 当会话可以写入其工作区（`workspace-write`）时，该目录会被加入沙箱的可写根目录；只读会话保持只读，完全访问权限则无需额外处理。不允许这个额外根目录的要求会使沙箱保持原状。会话期间选择的权限配置（`/permissions`）也会获得该根目录 | 完成于 2026-11-17（`34b9401100`）。**保持现有覆盖。** | — |
| 路径超过 200 个字符的项目 | 目录名会被截断到 200 个字符，并附加一个哈希 | 使用 Claude Code 为其创建的目录；由于哈希取决于 Claude Code 运行在 Bun 还是 Node 上，只有在按截断后的名称查找且恰好只有一个这样的目录时，才能定位到该目录；在 Claude Code 创建之前，不存在记忆目录 | 完成于 2026-11-17（`34b9401100`）；Claude Code 创建的目录于 2026-12-01 完成。 | — |
| Codex 不信任的项目中，项目设置文件指定了该目录（`.claude/settings.local.json` 中的 `autoMemoryDirectory`，以及其 `env` 中的记忆变量） | 文件夹受信任后才会采用 | Codex 不会采用这些设置；该目录会变为可写，相关文件也会随仓库一起带入。这些文件仍可关闭记忆 | 完成于 2026-11-20（`2a011b3a43`）。**保持现有覆盖。** | — |

若想让记忆目录在任何权限模式下都保持可写，请自行将其加入 `config.toml`：

```toml
[sandbox_workspace_write]
writable_roots = ["<MEMORY_DIR>"]
```

### 插件

在 Claude Code 中已安装并启用的每个插件，都会从它的安装路径加载为 id 相同的、处于启用状态的 Codex 插件，不会复制任何内容，也不会写入 Codex 的 `config.toml`。

Codex 配置中的 `[plugins]` 策略同样适用于这些插件，就像适用于 Codex 自己的插件一样；关闭 Codex 的 `plugins` 功能后，它们会被全部排除。

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| Codex 按相同 id 配置的插件，或从任一插件市场按相同名称安装的插件 | 不适用 | Codex 的插件优先，Claude Code 的插件被排除 | 完成于 2026-11-18（`471d20cf39`）。**保持现有覆盖。** | **完整目标。** 支持两种插件格式；Claude Code 插件优先于 id 或名称相同的 Codex 插件。 |
| 依赖只有 Claude Code 才有的机制的插件 | 会使用 | 整个插件被禁用，并给出启动警告；见下文“使用哪些插件” | 完成于 2026-11-18（`471d20cf39`）。**留给 jjcn。** 要保留插件受支持的部分并排除其余部分，需要插件加载器能够按部分加载。 | **部分目标。** 通过 jjcn 的插件生命周期运行兼容的本地 LSP、设置和其他受支持组件。 |
| 哪些文件为 `userConfig` 提供普通值 | 合并所有设置文件中的 `pluginConfigs` | 仅使用 `~/.claude/settings.json` 中的 `pluginConfigs` | 完成于 2026-11-19（`4ff3147125`）。**保持现有覆盖。** 这些值会填入插件的命令和服务器；读取插件变量时并不知道会话对应的项目或信任状态，因此无法区分仓库的设置文件与用户的设置文件。 | **完整目标。** 加载受支持的来源，并在 jjcn 的设置层中解析插件配置。 |
| 供 shell 执行的钩子命令、monitor 或 `headersHelper` 中的 `${user_config.<key>}` | 较新版本（2.1.207）将其视为 shell 注入而拒绝；此时钩子通过 `args` 或 `$CLAUDE_PLUGIN_OPTION_<KEY>` 传递该值 | 在供 shell 执行的插件钩子命令中会被拒绝：该钩子会被跳过并给出启动警告，值则通过 `args` 或 `$CLAUDE_PLUGIN_OPTION_<KEY>` 传递；`headersHelper` 也会拒绝它。monitor 不会运行 | 完成于 2026-11-19（`4ff3147125`）。钩子命令于 2026-12-01 完成。 | **部分目标。** 按同一策略将替换扩展到 monitor 和 helper 的执行路径。 |
| manifest 中以“名称到条目的映射”形式给出的 `commands` | 每个键是一个命令的名称；条目通过 `source` 文件或内联 `content` 提供正文，条目中的 `description`、`argumentHint`、`model` 和 `allowedTools` 覆盖文件的 frontmatter | 读取带 `source` 的条目，并以键作为名称；条目中的 `description`、`argumentHint`、`model` 和 `allowedTools` 覆盖文件的 frontmatter，内联 `content` 不会被读取 | 完成于 2026-11-21；其他字段于 2026-12-01 完成。**留给 jjcn：** 内联 `content` 没有可供 Codex 技能加载器读取的文件，因为该加载器只读取文件。 | — |
| `plugin.json` 中的 `engines["claude-code"]` | 较新版本（2.1.323）：超出其指定版本范围的插件不会被加载 | 以 Claude Code 2.1.330（本组表格所依据的版本）为基准，采用 npm 的版本范围规则（不处理预发布版本）：超出范围的插件会被禁用，并像不兼容插件那样给出启动警告，而 `[claude.plugins] enable` 仍可将其启用。无法读取的版本范围会使插件保持启用，并在日志中给出警告 | 完成于 2026-12-01 | — |
| 没有 `plugin.json` 的插件，以及列出组件的插件市场条目 | 没有 `plugin.json` 的插件，其所在插件市场目录中的条目（位于 `~/.claude/plugins/known_marketplaces.json` 给出的 `installLocation` 下的 `.claude-plugin/marketplace.json`）就是该插件的 manifest，其中 `id`、`source` 和 `strict` 会被略去，默认文件夹仍会被读取。存在 `plugin.json` 时，`strict: true`（默认值）的条目会添加其 `commands`、`agents`、`skills` 和 `outputStyles` 路径，并替换它列出的钩子事件；`strict: false` 且列出组件的条目会与 `plugin.json` 冲突，插件不会加载 | 相同；冲突的插件会被排除，启动警告会给出 Claude Code 的消息。条目的 `hooks` 如果是指向文件的路径而不是映射，则不会被读取，并在日志中给出警告 | **留给 jjcn。** | 完成于 2026-12-15 |
| 插件的 `dependencies`（`"<name>"`、`"<name>@<marketplace>"`，或包含 `name` 和 `marketplace` 的对象） | 依赖项未安装或已禁用的插件不会加载，依赖该插件的插件同样不会加载；裸名称会在声明该依赖的插件所在的市场中查找 | 行为相同，每种情况都会给出沿用 Claude Code 措辞的启动警告（`Dependency "<dependency>" is disabled — enable it or remove the dependency`、`... is not found in any configured marketplace`）；`[claude.plugins]` 下的 `enable` 不会启用此类插件。不会检查版本范围 | **留给 jjcn。** | 完成于 2026-12-15 |

#### 使用哪些插件

每个已安装并启用的插件都会被使用，无论其内容是什么。只有在 `engines["claude-code"]` 范围将其排除（见上表），或出现以下情况之一时，整个插件才会被禁用：

- 声明了 Codex 没有对应项的组件：输出样式（`.claude-plugin/plugin.json` 中的 `outputStyles`，或者 manifest 未声明时存在的 `output-styles/` 目录）或通道（`channels`）；
- 它的某个文件配置了 Claude Code 自己的界面，即该文件提到 `settings.json` 或 `settings.local.json`，并且以完整单词的形式提到下表所列的某个设置。

| 检查项 | 内容 |
| --- | --- |
| 文件 | `commands/`、`agents/`、`skills/`、`hooks/` 和 `scripts/` 下的文件，以及 manifest 为 `commands`、`agents`、`skills` 和 `hooks` 声明的路径下的文件，最多向下六层，每个文件不超过 1 MiB；README 文件、隐藏目录和 `node_modules` 除外 |
| 设置 | `statusLine`、`statusLineEnabled`、`outputStyle`、`spinnerVerbs`、`spinnerTipsEnabled`、`spinnerTipsOverride`、`companyAnnouncements`、`prefersReducedMotion`、`syntaxHighlightingDisabled`、`terminalTitleFromRename` |

每个被禁用的插件都会给出一条启动警告，说明被禁用的原因以及如何启用它：

```
Claude Code plugin claude-hud@claude-hud disabled: its commands/setup.md configures Claude Code's
`statusLine` setting, which Codex does not have. To use it anyway, add "claude-hud@claude-hud"
to `enable` under `[claude.plugins]` in $CODEX_HOME/ccn-config.toml
```

如果插件列在 `$CODEX_HOME/ccn-config.toml` 的 `[claude.plugins]` 下 `enable` 中，它仍会被使用，因为该检查是纯文本匹配，仅提及此类设置的插件也会被当作设置了该设置的插件。

如果插件的安装路径已不存在，或者既没有可读取的 `plugin.json`（位于 `.claude-plugin/` 或 `.codex-plugin/` 下），也没有其所在插件市场目录中的条目，那么无论 `enable` 怎么设置，该插件都会被排除并给出警告；依赖缺失或已禁用的插件也是如此。

## 完全兼容

以下内容的行为与 Claude Code 一致。如果某一行存在限制，该限制会在上文“与 Claude Code 的差异”的对应领域中说明。

### 指令与规则

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 哪些文件属于指令 | `~/.claude/CLAUDE.md`、`~/.claude/rules/**/*.md`，以及项目中的 `CLAUDE.md`、`.claude/CLAUDE.md`、`.claude/rules/**/*.md`、`CLAUDE.local.md` | 相同的文件，按原位置读取 | 完成于 2026-11-17（`80c1279420`） |
| 项目文件的顺序 | 从文件系统顶层一直到工作目录的每个目录 | 顺序相同，并且每个目录内遵循上一行的顺序。在主目录中，`.claude` 是用户自己的配置，不会被再次读取 | 完成于 2026-11-17（`80c1279420`） |
| 文件的呈现方式 | 一个以 `Contents of <path> (<kind>):` 为标题的小节，位于说明这些指令覆盖默认行为的那一行之下 | 相同的标题和相同的那一行 | 完成于 2026-11-17（`80c1279420`） |
| frontmatter 与注释 | 移除 YAML frontmatter 和 HTML 注释块（段落内的注释会保留）；移除后为空的文件会被跳过 | 相同 | 完成于 2026-11-17（`80c1279420`） |
| `@<path>` 引入 | 在引用它的文件之后引入另一个文件（`@./x`、`@~/x`、`@/abs/x` 或 `@x`），沿引用链向下最多四个文件，代码块和行内代码中不生效，且只引入文本类型的文件；这些引入在 `CLAUDE.md`、`CLAUDE.local.md` 以及适用于所有文件的规则中均可使用；项目文件可以引入工作目录下的文件、`~/.claude/CLAUDE.md` 以及用户的任意规则 | 相同；工作目录之外的引入见“与 Claude Code 的差异”，Markdown 文件路径后的逗号或句号见“尚未实现” | 完成于 2026-11-20（`f987126bd2`） |
| 规则的 `paths:` 中的 glob | 采用 Gitignore 语法，用户的规则相对于工作目录，项目的规则相对于包含 `.claude` 的目录；`{a,b}` 会展开，较新版本（2.1.217）对展开数量设有上限；可以是列表或逗号分隔的字符串；格式错误的模式不会造成任何问题（2.1.207） | 相同；展开后会超过 1,024 个 glob 的模式，其分组按字面原样匹配，匹配器无法读取的 glob（`docs/{draft`、`[z-a]`）会被跳过，而该规则的其他 glob 仍然生效 | 完成于 2026-11-21 |
| 哪些规则要等某个文件出现才加载 | 带 `paths:` 的规则（用户的规则，以及从文件系统顶层到工作目录之间每个目录的规则），以及工作目录下各目录中的 `CLAUDE.md`、`.claude/CLAUDE.md`、`CLAUDE.local.md` 和规则；这些规则针对工作目录内的文件，也包括通过符号链接路径访问的文件（2.1.198） | 相同：会解析文件路径中的 `..`；如果解析后的文件不在工作目录下，则按其真实路径比较，两条路径中的符号链接都会被解析。工作目录之上某个目录的规则，也会匹配该目录下其他位置的文件 | 完成于 2026-11-21 |
| 按需显示的文件，在对话被压缩后 | 会被遗忘，下次处理它们覆盖的文件时会再次显示 | 相同 | 完成于 2026-11-20（`f987126bd2`） |
| 按需显示的文件，在恢复会话后 | 不会再次显示（2.1.287） | 相同：恢复或分叉的会话会从其历史记录的标题中读回已经显示过的文件；压缩后，历史记录中只保留此后显示的文件 | 完成于 2026-11-21 |
| 压缩后的项目指令和 `MEMORY.md` | 会再次读取，以便看到本次会话早些时候所做的修改（2.1.311） | 相同：它们会为压缩后重建的上下文再次读取，并在下一次请求时再读一次；如果此后有变化，会重新显示。在后台运行的压缩会保留其开始时读取的内容，直到下一次请求。用户的文件本来就会在每次请求时读取 | 完成于 2026-11-21 |
| 托管指令：`/etc/claude-code`（macOS 上为 `/Library/Application Support/ClaudeCode`）下的 `CLAUDE.md` 和 `.claude/rules` | 最先加载；无法排除 | 相同：每次请求时都在用户的文件之前读取，`claudeMdExcludes` 也不会作用于它们 | 完成于 2026-12-01 |
| 通过 `--add-dir` 添加的目录中的指令文件（`CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD`） | 会加载 | 对于通过 Codex 的 `--add-dir` 添加的目录（以及 Codex 的其他可写根目录）也相同：当该变量已设置时，会读取其中的 `CLAUDE.md`、`.claude/CLAUDE.md` 和无条件规则，不读取 `CLAUDE.local.md` | 完成于 2026-12-01 |
| 位于自身仓库内的 Git worktree（`claude -w`） | 仓库中已提交的 `CLAUDE.md` 以及 worktree 上层的规则会被跳过，因为 worktree 有自己的这些文件；`CLAUDE.local.md` 仍会被读取 | 相同 | 完成于 2026-12-01 |
| `~/.claude/rules` 中文件的顺序 | 每个目录中的条目按名称排序（Node 的 `readdir` 会对它们排序；在 Bun 下则按目录自身的顺序），子文件夹中的文件排在子文件夹所在的位置 | 与 Node 上的 Claude Code 相同 | 完成于 2026-12-01 |
| `InstructionsLoaded` 钩子 | 每加载一个指令文件，就在后台运行一次，其输出会被忽略；`matcher` 与 `load_reason` 匹配：`session_start` 和 `compact` 对应在开始时和压缩后随上下文加载的文件，`include` 对应由 `@` 导入引入的文件，`path_glob_match` 对应因文件匹配其 `paths:` 而加载的规则，`nested_traversal` 对应工作目录下的 `CLAUDE.md`。输入包含 `file_path`、`memory_type`（`User`、`Project`、`Local`、`Managed`）、`load_reason`，以及在适用情况下的 `globs`、`trigger_file_path` 和 `parent_file_path`；`MEMORY.md` 不会被报告 | 相同 | 完成于 2026-12-15 |

### 技能与斜杠命令

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 技能根目录 | `~/.claude/skills/`，以及从工作目录向上到仓库根目录的每一级目录中的 `.claude/skills/` | 在每一级目录中，都有一个用户技能根目录和一个仓库技能根目录；Codex 自己的技能加载器会连同 `~/.agents/skills` 和 `.agents/skills` 一并读取它们 | 完成于 2026-11-17（`80c1279420`） |
| `description` 缺失或为空 | 用正文的第一条非空行代替，去掉其中的标题标记，截断到 100 个字符 | 相同 | 完成于 2026-11-17（`2471894159`） |
| 不含 frontmatter 的 Claude `SKILL.md` | 加载时以文件夹名作为名称，以正文第一条非空行作为描述 | 用户、项目、嵌套目录以及 Claude 插件技能根目录均相同 | 完成于 2026-11-22。**P1** |
| Claude 技能或命令既没有描述，也没有正文 | 使用 `Skill` 或 `Custom command` 作为描述 | Claude 技能与命令加载器中的行为相同 | 完成于 2026-11-22。**P2** |
| `when_to_use` | 与描述一起显示 | 以 ` - <text>` 的形式追加到描述末尾 | 完成于 2026-11-17（`2471894159`） |
| 自定义命令 | `~/.claude/commands/<name>.md`，以及项目的 `.claude/commands/<name>.md`，还有从项目目录到工作目录沿途各级目录中的对应文件 | 由同一个加载器直接作为同名技能加载，因此它们会像技能一样被列出、调用和展开 | 完成于 2026-11-18（`c58a3409c6`） |
| 子目录中的命令 | 按路径命名，各级目录用 `:` 连接（`commands/git/commit.md` 对应 `/git:commit`）；忽略 frontmatter 中的 `name` | 相同 | 完成于 2026-11-18（`c58a3409c6`） |
| 命令子目录中的 `SKILL.md` | 该文件夹本身是一个命令，按文件夹路径命名。该文件夹中的其他 Markdown 文件是它的资源；其下各级文件夹中的文件又会作为命令处理 | 用户、项目和插件的命令目录均相同。例如，`commands/git/audit/SKILL.md` 对应 `/git:audit`，`commands/git/audit/docs/example.md` 对应 `/git:audit:docs:example` | 完成于 2026-11-22。**P1** |
| 插件的命令 | `<plugin>:<name>`，中间包含各级子目录；由清单的 `commands` 单独指定的文件为 `<plugin>:<file name>` | 相同，作为技能加载（`commands/`，或清单中 `commands` 列出的目录和 Markdown 文件） | 已完成（2026-11-19，`3134f1b61a`；2026-11-21） |
| 命令的 frontmatter | 可选；模型看到的是 `description`，没有时则是正文第一行；`disable-model-invocation: true` 会将它从模型的列表中移除 | 相同 | 完成于 2026-11-18（`c58a3409c6`） |
| `/<name> <args>` | 调用技能或命令 | 在 TUI 中，该功能适用于 Codex 列出的任何技能（包括 Claude Code 和 Codex 自身的技能）。输入 `/` 后继续键入名称，斜杠弹出列表会在命令之后列出匹配的技能；按 Enter 或 Tab 可以补全名称。消息按输入原样发送，技能会像 `$<name>` 那样附加 | 完成于 2026-11-17（`0d118bdf09`） |
| `/<name> <args>` 传给模型的内容 | 去掉 frontmatter 的正文；技能是一个目录时，正文开头带有标题 `Base directory for this skill: <dir>` | 相同，前提是技能的 `SKILL.md` 是本机上的文件，且由 Codex 自己将其放入对话；命令文件也会带上该标题，标题中是命令文件所在的目录 | 完成于 2026-11-17（`0d118bdf09`） |
| `$ARGUMENTS`、`$ARGUMENTS[N]`、`$N` | `$ARGUMENTS` 为按输入原样传入的参数；`$ARGUMENTS[N]` 和 `$N` 为第 N 个词，从 0 开始计数，按 shell 拆分单词的方式拆分，并遵循引号规则。较新版本（2.1.210）在没有第 N 个词时，会按原样保留 `$ARGUMENTS[N]` 和 `$N`，因此 `awk` 程序中的 `$1` 或 `$B$2` 会保持不变；较新版本（2.1.233）还会将每个值只代入一次，不会为占位符再次读取它；较新版本（2.1.347）中 `$N` 的形式见“尚未实现” | 相同 | 完成于 2026-11-21 |
| 具名参数 | `$<name>` 是 `arguments` frontmatter 中 `<name>` 所对应位置的词（`arguments` 可以是列表，也可以是用空格分隔的名称）；不存在该位置的词时为空 | 相同 | 完成于 2026-11-17（`0d118bdf09`） |
| frontmatter 值中包含 `: `（例如 `description: Triggers include: X`） | 加上引号并重新读取 frontmatter（2.1.69） | 技能及其 `arguments` 均相同 | 完成于 2026-11-21 |
| 以 UTF-8 字节顺序标记开头的技能、命令或子代理文件 | 较新版本（2.1.239）读取时会将其视为不含该标记 | 相同，规则文件也一样 | 完成于 2026-11-21 |
| 正文中没有占位符 | 参数以 `ARGUMENTS: <args>` 的形式追加；在较新版本（2.1.210）中，当正文中仅有的占位符是 `$ARGUMENTS[N]` 或 `$N`，且不存在第 N 个词时，也会这样追加 | 相同 | 完成于 2026-11-21 |
| `${CLAUDE_SKILL_DIR}` | 技能所在目录 | 相同；当技能以 `$<name>` 的形式被提及时也一样，这种提及会让其余文本保持原样，包括 `$ARGUMENTS` | 完成于 2026-11-17（`0d118bdf09`） |
| 托管技能，以及通过 `--add-dir` 添加的目录中的技能 | 加载 | 相同：托管目录中的 `.claude/skills` 和 `.claude/commands`，以及 Codex 通过 `--add-dir` 添加的目录和其他可写根目录中的 `.claude/skills`，都会像项目中的技能一样加载 | 完成于 2026-12-01 |
| frontmatter 中的 yes 与 no | 较新版本（2.1.218）在技能和插件中，除 `true` 和 `false` 外，还会将 `yes`、`no`、`on`、`off`、`1` 和 `0`（不区分大小写）读取为布尔值 | 相同 | 完成于 2026-12-01 |

### 钩子

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| `hooks` 键 | 事件，每个事件包含若干组，每组由一个 `matcher` 和若干处理程序组成；每个处理程序包含 `type`、`timeout`、`async`、`statusMessage`、`if`，以及该类型所需的字段（`command`；`prompt`、`model`；`url`、`headers`、`allowedEnvVars`） | 由 Codex 的钩子引擎读取，结构相同，来自相同的三个设置文件，另加第四个，即仓库根目录下的 `.claude/settings.local.json`（会话运行在该根目录之下时） | 完成于 2026-11-17（`80c1279420`） |
| `hooks` 下格式有误的条目（处理程序缺少 `command`、`matcher` 不是字符串、事件不是列表） | 会被略过，文件中的其他钩子保留；`timeout` 可取任意正数秒 | 相同，但会给出警告；带小数的 `timeout` 会向上取整为整数秒 | 完成于 2026-11-21 |
| 用户自己的钩子 | 每个钩子都直接运行，不询问 | 每个钩子都直接运行，不出现 Codex 的逐钩子信任提示 | 完成于 2026-11-17（`80c1279420`） |
| `CLAUDE_PROJECT_DIR` | 项目目录 | 工作目录 | 完成于 2026-11-17（`df06fbae01`） |
| 通过 stdin 提供的输入 | 包含 `cwd` 和 `hook_event_name`；工具事件包含 `tool_name`、`tool_input`、`tool_use_id` 和 `tool_response`；`UserPromptSubmit` 包含 `prompt`；`SessionStart` 包含 `source`（`startup`、`resume`、`clear`、`compact`）；`Stop` 包含 `stop_hook_active` 和 `last_assistant_message`；`SubagentStop` 包含 `agent_id`、`agent_type` 和 `agent_transcript_path`；子代理的钩子包含 `agent_id` 和 `agent_type`；`Notification` 包含 `message`、`title` 和 `notification_type` | 相同的字段 | 完成于 2026-11-17（`80c1279420`） |
| JSON 输出 | 用于 `PreToolUse` 的 `hookSpecificOutput.permissionDecision`：`deny` 会拦截，`allow` 不询问直接运行调用，`ask` 会询问，`updatedInput` 则修改调用的输入；`PreToolUse`、`Stop`、`SubagentStop`、`UserPromptSubmit` 和 `PostToolUse` 可用的带 `reason` 的 `decision: "block"`，以及 `PreToolUse` 的旧版 `decision: "approve"`；`SessionStart`、`SubagentStart`、`UserPromptSubmit`、`PreToolUse` 和 `PostToolUse` 可用的 `additionalContext`；`systemMessage`、`continue`、`stopReason` 和 `suppressOutput` | 这些项行为相同。未生效的部分见“尚未实现”。被允许的调用仍会受到设置文件中拒绝规则和询问规则的约束，与 Claude Code 相同。`updatedInput` 会替换整个输入，因此对 `ReadMcpResourceTool` 而言，其中要包含 `server` 和 `uri`；工具无法读取的输入会使调用在工具启动前失败，并且无法更改 `environment_id` 和 MCP 资源调用的 `server` | 完成于 2026-11-20（`f987126bd2`） |
| `PreToolUse`、`PostToolUse` 和 `PermissionRequest` 的 `continue: false` 与 `stopReason` | 该步骤中的工具调用全部完成后，这一轮结束，并且不会运行 `Stop` 钩子。调用仍按钩子的决定执行，`PostToolUse` 钩子不会改动输出，`stopReason` 会显示出来；模型在下一轮会读到 `<event>:<tool> hook stopped continuation: <stopReason>` | 相同 | 完成于 2026-12-15 |
| `PostToolUse`：`updatedToolOutput`，以及用于 MCP 工具的 `updatedMCPToolOutput` | 较新版本（2.1.121）对所有工具都接受 `updatedToolOutput`，Claude 会用它代替工具的输出。对 `Bash`，它的结构与工具输出一致（`stdout`、`stderr`、`interrupted`、`isImage`）；对 MCP 工具，它可以是字符串或内容块 | 相同。以最后一个钩子的值为准 | 完成于 2026-12-15 |
| `PermissionRequest`：与 `allow` 一起使用的 `updatedPermissions` | `addRules`、`replaceRules` 和 `removeRules` 会修改某一种决定（`allow`、`ask` 或 `deny`）的规则，改动可以作用于当前会话，也可以作用于用户、项目或项目本地的设置文件；规则写法与 Claude Code 相同（`Bash(npm test)`，其中 `(` 和 `)` 需要转义），已有的规则不会重复添加。写入时不会运行 `ConfigChange` 钩子 | 相同。会话级规则与项目本地规则的判定方式相同，因此其中的 `allow` 不会让任何调用脱离沙箱 | 完成于 2026-12-15 |
| 普通 stdout | 作为 `SessionStart` 和 `UserPromptSubmit` 的上下文 | 相同 | 完成于 2026-11-17（`80c1279420`） |
| 工具事件 | Claude Code 的工具名称、输入和 `tool_response` | `Bash`、`Read`、`Write`、`Edit`、`Glob`、`Grep`、`WebFetch`、`WebSearch`、`TodoWrite`、`AskUserQuestion`、`Agent` 和 `Skill` 都是工具自身的名称，钩子输入会携带该名称和 Claude Code 的输入（`command`、`timeout`、`description`；`file_path`、`old_string`、`new_string`；……），其中 `Read`、`Write` 和 `Edit` 的 `file_path` 会像 Claude Code 那样转为绝对路径，`PostToolUse` 则会得到 Claude Code 的 `tool_response`（`Bash` 为 `stdout`、`stderr`、`interrupted`；`WebFetch` 为 `bytes`、`code`、`codeText`、`result`、`durationMs`、`url`；`WebSearch` 为 `query`、`results`、`durationSeconds`） | 完成于 2026-11-17（`c14ae9210a`）；绝对路径 `file_path` 于 2026-11-21 完成 |
| 以非零状态码退出的 shell 命令 | 会被视为失败，此时运行 `PostToolUseFailure`，其中 `error` 设为 `Exit code N`，并附带输出；不运行 `PostToolUse` | 设置文件中的钩子行为相同。`additionalContext`，或退出码为 2 时的 stderr，会传给模型 | 完成于 2026-11-17（`df06fbae01`） |
| 运行期间被取消的工具调用 | 不会运行 `PostToolUseFailure` 钩子。中断信息改由工具结果携带 | 相同 | 完成于 2026-11-21 |
| `Notification` 和 `StopFailure` | 在后台运行；其输出会被忽略 | 相同。`matcher` 会匹配 `notification_type`，或匹配错误类型 | 完成于 2026-11-17（`df06fbae01`） |
| `if` | 带 `if` 的处理程序只对其权限规则涵盖的工具调用运行（`PreToolUse`、`PostToolUse`、`PostToolUseFailure`、`PermissionRequest`），绝不会对其他事件运行 | 相同。规则中的工具名与匹配该调用所用的名称比较。对于 Claude Code 支持内容匹配的工具，规则内容按以下方式匹配：`Bash(git *)` 与命令行中的每个简单命令匹配，覆盖拒绝规则能够识别的各种形式（`sudo git push` 和 `"git" push` 都会运行该钩子），也包括嵌套在命令替换、反引号、子 shell、命令组和控制流中的命令，因此 `echo $(date)` 不会运行该钩子（无法拆分的命令，例如带有未闭合引号的命令，会运行钩子）；`Read`、`Edit` 和 `Write` 与 `file_path` 匹配，方式与路径规则相同（工作目录下任意深度的 `.env`、只在顶层的 `src/**`、主目录中的 `~/.ssh/**`、绝对路径 `//etc/**`）；`Glob` 和 `Grep` 与 `pattern` 匹配；其他任何工具的内容都不会匹配 | 完成于 2026-11-19（`358f5dc8ca`）；嵌套命令、词、包装器和路径于 2026-11-21 完成 |
| 设置文件中的 `once` | 不起作用。它只适用于技能 frontmatter 中的钩子 | 不起作用 | 完成于 2026-11-19（`358f5dc8ca`） |
| `type: "prompt"` 和 `type: "agent"`：判定 | 模型会读取处理程序的 `prompt`，用钩子输入替换 `$ARGUMENTS`（如果提示词中没有出现 `$ARGUMENTS`，则把钩子输入以 `ARGUMENTS: ...` 的形式附在提示词之后），然后回答 `{"ok": true}` 或 `{"ok": false, "reason": "..."}`。提示词可以是一个必须成立的条件（“所有单元测试通过”），也可以是一条规定拦截或放行哪些内容的规则（“拦截任何读取 `.env` 文件的 Bash 命令”）。如果回答不是这样的 JSON，或者发生错误、超时（`prompt` 为 30 秒，`agent` 为 60 秒，或使用处理程序自己的 `timeout`），则不会拦截 | 相同。模型会被告知如何解读这两种提示词。未满足的条件在 `PreToolUse` 和 `PostToolUse` 之外的其他事件上会如何处理，见“差异” | 完成于 2026-11-21 |
| `type: "prompt"` 和 `type: "agent"`：在 `PreToolUse` 和 `PostToolUse` 上未满足的条件 | `PreToolUse` 会拒绝该调用，`PostToolUse` 会把原因告诉 Claude。随后，`prompt` 钩子会结束这一轮并显示原因，除非它设置了 `continueOnBlock: true`（较新版本，2.1.139）；`agent` 钩子则让这一轮继续 | 相同 | 完成于 2026-12-15 |
| `type: "http"` | 钩子输入会以 JSON 形式 POST 到 `url`，服务器返回的 JSON 对象（或空响应体）会像命令的 stdout 一样被读取。状态码不在 2xx 范围内的响应、请求失败、响应体不是 JSON 对象以及超时（600 秒，或 `timeout`）都是不会拦截的错误 | 相同 | 完成于 2026-11-19（`57b49d1405`） |
| `type: "http"`：请求头 | `headers` 的值可以引用环境变量（`$NAME`、`${NAME}`），但只有处理程序的 `allowedEnvVars` 中列出的名称才会填入值，否则为空 | 相同 | 完成于 2026-11-19（`57b49d1405`） |
| `type: "http"`：限制 | 设置文件中的 `allowedHttpHookUrls` 和 `httpHookAllowedEnvVars`（多个文件中的列表会合并）会限定任何处理程序可用的 URL 和变量；不跟随重定向；没有为该主机设置代理时，若它解析到私有地址或链路本地地址，就会被拒绝，回环地址除外；`http` 处理程序不会为 `SessionStart` 运行 | 相同 | 完成于 2026-11-19（`57b49d1405`） |
| 已启用插件的钩子 | 运行时不询问 | 对于用户自己的 `~/.claude/settings.json` 启用的插件，行为相同。这些钩子能看到 `CLAUDE_PLUGIN_ROOT`（安装路径）、`CLAUDE_PLUGIN_DATA`、`CLAUDE_PROJECT_DIR` 和 `CLAUDE_CODE_ENTRYPOINT` | 完成于 2026-11-18（`471d20cf39`） |
| 插件钩子文件中的 `http` 处理程序 | 在设置文件 `allowedHttpHookUrls` 和 `httpHookAllowedEnvVars` 的范围内运行 | 对于 Claude Code 插件，行为相同；Codex 插件的钩子文件沿用 Codex 的格式，其中没有 `http` 处理程序 | 完成于 2026-11-21 |
| 事件 | `PreToolUse`、`PostToolUse` 和 `PermissionRequest`（匹配器：工具名称）、`UserPromptSubmit`、`SessionStart`（匹配器：`source`）、`SessionEnd`、`Stop`、`SubagentStart` 和 `SubagentStop`（匹配器：子代理类型）、`PreCompact` 和 `PostCompact`（匹配器：`manual` 或 `auto`） | Codex 自身钩子引擎中的相同事件，在 Codex 中同名的时机运行 | 完成于 2026-11-17（`80c1279420`） |
| 名称形式的 `matcher` | `matcher` 只接受字母、数字、`_`、`-`、空格、`,` 和 `\|`，内容是由 `\|` 或 `,` 分隔的精确名称列表，名称两侧的空格会被忽略（`Edit, Write`、`code-reviewer`、`mcp__brave-search`）；`StopFailure` 仍使用更窄的字符集，即字母、数字、`_` 和 `\|` | 相同 | 完成于 2026-11-21 |
| 命令处理程序的时限 | 600 秒，或该处理程序的 `timeout` | 相同 | 完成于 2026-11-17（`80c1279420`） |
| 把进程留在后台（`some-daemon &`）并让其输出保持打开的命令处理程序 | 会在自身进程退出后不久结束，后台进程继续运行 | 行为相同，会再读取输出 200 毫秒，随后钩子结束，且不会终止该进程 | 完成于 2026-11-21 |
| 同一事件的处理程序 | 并行运行 | 相同 | 完成于 2026-11-17（`80c1279420`） |
| 没有给出原因的拦截（`decision: "block"` 未提供 `reason`，`permissionDecision: "deny"` 未提供 `permissionDecisionReason`） | 会拦截，并以 `Blocked by hook` 作为原因 | 相同 | 完成于 2026-11-20（`f987126bd2`） |
| 钩子 JSON 输出中程序不认识的字段（来自更高版本的字段，或属于其他事件的 `hookSpecificOutput`） | 会被忽略；输出的其余部分仍然有效 | 相同 | 完成于 2026-11-20（`f987126bd2`） |
| 做出不同决定的多个 `PreToolUse` 钩子 | 拦截优先于询问，询问优先于允许 | 相同 | 完成于 2026-11-20（`f987126bd2`） |
| 两个相同的处理程序（命令和 `if` 相同；提示词相同；URL 相同），无论位于设置文件还是同一个插件中 | 只运行一次，保留最后一个 | 相同 | 完成于 2026-11-20（`f987126bd2`） |
| 运行命令处理程序的 shell | `/bin/sh -c`（Windows 上为 Git Bash） | Claude Code 设置文件和插件中的钩子使用 `/bin/sh -c`；Codex 自身的钩子沿用用户的 shell | 完成于 2026-11-20（`f987126bd2`） |
| 命令处理程序从 stdin 获得的内容 | JSON 输入和一个换行符 | 相同 | 完成于 2026-11-20（`f987126bd2`） |
| 退出码既不是 0 也不是 2 的钩子 | 会报错但不拦截，并显示钩子 stderr 的第一行 | 行为相同（`hook exited with code N: <line>`）。`prompt` 或 `agent` 钩子的请求失败或超时时，也会以同样的方式显示其错误 | 完成于 2026-11-21 |
| 会话工作目录已不存在（已删除的 worktree）时，命令处理程序的运行位置 | 在项目目录中运行；否则在主目录中运行 | 相同 | 完成于 2026-11-21 |
| `Elicitation` 和 `ElicitationResult` | 在 MCP 服务器请求用户输入时运行，按服务器名称匹配；`Elicitation` 钩子可以代替用户回答（退出码为 0 时，`hookSpecificOutput.action` 为 `accept` 并带上 `content`，或为 `decline`、`cancel`），此时不会出现对话框，也不会运行 `ElicitationResult` 钩子；`ElicitationResult` 钩子可以修改或拦截用户的回答。退出码 2 或 `"decision": "block"` 表示拒绝，某个钩子的拒绝会优先于另一个钩子的回答 | 相同。Codex 自身的 `openai/userVerification` 请求会传给这些钩子，但不带 `mode` | 完成于 2026-12-01 |
| 来自插件钩子的 `Notification`、`PostToolUseFailure`、`StopFailure`、`CwdChanged`、`ConfigChange`、`Elicitation` 和 `ElicitationResult` | 会运行 | 对于用户启用的插件，无论这些钩子来自其钩子文件还是 manifest，行为相同 | 完成于 2026-12-01 |
| 命令处理程序的 `shell`（`bash`、`powershell`） | 用于选择 shell | 在 macOS 和 Linux 上行为相同。Claude Code 文件中的钩子以 `/bin/sh -c` 运行，在那里 `"bash"` 就是这个意思；`"powershell"` 用于 Windows，而这里的 Codex 不在 Windows 上运行 | 完成于 2026-12-01 |
| `args`（不通过 shell 运行命令） | 较新版本（2.1.139）：`args` 会把命令作为程序启动，并传入这些参数，每个参数按原样传递，`${...}` 占位符会被填入 | 相同 | 完成于 2026-12-01 |
| `prompt` 和 `agent` 处理程序的限制 | 同一事件中最多同时运行 12 个 `prompt` 和 `agent` 处理程序；其余处理程序会随着运行中的处理程序结束而启动，时限从启动时开始计算 | 相同 | 完成于 2026-12-01 |
| `type: "http"`：`headers` 中的 `Content-Length` 和 `Transfer-Encoding` | 较新版本（2.1.326）会忽略它们，长度由请求体决定 | 行为相同。请求中会省略它们 | 完成于 2026-12-01 |
| `type: "http"`：`NO_PROXY` | 对由它排除在代理之外的主机，会再次检查私有地址 | 相同，按 Claude Code 对 `no_proxy` 和 `NO_PROXY` 的规则处理；这类请求不使用代理，直接发往已检查的地址 | 完成于 2026-12-01 |
| 写在插件 manifest 中而不是钩子文件中的 `prompt` 和 `agent` 处理程序以及 `if` | 会运行 | 相同 | 完成于 2026-12-01 |
| `Stop` 和 `SubagentStop` 的 `additionalContext` | 较新版本（2.1.163）：会生效 | 行为相同。文本会传给模型，这一轮继续进行 | 完成于 2026-12-01 |

### Claude 工具集

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| `Bash`、`Read`、`Write`、`Edit`、`Glob`、`Grep`、`WebSearch`、`WebFetch`、`TodoWrite`、`AskUserQuestion`、`Agent` 和 `Skill` 的参数、描述及结果文本 | Claude Code 自身的实现 | 相同，由“各工具的实现方式”一节点名的 Codex 工具之上的封装层生成；其他章节另有说明的参数与文本除外 | 已完成（2026-11-18，`c14ae9210a`、`092e61dcc8`、`5e56c5502a`、`bf914e9b33`） |
| `Bash`：`timeout` | 以毫秒计，默认 2 分钟，最多 10 分钟 | 相同；达到上限时的行为见“与 Claude Code 的差异” | 完成于 2026-11-17（`c14ae9210a`） |
| `Bash`：停止命令 | 被终止的命令（在停止时、Claude Code 退出时，以及在不将命令转入后台的版本中到达超时时）会连同整棵进程树一起终止（tree-kill），因此运行在 `timeout` 或 `setsid` 下的进程也会停止 | 相同；命令因超时被停止时也是如此：先找出该命令的进程组，以及由它派生、并迁入自己的进程组或会话的每个进程，然后再向该进程组发送信号；与 Claude Code 一样，父进程已经退出的进程（守护进程）不会被波及 | 完成于 2026-12-01 |
| `Bash`：结果 | 输出会去除首尾空白；失败的命令会显示 `Exit code N` 及输出；`(Bash completed with no output)` | 相同 | 完成于 2026-11-17（`c14ae9210a`） |
| `Bash`：zsh 下以 `=` 开头的词 | 较新版本（2.1.328）运行命令时会关闭 zsh 的 `EQUALS` 选项，因此 `[ a == b ]` 和 `echo ====` 可以正常工作，而 `=cmd` 不会被展开为命令的路径 | 相同：审批之后，zsh 运行命令时会在命令前加上 `setopt NO_EQUALS`，因此审批提示、命令规则和 TUI 显示的都是原样给出的命令 | 完成于 2026-11-21 |
| `Read`：读取 | 从 1 开始的 `N<TAB>line` 行号；文件在上限内时读取整个文件（未提供 `limit` 时为 256 KB，25,000 个 token）；拒绝读取二进制文件和目录；对空文件和过短文件给出提醒 | 相同 | 完成于 2026-11-17（`c14ae9210a`） |
| `Read`：再次读取未变更文件的同一范围 | 仍会重新读取（较新版本 2.1.317；参考源码返回 `File unchanged since last read`） | 相同 | 完成于 2026-11-17（`c14ae9210a`） |
| `Read`：Notebook | 每个单元格表示为 `<cell id="...">`，并标明其类型或语言，随后是它的输出：文本、图片、错误的回溯信息；超过 10,000 个字符的输出会替换为一条 `jq` 命令；读取到的单元格受 256 KB 和 25,000 个 token 的限制 | 相同；仅对接受图片的模型提供图片 | 完成于 2026-11-20（`897f7f4914`） |
| `Edit`：匹配 | 精确匹配；找不到 `old_string`，或在未指定 `replace_all` 时找到不止一处，都会拒绝 | 相同 | 完成于 2026-11-17（`c14ae9210a`） |
| `Write`、`Edit`：自读取后发生变更的文件 | 会拒绝，除非该文件已被完整读取（或写入）且内容仍然相同，无论其修改时间如何显示；较新版本（2.1.295）还会拒绝内容已变但修改时间未变的文件。该调用中的 `PostToolUse` 钩子写入文件的内容（例如格式化工具）算作由该调用写入。会记住最近使用的 100 个文件，被遗忘的文件必须重新读取 | 相同；仅部分读取的文件，修改时间或大小与原来不同时即视为已变更 | 完成于 2026-11-21 |
| `Glob`：结果 | 按修改时间排序，最旧的在前，保留前 100 个文件并给出截断提示；包含隐藏文件和被忽略的文件；工作目录内的路径会缩短；`No files found`；搜索达到时间限制时，较新版本会说明找到的文件只是部分结果（2.1.317） | 相同 | 完成于 2026-11-18（`092e61dcc8`）；时间限制于 2026-11-21 完成 |
| `Grep`：选项与输出 | `output_mode`、`-i`、`-n`、`-A`、`-B`、`-C`、`context`、`multiline`、`glob`、`type`；`head_limit`（默认 250，0 表示全部）和带分页提示的 `offset`；会搜索隐藏文件，VCS 目录则排除在外，并使用 `--max-columns 500`；`Found N files`、`No files found`（其他模式下为 `No matches found`）、`Found N total occurrences across M files.`；搜索在 20 秒后停止，较新版本会说明届时找到的结果只是部分结果（2.1.317）；较新版本按路径对行和计数排序，使 `offset` 翻页时顺序一致（2.1.327），在每一页统计整个搜索的总数（2.1.208），并在 `offset` 超过最后一条结果时明确说明，而不是报告没有匹配（2.1.210） | 相同 | 完成于 2026-11-18（`092e61dcc8`）；分页和时间限制于 2026-11-21 完成 |
| `WebFetch`：检查与限制 | URL 最多 2000 个字符，不带凭据，且主机名中含点；HTTP 会升级为 HTTPS；同站重定向（添加或移除 `www.`）最多跟随 10 次，其他重定向会被报告；最大 10 MB；HTML 转为 Markdown；交给次级模型的内容为 100,000 个字符，并遵循其提示词中的引用规则；预先批准的主机的 Markdown 页面会原样返回 | 相同 | 完成于 2026-11-18（`5e56c5502a`） |
| `WebFetch`：次级模型没有返回文本 | 较新版本（2.1.321）会让该调用失败，并在错误中说明这一点；此前会把 `No response from model` 作为页面内容返回 | 调用失败，错误信息会建议缩小提示词范围，或通过 `Bash` 运行 `curl` | 完成于 2026-11-21 |
| `WebSearch`：参数 | `query` 至少 2 个字符；`allowed_domains` 或 `blocked_domains`，不能同时提供 | 相同；`allowed_domains` 会作为搜索的域名过滤器发送，`blocked_domains` 则作为 `-site:` 运算符发送 | 完成于 2026-11-18（`5e56c5502a`） |
| `TodoWrite`：检查 | 每一项都包含 `content`、`status` 和 `activeForm`，且两种形式均非空 | 相同；进行中的步骤会显示其 `activeForm` | 完成于 2026-11-18（`bf914e9b33`） |
| `AskUserQuestion`：结构 | 1-4 个问题，每个问题包含 `question`、`header` 和 2-4 个选项；问题和标签均须唯一；答案采用 `"question"="answer"` 的形式，并带有 `user notes:`；不向子代理提供 | 相同 | 完成于 2026-11-18（`bf914e9b33`） |
| `Agent`：类型 | 工具描述会列出每种代理类型及其工具；未知类型会返回 Claude Code 的消息 | 相同；`general-purpose` 是 Codex 的默认角色；`fork` 不在类型列表中 | 完成于 2026-11-18（`bf914e9b33`） |
| `Grep`：ripgrep 失败且没有结果（无效的模式、无法读取的路径） | 从 2.1.208 起会返回 ripgrep 的消息；此前会报告没有匹配 | 会把 ripgrep 的消息告知模型 | 完成于 2026-11-18（`092e61dcc8`） |
| `Edit`：非 UTF-8 文件 | 拒绝 | 相同 | 完成于 2026-11-17（`c14ae9210a`） |
| `Write` 与 `Edit`：写入内容 | `Write` 会按给定内容原样写入；`Edit` 会以它发现的行尾符写回整个文件，较新版本还会保留混用 CRLF 和 LF 的文件中的混合行尾（2.1.339） | 相同：文件采用内容自身的行尾符，且仅在内容本身以换行结尾时才写入末尾换行；如果文件前 4,096 个字符中 CRLF 行尾多于 LF 行尾，`Edit` 会把每一处行尾都写成 CRLF，否则按编辑后的结果写回。写入会经过 Codex 的补丁运行时（审批、沙箱、补丁事件、该轮次的 diff、回退），该运行时会按工具给出的字节写入文件；若文件自读取后发生变更，写入会失败 | 完成于 2026-12-15 |
| `Edit`：空的 `old_string` | 创建文件，或填充一个空文件 | 相同 | 完成于 2026-11-17（`c14ae9210a`） |
| `TodoWrite`：完成状态与钩子载荷 | 只包含已完成项的列表会被清空。钩子会以 `oldTodos` 和 `newTodos` 分别接收旧列表和提交的列表 | Claude 工具包装层会跟踪实时的会话列表，并将可见计划的更新委托出去。全部完成的列表会清空可见计划，并在该次调用中继续作为 `newTodos` 可用 | 完成于 2026-11-22。**P1** |
| 编辑后的诊断信息 | 每当 `Edit` 或 `Write` 改动一个由语言服务器处理的文件时，都会通知该服务器（如有需要则启动它）；在循环的每次请求之前（该轮次的输入之后，以及每轮工具结果之后），服务器已报告但尚未告知模型的内容会以 `<new-diagnostics>` 的形式加入 `<system-reminder>`，其中仅包含该文件自上次编辑以来尚未告知过的诊断，最严重的在前，每个文件最多 10 条、每次最多 30 条，不等待任何结果；仅在主会话中，且仅在提供 `Bash` 时生效；`diagnostics: false` 会关闭某个服务器的诊断 | 相同；消息会在轮次循环的每次请求之前记录 | 完成于 2026-11-30 |
| 编辑后的诊断信息：用户看到的内容 | 对话记录中会显示 `Found N new diagnostic issues`，诊断信息通过 Ctrl+O 显示 | 聊天中会显示同一行；诊断信息位于对话记录浮层（Ctrl+T）中 | 完成于 2026-11-30 |
| `LSP`：提供方式 | 延迟提供：声明语言服务器后，通过 `ToolSearch` 查找；关闭工具搜索时直接加载 | 相同；模型具备工具搜索能力时通过 Codex 的工具搜索提供，否则直接提供 | 完成于 2026-11-30 |
| `LSP`：服务器发起的请求 | `workspace/configuration` 会以空设置作答；其他任何请求都会以客户端不具备该方法为由拒绝 | 相同 | 完成于 2026-11-30 |
| `Read`、`Edit`、`Glob`、`Grep`：不存在的路径 | 会提示一个相似的路径（`Did you mean ...?`） | 相同：当模型省略了目录时，提示工作目录下的该路径；否则对 `Read` 和 `Edit` 提示同名但扩展名不同的文件；仅在本地执行器上生效 | 完成于 2026-12-01 |
| 对 Notebook 使用 `Edit` | 拒绝，改用 `NotebookEdit` | 相同 | 完成于 2026-12-01 |
| 在 Plan 模式之外使用 `AskUserQuestion` | 在所有权限模式下都会提问 | 相同；在用户可选的两种模式（Default 和 Plan）下均如此 | 完成于 2026-12-01 |
| `Bash`：哪些退出码算失败 | 除 0 以外的退出码，但 `grep`、`rg`、`find`、`diff`、`test` 和 `[` 的退出码 1 除外，它算作结果 | 相同；由命令中的最后一个程序决定，带 `&&` 的命令按通常方式解析 | 完成于 2026-12-01 |
| `Read`：非 UTF-8 文本 | 带字节顺序标记的 UTF-16 会被读取 | 相同：以 UTF-16 字节顺序标记开头的文件按 UTF-16 读取；其他文本按 UTF-8 读取，无法解码的部分用替换字符代替 | 完成于 2026-12-01 |
| `Write`、`Edit`：钩子的 `tool_response` | 以 `structuredPatch` 的形式包含变更 | 相同：带三行上下文的逐行 diff 的差异块，新文件则为空 | 完成于 2026-12-01 |
| `Grep`：文件顺序 | 最新的在前，修改时间相同的文件按名称排序 | 相同：ripgrep 会在所有线程上搜索，之后按修改时间和名称对文件排序 | 完成于 2026-12-01 |
| `Bash`：后台命令结束 | 命令结束时，模型会收到通知 | 相同：模型会收到带有该命令退出码的 `<background_command_notification>`，空闲会话会据此继续运行（Codex 的 `wake_on_agent_messages` 功能，默认开启） | 完成于 2026-11-19（`6363eace6b`） |
| `BASH_DEFAULT_TIMEOUT_MS`、`BASH_MAX_TIMEOUT_MS`、`CLAUDE_CODE_FILE_READ_MAX_OUTPUT_TOKENS` | 会被读取 | 相同，从设置文件的 `env` 和环境变量中读取；带单位书写的值见“尚未实现” | 完成于 2026-12-01 |
| 会话以子代理身份运行（`--agent`）时，该子代理的 `tools` 中的 `Agent(type, ...)` | 只提供并允许启动列出的代理类型（fork 除外）；其他类型会被拒绝，并返回 `Agent type '<type>' not found. Available agents: ...`。单独使用 `Agent` 时允许所有类型，并且该列表只对会话自身的代理生效 | 相同 | 完成于 2026-12-15 |

### 权限规则

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 来源 | `~/.claude/settings.json`、`.claude/settings.json` 和 `.claude/settings.local.json` 中的 `permissions.allow`、`ask` 和 `deny` | 相同的三个文件 | 完成于 2026-11-18（`6c5d824b9f`） |
| 优先级 | deny 优先于 ask，ask 优先于 allow；针对整个工具（`Bash`、`WebSearch`）的规则在检查 deny 和 ask 时最先查看，在检查 allow 时最后查看 | 相同 | 完成于 2026-11-18（`6c5d824b9f`） |
| 被整体拒绝的工具（`WebSearch`、`mcp__<server>`、`mcp__<server>__*`、`mcp__<server>__<tool>`） | 完全不向模型提供 | 相同：该工具会从提供给模型的工具中移除，MCP 工具也不例外；带内容的 deny 规则（`Bash(rm *)`）不会移除任何工具，拒绝 `Bash` 时，`Glob` 和 `Grep` 仍然保留。会话运行期间写入的规则会立即拒绝该工具的调用，并在下一个上下文窗口开始时（压缩后，或下一个会话中）将该工具从提供给模型的工具中移除，从而让其间的请求保留已缓存的前缀（[提示缓存](prompt-cache.md)） | 完成于 2026-11-21；时机部分于 2026-12-09 完成 |
| `Bash(...)` | 精确命令；旧式前缀 `npm run:*`（该词本身，或后跟一个空格，也可出现在裸 `xargs` 之后；但较新版本对 `rm`、`sed` 等命令除外，参见“与 Claude Code 的差异”中的“Exec 包装器、`find` 动作和 `xargs`”）；或带 `*` 通配符的模式（`git * main`；`\*` 表示字面星号；末尾的单个 ` *` 也匹配裸命令） | 相同 | 完成于 2026-11-18（`6c5d824b9f`） |
| 复合命令 | 在引号外按 `&&`、`\|\|`、`;`、`\|`、`\|&`、`&` 和换行拆分，heredoc 主体除外，`cd <working directory>` 这一部分会被丢弃。任一部分命中 deny 或 ask 规则，就由该规则决定整条命令；allow 规则只有在每个部分都被允许（或整条命令命中一条精确规则）时才允许整条命令。deny 和 ask 规则还会检查嵌套在命令替换和进程替换、反引号、子 shell、命令组以及 `if`、`for`、`while` 和 `case` 主体中的命令（`echo "$(git clean -f)"` 会命中 `Bash(git clean *)`） | 相同 | 完成于 2026-11-18（`6c5d824b9f`）；嵌套命令于 2026-11-21 完成 |
| 匹配前丢弃的内容 | 指向普通文件的输出重定向、安全变量赋值（`LANG=C`、`NODE_ENV=...`，即 Claude Code 保留的那份列表），以及位于开头的包装器 `timeout`、`time`、`nice`、`stdbuf`、`nohup`，内置命令 `command`（不含 `command -v`）和 `builtin`，还有 zsh 的 `noglob`；单词之间的多余空白按一个空格计。deny 和 ask 规则会丢弃任何变量赋值，无论其值是什么（`TZ="$HOME" rm`），按 shell 的方式解析带引号和转义的单词（`"rm"`、`\rm`），还会穿透 `!`、`sudo`、`doas`、`env`、`exec`、`watch`、`ionice`、`setsid` 和 `flock` 及其选项继续检查 | 相同 | 完成于 2026-11-18（`6c5d824b9f`）；单词和包装器部分于 2026-11-21 完成 |
| 命令 allow 规则的限制 | 前缀或通配符 allow 规则绝不匹配仍像复合命令的部分 | 相同 | 完成于 2026-11-18（`6c5d824b9f`） |
| `Read(...)` 和 `Edit(...)` | 采用 gitignore 模式，比较时不区分大小写。`//path` 是绝对路径，`~/path` 位于主目录，`/path` 相对于设置文件的根目录（对用户文件而言是 `~/.claude`），其他形式（`*.env`、`./src/**`）相对于工作目录，不含斜杠的模式可在任意深度匹配。`dir/**` 覆盖该目录及其中的所有内容。在 allow 规则中，单个目录（`Edit(src/**)`）只匹配顶层（`<cwd>/src`，较新版本 2.1.214），在 deny 或 ask 规则中则可匹配任意深度。`/**`、`~/**` 和 `//**` 覆盖其锚点下的所有内容 | 相同 | 完成于 2026-11-18（`6c5d824b9f`）；锚点部分于 2026-11-21 完成 |
| 不是可用 glob 的 `Read(...)` 或 `Edit(...)` 模式 | 在较新版本（2.1.260）中，deny 或 ask 规则会保护其字面写出的路径；allow 规则不会允许任何内容 | 相同，并且日志中会指明该规则。哪些模式会失败由模式库决定。在这里，未闭合的 `[` 按字面处理，而未闭合的 `{`、单独的 `}` 或反向范围（`[z-a]`）则会失败 | 完成于 2026-11-21 |
| 路径规则管辖哪些工具 | `Read` 规则管辖 `Read`、`Glob` 和 `Grep`，`Glob` 和 `Grep` 会排除 `Read` deny 规则覆盖的文件；`Edit` 规则管辖 `Edit` 和 `Write`（带路径的 `Write(...)` 规则不起作用）；`Edit` allow 规则也会允许读取 | 相同；deny 规则覆盖的文件会被 ripgrep glob 排除（比较时不区分大小写），随后搜索会在被搜索的目录中进行 | 完成于 2026-11-18（`6c5d824b9f`）。`Glob` 和 `Grep` 会在搜索前将相关的 `Read` 排除项传给 ripgrep |
| `WebFetch(domain:<host>)` | URL 主机名，先去掉末尾的点，再以不区分大小写的方式比较 | 相同 | 完成于 2026-11-18（`6c5d824b9f`） |
| 带 `*` 的 `WebFetch(domain:...)` 规则 | `*.example.com` 覆盖子域名，`*` 覆盖所有主机，其他星号仅匹配单个标签 | Claude 的 WebFetch 工具也是如此。deny 规则仍然优先于 ask 和 allow | 完成于 2026-11-22。**P0** |
| `mcp__<server>__<tool>`、`mcp__<server>`、`mcp__<server>__*` | 一个 MCP 工具，或某个服务器的全部工具 | 相同；Codex 的 MCP 工具也按相同的名称检查。名称中含有 `__` 的服务器有所不同（见“与 Claude Code 的差异”） | 完成于 2026-11-18（`6c5d824b9f`） |
| `Agent(<type>)` 用作 deny 规则，`Task` 视为 `Agent` | 该类型会被拒绝 | 作出相同的决定，并采用该层自己的拒绝文本 | 完成于 2026-11-18（`4e25eb7045`） |
| 被拒绝的调用 | 模型会收到拒绝消息（`Permission to use Bash with command ... has been denied.`、`Permission to read ... has been denied.`、……） | 相同的文本 | 完成于 2026-11-18（`6c5d824b9f`） |
| 无人可询问时的 `ask` | 在无人参与的会话中，该调用不经询问直接失败 | 审批策略无法询问时，该调用会被拒绝（`never`，或未启用规则审批的 `granular`）；在 Full Access 下仍会向人发出询问（见“与 Claude Code 的差异”） | 完成于 2026-11-18（`6c5d824b9f`） |
| `Agent(<type>)` | 仅作为 deny 规则有效，会移除该类型；作为 allow 或 ask 规则时不起作用 | 相同 | 完成于 2026-12-01 |

### 设置、子代理和 MCP 服务器

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 设置文件中的 `env` | 依次读取用户文件、项目文件和本地文件，后读的文件优先 | 顺序相同 | 完成于 2026-11-17（`80c1279420`） |
| 从子目录访问仓库根目录的 `.claude/settings.local.json` | 较新版本（2.1.211）将本地文件放在 Git 仓库根目录（在链接工作树中则是主检出的根目录），并从其下任意目录读取，同时也会读取较早版本留在工作目录中的文件；如果根目录文件和工作目录文件都设置了同一个键，则以根目录的文件为准；两者的权限规则都生效；`/path` 规则仍以工作目录为起点。在仓库之外、根目录是用户主目录、Windows 上，以及根目录或其 `.git`、`.claude` 不属于用户时，该文件只保留在工作目录中。`.claude/settings.json` 仅从工作目录读取 | 相同，适用于本 fork 读取的设置文件的所有部分：钩子、`env`、`effortLevel`、权限规则、已启用的插件、MCP 审批和自动记忆 | 完成于 2026-11-21 |
| 子代理文件 | `~/.claude/agents/**/*.md` 和 `.claude/agents/**/*.md`，frontmatter 中带有 `name` 和 `description`，正文作为提示词；项目级文件优先于用户级文件。项目级文件会在从工作目录到仓库根目录的各级目录中查找（仓库之外则查找到用户主目录），以最近的一级为准；链接工作树没有 `.claude/agents` 时，使用其主检出中的文件 | 相同；标记为不受信任的项目不提供任何子代理文件（见“尚未实现”） | 完成于 2026-11-17（`80c1279420`）；不受信任的项目完成于 2026-11-21；工作目录以上的目录完成于 2026-11-21 |
| agents 目录中的其他 Markdown 文件（README、笔记） | 直接跳过，不发出警告；没有 `name`（或没有 `description`）的文件不视为子代理 | 相同。此类文件只会在调试日志中记录 | 完成于 2026-11-21 |
| 不是合法 YAML 的子代理 frontmatter | 如果某个值包含 `: ` 或被 YAML 视为语法的其他字符，就为该值加上引号并重新读取 frontmatter，因此 `description: Use this agent when: ...` 可以正常加载；裸数字或布尔值（`name: 3000`）按文本处理（2.1.47） | 相同。本身即为合法 YAML 的值（如 `[a, b]` 这样的列表）保持不加引号 | 完成于 2026-11-21 |
| 子代理的 `tools` 列表 | 未设置或为 `*` 时，子代理可以使用所有工具；为空时不能使用任何工具；`disallowedTools` 中列出的工具会被移除，其中 `Bash(git *)` 会移除整个 `Bash`；`Task` 视为 `Agent`；整个 MCP 服务器写作 `mcp__<server>` 或 `mcp__<server>__*`（即所有名称以 `mcp__<server>__` 开头的工具），`disallowedTools` 可以用 `mcp__*` 移除所有 MCP 工具 | 相同。每次构建代理的工具集时，都会从子代理文件读取该列表，并在加入 MCP 工具和动态工具之后应用 | 完成于 2026-11-18（`bf914e9b33`）；整个 MCP 服务器完成于 2026-11-21 |
| 插件中的代理 | 写作 `<plugin>:<name>`，两者之间带有代理目录的子目录；`name` 默认为文件名，`description` 默认为 `Agent from <plugin> plugin`；正文可以使用 `${CLAUDE_PLUGIN_ROOT}` 和 `${user_config.KEY}`（敏感选项只给出名称，不显示值）；同名的用户级或项目级代理优先 | 相同，以角色的形式提供 | 完成于 2026-11-19（`4ff3147125`） |
| 用户的 MCP 服务器 | `~/.claude.json` 中的 `mcpServers` | 相同 | 完成于 2026-11-17（`80c1279420`） |
| 项目的 MCP 服务器 | 读取工作目录及其各级上级目录中的 `.mcp.json` 文件（文件系统根目录除外），越近的目录优先；其中的服务器只有经 `enabledMcpjsonServers` 或 `enableAllProjectMcpServers` 批准，且未列入 `disabledMcpjsonServers` 时才会启用；随后是 `~/.claude.json` 为该项目保留的服务器，这些服务器优先；在 `/mcp` 中关闭的服务器（即 `~/.claude.json` 中该项目条目的 `disabledMcpServers`）会被排除。项目条目取自仓库的主检出；在链接工作树中，如果其 `.git` 文件具有 `git worktree add` 生成的形态，也是如此 | 相同 | 完成于 2026-11-20（`f987126bd2`）；链接工作树完成于 2026-11-21 |
| 服务器声明中的变量 | `command`、`args`、`env`、`url` 和 `headers` 中的 `${VAR}` 与 `${VAR:-default}` 会展开；未设置且没有默认值的变量保持原样 | 相同 | 完成于 2026-11-17（`80c1279420`） |
| 远程服务器的 `headers` | 随发往该服务器的每个请求一起发送 | 相同。它们会成为服务器的 `http_headers`，适用于 `~/.claude.json`、`.mcp.json` 和 Claude Code 插件中的服务器 | 完成于 2026-11-21 |
| 服务器的 `timeout` | 该服务器每次工具调用的时限，单位为毫秒；小于 1000 的值会被忽略 | 相同。它会成为服务器的 `tool_timeout_sec`。未设置时适用的规则见“与 Claude Code 的差异” | 完成于 2026-11-21 |
| `MCP_TIMEOUT`、`MCP_TOOL_TIMEOUT` | 分别表示服务器启动所允许的时长，以及未设置自身 `timeout` 的服务器每次工具调用所允许的时长，单位均为毫秒（未设置、为零或非数值时保留默认值；带单位的值见“尚未实现”）；取值来自环境变量，设置文件中的 `env` 会追加到该环境中 | 对 `~/.claude.json`、`.mcp.json` 和 Claude Code 插件中的服务器同样适用。如果服务器声明中既未设置 `startup_timeout_sec`，也未设置 `tool_timeout_sec`，这两个变量会分别成为服务器的 `startup_timeout_sec` 和 `tool_timeout_sec`；设置文件的 `env`（项目级 `env` 在 Codex 信任该项目后生效）优先于 Codex 自身的环境。Codex 自身的服务器保留原有配置 | 完成于 2026-11-21 |
| 设置文件、`~/.claude.json` 和 `.mcp.json` 的读取方式 | 忽略开头的 UTF-8 字节顺序标记；`.mcp.json` 如果是 FIFO 或指向设备的链接，则不读取（2.1.257） | 相同。非普通文件视为缺失，并在日志中给出警告；超过 16 MiB 的文件则会报错 | 完成于 2026-11-21 |
| 会话的运行位置 | 在 `claude` 进程中运行，并随该进程一起结束；只有明确要求时（`claude --bg`）才运行后台会话 | 相同。在 TUI 中运行，并随 TUI 结束。`jjcn --daemon` 会在 Codex 的共享后台服务器中运行会话，该服务器的生命周期长于 TUI；`jjcn agents` 列出该服务器中的会话 | 完成于 2026-12-01 |
| 托管子代理，以及通过 `--add-dir` 添加的目录中的子代理 | 会加载：托管目录的 `.claude/agents` 优先于项目的 `.claude/agents`；添加目录的 `.claude/agents` 与项目的并列 | 相同。托管子代理优先于项目子代理；通过 Codex 的 `--add-dir` 添加的目录（及其其他可写根目录）中的子代理高于用户级、低于项目级；Codex 自身的角色仍然优先 | 完成于 2026-12-01 |
| 正文为空的子代理文件 | 接受 | 相同。该代理没有自己的指令 | 完成于 2026-12-01 |
| 启用和停用 fork 子代理（`CLAUDE_CODE_FORK_SUBAGENT`） | 较新版本（2.1.117、2.1.121；从 2.1.302 起默认开启）中，除非该变量为 `0`（或其他假值），否则 fork 模式处于开启状态；开启期间，`Agent` 接受 `subagent_type: "fork"`，即调用方及其完整对话的副本。无论开启还是关闭，`context: fork` 技能都照原样运行 | 相同，可从设置文件的 `env` 和环境变量中设置。值为假值（`0`、`false`、`no`、`off`）时，描述中完全不提 fork，`fork` 也被视为未知的代理类型 | 完成于 2026-12-15 |
| 子代理的名称 | 较新版本会拒绝长度超过 256 个字符的名称（2.1.292），也会拒绝名称中含有 `:` 的代理文件，`:` 留给插件的命名空间使用（2.1.218） | 相同。此类文件会被跳过，并在日志中给出警告 | 完成于 2026-12-01 |
| 名为 `workspace` 的 MCP 服务器 | 较新版本（2.1.128）中，该名称被保留，该服务器会被跳过 | 相同，并在日志中给出警告 | 完成于 2026-12-01 |
| 子代理自己的记忆（`memory: user`、`project` 或 `local`） | 自动记忆开启时，子代理拥有独立目录，该目录在子代理启动时创建：`user` 对应记忆根目录（`~/.claude` 或 `CLAUDE_CODE_REMOTE_MEMORY_DIR`）下的 `agent-memory/<name>/`，`project` 对应 `.claude/agent-memory/<name>/`，`local` 对应 `.claude/agent-memory-local/<name>/`（设置了 `CLAUDE_CODE_REMOTE_MEMORY_DIR` 时位于其下）；以 `Persistent Agent Memory` 为标题的自动记忆指令及其 `MEMORY.md` 附在提示词之后，`tools` 列表会增加 `Write`、`Edit` 和 `Read`。其他值会被忽略 | 相同，适用于从该子代理启动的代理以及作为该子代理运行的会话；该目录在沙箱中可写 | 完成于 2026-12-15 |
| `alwaysLoad`、工具的 `_meta["anthropic/alwaysLoad"]` 和 `_meta["anthropic/maxResultSizeChars"]` | 较新版本中，服务器的 `alwaysLoad: true` 会让工具搜索不延迟加载其工具，`false` 则让所有工具都被延迟加载（2.1.121）；工具的 `anthropic/alwaysLoad: true` 会使其提前加载，除非其所在服务器延迟加载所有工具；`false` 则会让服务器提前加载的插件工具保持延迟加载；工具的 `anthropic/maxResultSizeChars` 允许不超过该字符数（最多 500,000 个字符）的文本结果完整通过，取代 token 上限（2.1.91） | 相同，适用于 `~/.claude.json`、`.mcp.json` 和 Claude Code 插件中的服务器；`config.toml` 中服务器的 `omit_tools_from` 优先于 `alwaysLoad` | 完成于 2026-12-15 |

### 自动记忆

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 目录 | `~/.claude/projects/<project>/memory/`，其中 `<project>` 是 Git 仓库主检出（或工作目录）的路径，除字母和数字外的每个字符都替换为 `-`；链接工作树的 `.git` 文件只有具有 `git worktree add` 所生成的形态时，才会指向主检出 | 使用同一目录，因此一个工具保存的记忆可由另一个工具调取。该目录在加载会话配置时创建 | 完成于 2026-11-17（`34b9401100`）；工作树检查完成于 2026-11-21 |
| 移动目录 | 在 `~/.claude/settings.json` 或项目的 `.claude/settings.local.json` 中设置 `autoMemoryDirectory`（绝对路径，或以 `~/` 开头），而非项目的共享文件 `.claude/settings.json`（较新版本在受信任的文件夹中也接受该文件）；`CLAUDE_COWORK_MEMORY_PATH_OVERRIDE` 直接指定目录本身；`CLAUDE_CODE_REMOTE_MEMORY_DIR` 在其路径中代表 `~/.claude` | 相同，与参考源码中的实现一致 | 完成于 2026-11-17（`34b9401100`） |
| 指令 | 内容包括：四类记忆；每条记忆一个文件，frontmatter 中包含 `name`、`description` 和 `type`；`MEMORY.md` 中有一行指向该记忆；不应保存的内容；何时读取记忆以及应在多大程度上信任它。`CLAUDE_COWORK_MEMORY_EXTRA_GUIDELINES` 的内容会追加在后面 | 使用 Claude Code 自己的文本，并填入目录 | 完成于 2026-11-17（`34b9401100`） |
| 索引 | `MEMORY.md` 会被截断至 200 行和 25,000 个字符，截断时附带一行警告；较新版本中，不可见字符会被清除，模仿 Claude Code 自身标记的标签会被转义（2.1.284） | 相同，但以字节计数；零宽字符和双向控制字符会被移除，Codex 或 Claude Code 自身包装器的标签（`</INSTRUCTIONS>`、`<environment_context>`、`<system-reminder>`）中的 `<` 会变成 `&lt;` | 完成于 2026-11-21 |
| 关闭自动记忆 | `CLAUDE_CODE_DISABLE_AUTO_MEMORY` 为 `1` 或 `true`（为 `0` 或 `false` 时，无论设置如何都会开启自动记忆）；设置了 `CLAUDE_CODE_SIMPLE`；在网页上使用 Claude Code 且未设置 `CLAUDE_CODE_REMOTE_MEMORY_DIR`；设置 `autoMemoryEnabled` 的最后一个设置文件将其设为 `false` | 相同。变量先从设置文件的 `env` 中获取，再取自 Codex 自身的环境。关闭时，指令和索引都不会显示，也不会将任何内容设为可写 | 完成于 2026-11-17（`34b9401100`） |
| Claude Code 配置迁移后的自动记忆 | 以 `CLAUDE_CONFIG_DIR` 启动时，使用 `CLAUDE_CONFIG_DIR/projects/<project>/memory`。启动时有效的 `CLAUDE_CODE_PROJECT_DIR_NAME` 用于提供项目目录名 | 共享的自动记忆目录同样如此 | 完成于 2026-11-22。**P0。** |
| 会话期间权限变更后的记忆目录 | 仍然可写 | 相同。在要求允许的情况下，会话期间选择的权限配置（`/permissions`）会像会话启动时的配置一样，让该目录可写 | 完成于 2026-12-01 |

### 插件

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 已安装哪些插件 | `~/.claude/plugins/installed_plugins.json`；无论作用域如何，插件都从为其记录的第一条安装的 `installPath` 读取 | 相同 | 完成于 2026-11-18（`471d20cf39`） |
| 启用哪些插件 | `~/.claude/settings.json`、项目的 `.claude/settings.json` 和 `.claude/settings.local.json` 中的 `enabledPlugins`，按此顺序合并，对于某个 `<plugin>@<marketplace>` ID，以排在后面的文件中的值为准；只有值为 `true` 才会启用 | 相同。已启用但未安装的 ID 会在启动时报告 | 完成于 2026-11-18（`471d20cf39`） |
| 插件提供的内容 | 以 `<plugin>:<skill>` 形式提供的技能，以及命令、代理、MCP 服务器和钩子 | 相同的组件，由 Codex 的插件加载器从安装路径加载 | 完成于 2026-11-19（`471d20cf39`）、`c58a3409c6`、`3134f1b61a`、`4ff3147125` |
| `${CLAUDE_PLUGIN_ROOT}` | 插件的安装路径，会在钩子、MCP 和 LSP 声明以及技能、命令和代理的正文中填充，也会设置到钩子以及 MCP 和 LSP 服务器的环境中（服务器自身的 `env` 优先） | 相同 | 完成于 2026-11-18（`471d20cf39`），2026-11-21 |
| `${CLAUDE_PLUGIN_DATA}` | 插件的数据目录，当有地方引用它时创建；填充和设置的位置与 `${CLAUDE_PLUGIN_ROOT}` 相同 | 相同，只是使用 Codex 为该插件保留的目录 `$CODEX_HOME/plugins/data/<plugin>-<marketplace>`（参见“尚未实现”），其钩子也能看到该目录 | 完成于 2026-11-21 |
| `userConfig`：值的存放位置 | 普通值位于设置的 `pluginConfigs.<plugin id>.options` 下，标记为 `sensitive` 的值位于安全存储中 | 普通值来自 `~/.claude/settings.json`，敏感值来自 `~/.claude/.credentials.json` 的 `pluginSecrets.<plugin id>` | 完成于 2026-11-19（`4ff3147125`） |
| `userConfig`：`${user_config.KEY}` | 会在 MCP 服务器声明以及技能、命令和代理的正文中填充（敏感选项只给出名称，不显示值），参考源码中还会在钩子命令里填充（较新版本在钩子的 shell 命令中拒绝使用它，要求在那里改用 `CLAUDE_PLUGIN_OPTION_<KEY>`） | 以上各处都会填充 | 完成于 2026-11-19（`4ff3147125`），2026-11-21 |
| `userConfig`：`CLAUDE_PLUGIN_OPTION_<KEY>` | 出现在插件钩子的环境中，键名转为大写，字母、数字和 `_` 以外的字符都替换为 `_` | 相同 | 完成于 2026-11-19（`4ff3147125`） |
| 清单的 `agents` 列表 | 代替 `agents/`；它单独指定的 Markdown 文件就是代理 `<plugin>:<name>` | 相同，适用于其中列出的目录和文件 | 完成于 2026-11-20（`f987126bd2`），2026-11-21 |
| 清单的 `hooks` 和 `mcpServers` | 与先加载的 `hooks/hooks.json` 和 `.mcp.json` 合并：之后按顺序处理每个条目，条目可以是指向另一个文件的路径，也可以是内联映射，二者可混在同一个列表中；已加载过的钩子文件不会再次加载，后声明的服务器会替换同名服务器 | 相同；其中的 MCP 捆绑包不会加载（参见“尚未实现”） | 完成于 2026-11-21 |
| frontmatter 中 `name` 已经以 `<plugin>:` 开头的插件技能 | 较新版本（2.1.246）不会再次添加前缀：插件 `acme` 中的 `name: acme:review` 就是 `/acme:review` | 相同 | 完成于 2026-11-21 |
| 清单的 `skills` 列表 | 会向 `skills/` 文件夹补充内容，仍会扫描该文件夹（较新版本 2.1.136 已不再让该列表隐藏 `skills/`） | 相同 | 完成于 2026-11-21 |
| 以 UTF-8 字节顺序标记开头的 `plugin.json` | 会当作没有该标记来读取（较新版本 2.1.246 在安装时也会这样处理） | 相同 | 完成于 2026-11-21 |
| 项目的设置及其启用的插件 | 文件夹受信任后才计入 | 在 Codex 信任的项目中计入；在其他位置，这些设置可以关闭插件，但不能开启插件 | 完成于 2026-11-20（`f987126bd2`） |
| 插件的 LSP 服务器（`lspServers`、`.lsp.json`） | 会启动；它们在编辑后为模型提供诊断，并提供 `LSP` 工具 | 相同（参见“Claude 工具集”）。会为服务器设置 `CLAUDE_PLUGIN_ROOT`、`CLAUDE_PLUGIN_DATA` 和 `CLAUDE_PROJECT_DIR`，并在 `command`、`args`、`env` 和 `workspaceFolder` 中填充 `${CLAUDE_PLUGIN_ROOT}`、`${CLAUDE_PLUGIN_DATA}`、`${user_config.<key>}` 和 `${VAR}` | 完成于 2026-11-30 |
| 插件的 `bin/` 位于命令的路径中 | 插件启用期间，其中的文件位于 `Bash` 工具的 `PATH` 中 | 相同：Codex 使用的每个 Claude Code 插件的 `bin/`，都排在模型运行的命令的 `PATH` 最前面 | 完成于 2026-12-01 |
| 根目录就是其技能的插件：根目录下有 `SKILL.md`，并且没有 `skills/`，也没有 `"skills": "./"` 或 `"."` | 较新版本（2.1.94、2.1.142、2.1.221）会加载它，使用其 frontmatter 中的 `name` | 相同 | 完成于 2026-12-01 |
| 插件 MCP 服务器的名称 | `plugin:<plugin>:<server>`：工具名为 `mcp__plugin_<plugin>_<server>__<tool>`，权限规则和钩子匹配器也这样称呼服务器 | 相同，名称中的字符会按“与 Claude Code 的差异”中“MCP 工具的名称”一节所述替换为 `_`。`config.toml` 中该插件的设置（`plugins."<PLUGIN>@<MARKETPLACE>".mcp_servers.<SERVER>`）和 requirements 则按服务器文件中的名称来称呼服务器 | 完成于 2026-12-15 |

## 尚未实现

本程序缺少的 Claude Code 功能。第三列给出它目前最接近的实现。

### 指令与规则

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `/memory` | 列出指令和记忆文件并打开它们；开启或关闭自动记忆 | 没有。最接近的是 Codex 的 `/memories`，该命令管理的是 Codex 自己的记忆 | **留给 jjcn。** | **部分目标。** 用一个命令列出并打开已加载的指令和记忆文件，并切换自动记忆。 |
| `/init` | 为项目写入 `CLAUDE.md` | Codex 的 `/init` 写入 `AGENTS.md` | **留给 jjcn。** | **完整目标。** 让 Claude 风格的 `/init` 使用项目设置流程写入 CLAUDE.md。 |
| Markdown 文件的 `@<path>` 包含项后紧跟的逗号或句号 | 较新版本（2.1.339）不把它算作路径的一部分，因此 `@notes.md,` 会包含 `notes.md` | 会被当作路径的一部分：找不到该文件，不会包含任何内容 | **留给 jjcn。** | **完整目标。** 把 Markdown 包含项路径末尾的逗号或句号排除在路径之外。 |

### 技能与斜杠命令

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 在前一次调用仍在运行或由计划任务调用时，`context: fork` 技能的 `background` | 等待结果 | 在后台运行 | **留给 jjcn。** | **部分目标。** 跟踪正在运行的 fork 技能，并等待已在运行的那个。 |
| 终端界面之外的 `/<name> <args>` | 在 `claude -p` 中也可用，适用于用户可以调用的技能 | 这是 TUI 的功能。`jjcn exec` 和其他客户端通过 `$<name>` 附加技能，并且只有当它们像 TUI 那样，把文本连同技能一起作为结构化技能输入发送时，才会获得展开结果 | **留给 jjcn。** | **部分目标。** 作为 Claude CLI 接口的一部分，在非交互式 CLI 输入中展开斜杠技能和参数。 |
| 技能文本中的 `@<file>` | 调用技能时会附加该文件 | 文本保持原样 | **留给 jjcn。** Claude Code 的文档没有说明文件如何附加（哪些路径、使用技能目录还是工作目录、文件多大），因此无法据此做到行为一致。 | — |
| frontmatter 超过 64 KB 的技能、命令或子代理 | 较新版本（2.1.340）不会加载来自项目或插件的此类文件，且 `/status` 会列出该文件 | 无论其 frontmatter 多大，都会加载 | **留给 jjcn。** | **完整目标。** 不加载项目或插件中的此类文件，并在 `/status` 中列出它。 |
| 较新版本中的 `$N` | 较新版本（2.1.347）中，`$N` 只取一位数字，因此 `$20`（价格）保持原样，而 `$ARGUMENTS[10]` 会取到第十一个词；紧跟在一个或两个大写字母后面的 `$N`（如 `ID$1`）保持原样，由 `$ARGUMENTS[1]` 取而代之 | `$N` 会取其后所有数字（有 21 个词时，`$20` 会被填充），大写字母后面的 `$N` 也会像其他情况一样被填充 | **留给 jjcn。** | **完整目标。** 把 `$N` 读作一位数字，并在一个或两个大写字母后保持原样。 |
| `skillListingBudgetFraction`、`skillListingMaxDescChars` | 较新版本中，分别是技能列表可占用的上下文窗口比例（默认 `0.01`），以及每个条目的 `description` 和 `when_to_use` 的字符数（默认 `1536`） | 不读取：采用默认值。最接近的是 `skills.max_context_tokens` | **留给 jjcn。** | **完整目标。** 读取这两项，且优先于 `skills.max_context_tokens`。 |

### 钩子

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| Codex 没有的事件：`PermissionDenied`、`Setup`、`TeammateIdle`、`TaskCreated`、`TaskCompleted`、`WorktreeCreate`、`WorktreeRemove`、`FileChanged`，以及较新版本中的事件：`MessageDisplay`（2.1.152）、`DirectoryAdded`（2.1.219）、`PreModelSwitch` 和 `PostModelSwitch`（2.1.251）、`PostToolBatch`（截至 2.1.328）、`PreSkillShellCommand`（2.1.332） | 会运行 | 会被忽略。Codex 有 Claude Code 所没有的事件（`PreModelRequest` 和 `PostModelRequest`），设置文件的 `hooks` 也可以指定这些事件。Claude Code 的 `Interrupt`（2.1.335）就是 Codex 的同名事件（参见“与 Claude Code 的差异”） | **留给 jjcn。** | **部分目标。** 实现缺失的本地生命周期事件，并发出文档中规定的载荷。仅在云端服务中才有的事件取决于对应服务。 |
| 类型为 `auth_success`、`elicitation_complete` 的 `Notification`，以及较新版本中的 `agent_completed`（2.1.198） | 会发送 | 从不发送。最接近的是 Codex 自身位于 `config.toml` 中的 `notify` 程序，它在轮次结束时运行 | **留给 jjcn。** `agent_completed` 需要 Claude Code 的代理视图，`auth_success` 和 `elicitation_complete` 则需要对登录流程和 MCP 客户端做改动。 | **部分目标。** 覆盖与已支持的登录和 征询流程相关的其余通知。 |
| 写进 Codex 自身 `hooks.json` 的 `prompt` 和 `agent` 处理程序，以及 `if` | 不适用 | 在那里不会读取：Codex 自身的 `hooks.json` 没有这样的处理程序 | **留给 jjcn。** | — |
| `PermissionRequest`：与 `allow` 并列的 `updatedInput`，以及 `updatedPermissions` 中的 `setMode`、`addDirectories` 和 `removeDirectories` 条目 | 会被采纳：调用以新输入运行，并再次按拒绝规则和询问规则检查；权限模式或工作目录会改变 | `updatedInput` 会被报告为无效，钩子的决定被搁置，转而询问用户；这三个条目会被跳过并给出警告，因为 Codex 没有权限模式或已添加的目录（参见“对 Codex 核心的改动”）。最接近的是 `PreToolUse` 钩子的 `updatedInput` | **留给 jjcn。** 调用的输入固定后才会请求批准。 | **完整目标。** 通过工具与审批生命周期应用指定的钩子决定和输出更新。 |
| `SessionStart` 的 `watchPaths` 和 `initialUserMessage`；`Notification` 的 `additionalContext`；较新版本中，`SessionStart` 的 `reloadSkills`（2.1.152）和 `sessionTitle`（2.1.152）、`UserPromptSubmit` 的 `sessionTitle`（2.1.94）、任意钩子的 `terminalSequence`（2.1.141），以及 `PreCompact` 钩子通过退出码 2 或 `decision: "block"` 实现的阻止（2.1.105） | 会被采纳 | 会被忽略 | **留给 jjcn。** Claude Code 的文档没有列出 `Notification` 的 `additionalContext`。`sessionTitle` 需要为客户端新增一个事件，`PreCompact` 的阻止则需要对轮次循环做改动。 | **部分目标。** 覆盖可变的会话状态、技能重新加载和压缩决定。终端控制序列需要单独审查。 |
| `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` | 较新版本（2.1.333）：`asyncRewake` 钩子连续唤醒模型 8 次后停止唤醒，或达到该变量设定的次数后停止 | 不读取：`asyncRewake` 钩子每次以退出码 2 退出时都会唤醒会话 | **留给 jjcn。** | **完整目标。** 连续唤醒达到上述上限次数后，停止唤醒会话。 |
| 托管设置中的钩子、`allowManagedHooksOnly` | 无论用户的文件怎么写，托管钩子都会运行；该设置会只保留这些钩子 | 不读取 | **留给 jjcn。** | **完整目标。** 应用托管钩子的优先级和 allowManagedHooksOnly。 |
| 由 SDK 注册的钩子 | 通过 SDK 运行 Claude Code 的程序的回调（`hooks` 选项），会像设置文件中的钩子那样运行，并以相同的 JSON 应答 | 没有：app-server 协议中没有供服务器为钩子回调客户端的请求。最接近的是线程 `config` 覆盖项中的钩子，它们像 Codex 自身的钩子一样运行，但受 Codex 的信任机制约束 | **留给 jjcn。** | **完整目标。** 让 SDK 客户端为其线程注册钩子，并在该线程的整个生命周期内通过 app-server 协议应答这些钩子。 |
| 作为 `PreToolUse` 决定的 `"defer"`，以及 `CLAUDE_CODE_DISABLE_DEFERRED_TOOL_RESUME` | 较新版本（截至 2.1.328）：在 `claude -p` 中，这一轮结束，以便宿主稍后应答调用并用 `--resume` 恢复；该变量会阻止恢复时运行被延迟的调用 | 没有：决定只能是 `allow`、`deny` 或 `ask`。最接近的是 `jjcn exec resume` | **留给 jjcn。** | **完整目标。** 持久化被延迟的调用，并在非交互式恢复时接受针对它们的决定。 |

### Claude 工具集

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 未提供的工具 | `TaskCreate`、`TaskGet`、`TaskList`、`TaskUpdate`、`TaskStop`、`EnterPlanMode`、`ExitPlanMode`、`EnterWorktree`、`ExitWorktree`、`ToolSearch`、`PowerShell`，以及代理团队使用的 `TeamCreate` 和 `TeamDelete`；较新版本还有 `EndConversation`（2.1.214）和 `ListAgents`（2.1.224）。`SendMessage` 仅用于继续本会话启动的代理；不能用来联系团队成员，也不能用来向 `"*"` 广播、发送结构化消息或联系其他会话。 | 未提供。最接近的对应是：任务工具用 `update_plan`，后台命令用 `write_stdin`，此外还有 Codex 自己的代理工具（`wait_agent`、`send_input`、`close_agent`，或 v2 的 `send_message`、`followup_task`、`list_agents`）、Codex 的 plan 模式及其工具搜索。 | **留给 jjcn。** | **部分目标。** 暴露任务与消息工具，以及工作树和 plan 模式接口。 |
| `Bash`：后台命令的输出与停止 | 写入结果中指定的输出文件，模型用 `Read` 读取（2.1.277 之前为 `TaskOutput`），并用 `TaskStop` 停止。 | 用 `write_stdin` 读取和停止；启动结果会包含命令 ID，并在 `Output so far:` 之后给出命令在第一秒内写出的内容。 | **留给 jjcn。** | **部分目标。** 通过后台任务注册表提供 Claude 风格的输出句柄和任务取消。 |
| 长结果：`Bash` 以外的工具及其限制 | 超出工具限制的部分会保存到文件（`Bash` 为 30,000 个字符，`Grep` 为 20,000 个字符，其他工具最多 50,000 个字符）；模型会得到文件路径和前 2 KB；较新版本将保存文件的上限设为 1 GB（2.1.265），`bashOutputMaxChars` 和 `taskOutputMaxChars`（最高 128K 个字符，2.1.261）可调整限制。 | `Bash` 的输出见“与 Claude Code 的差异”。其他结果与 Codex 历史中的任何工具输出一样会被截断。Claude Code 的阈值以及 `bashOutputMaxChars` 和 `taskOutputMaxChars` 均不读取。 | **留给 jjcn。** | **部分目标。** 在截断前取得完整的捕获输出，并为搜索和抓取结果增加落盘处理。 |
| `Agent`：`isolation`、`team_name`、`mode` | 接受；较新版本会忽略 `mode`（2.1.212）。 | 不接受。最接近的是Codex 的角色及其自有的代理工具。 | **留给 jjcn。** `effort` 已于 2026-12-01 完成（`max` 对应 Codex 的 `xhigh`）；`name` 已于 2026-12-02 完成（见“差异”）；`team_name` 和 `isolation` 属于代理团队和工作树。 | **部分目标。** 通过本地代理生命周期增加工作树隔离和团队角色。 |
| `CLAUDE_CODE_GLOB_TIMEOUT_SECONDS`，以及较新版本的 `bashOutputMaxChars` 和 `taskOutputMaxChars`（2.1.261）、`CLAUDE_CODE_TOOL_MEMORY_LIMIT` 和 `CLAUDE_CODE_WEBFETCH_CACHE_TTL_MS`（2.1.233）、`CLAUDE_CODE_DISABLE_WEB_FETCH`（2.1.285）、`CLAUDE_CODE_WEB_SEARCH_REFILLS_PER_HOUR`（2.1.290），以及其他可调整工具限制的变量 | 读取 | 不读取，限制是固定的。 | **留给 jjcn。** | **部分目标。** 对后台任务和落盘文件统一应用共享的输出上限。 |
| `WebFetch`：`offset`，用于在长页面中继续读取（较新版本） | 接受 | 没有此参数 | **留给 jjcn。** Claude Code 的文档提到了该参数，却没有说明页面如何为它切分。 | — |
| `Edit` 处理混用 CRLF 和 LF 的文件 | 较新版本（2.1.339）会保留每一行各自的行尾。 | 如果文件前 4,096 个字符中的 CRLF 行尾多于 LF 行尾，所有行尾都会变成 CRLF；否则保持编辑后的原样。 | **留给 jjcn。** | **完整目标。** 对混用 CRLF 和 LF 的文件，保留每一行各自的行尾。 |
| `Agent`：后台代理的结果如何送达模型 | 较新版本（2.1.277）：其报告会随完成通知送达，标记为自动化事件而非用户消息，并置于标明子代理输出的标题之下。 | Codex 的完成通知（`<subagent_notification>`），包含代理的路径和最终状态，但没有这个标题。 | **留给 jjcn。** | **完整目标。** 在通知生命周期中，将后台代理的结果置于子代理输出标题下送达。 |
| `Bash`：命令所改文件的差异（`bashEditDiffEnabled`） | 较新版本（2.1.269）会将其加入结果。 | 不读取，结果中只有命令的输出。最接近的实现是 Codex 界面中该轮次的差异。 | **留给 jjcn。** | **部分目标。** 将命令引起的编辑关联到该命令，用于渲染和符合条件的检查点。 |
| 代码模式（`CLAUDE_CODE_EXPERIMENTAL_CODE_MODE=1`） | 较新版本（2.1.323，实验性功能；从 2.1.333 起，在开启 OpenTelemetry 追踪时也可用）：模型在 `REPL` 工具中编写 JavaScript，由该工具一步调用其他工具，每次调用都受各自的规则和 `PreToolUse` 钩子约束；在代码模式关闭的情况下恢复的会话，会继续使用普通工具（2.1.339）。 | 没有。最接近的是Codex 自己的代码模式（功能 `code_mode`），其脚本会调用该轮次提供的工具；嵌套的 `Bash` 调用返回一个对象（见“差异”）。 | **留给 jjcn。** | **部分目标。** 暴露等价的、不依赖提供商的代码工具接口和兼容性标志。 |
| 会话之间的消息：`SendMessage` 可发往本机或同一账户下的另一个会话，`ListAgents`，提示词中的 `@<name>`，`crossSessionInbound`、`dialogExpiry`、`isolatePeerMachines`（消息离开本机前需要审批，在 `bypassPermissions` 下同样如此） | 较新版本（2.1.224）：会话之间可以互发消息；运行时没有权限提示的会话会将收到的消息暂存起来，等待审批。 | 没有。最接近的是v2 的 `send_message` 和 `list_agents`，它们只能联系一个会话内的代理。 | **留给 jjcn。** | **部分目标。** 支持本地会话发现和消息传递。全账户范围的消息传递取决于提供商。 |
| `AskUserQuestion`：同一回复中的其他调用 | 较新版本（2.1.345）：问题一旦提出，该回复原先计划的其他操作便不再执行，模型会结合答案重新决定。 | 该问题不会中止同一回复中的其他调用。 | **留给 jjcn。** | **完整目标。** 一旦提出问题，就丢弃该回复中的其他工具调用。 |
| `AskUserQuestion`：`askUserQuestionTimeout` | 较新版本：未回答的问题在空闲 `60s`、`5m` 或 `10m` 后，会按已选中的选项继续；仅限用户设置和托管设置。 | 不读取，问题会一直等到有人回答。 | **留给 jjcn。** | **完整目标。** 空闲时间结束后提交已选中的选项。 |

### 权限规则与设置

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 托管设置（`/etc/claude-code/managed-settings.json` 和 `managed-settings.d/`，即系统的设备管理配置），其优先级高于其他所有文件；`allowManagedPermissionRulesOnly`、`strictPluginOnlyCustomization`、`allowManagedMcpServersOnly`、`allowedChannelPlugins`、`channelsEnabled`、`pluginTrustMessage`，较新版本中的键（`claudeMd`、`policyHelper` 及其 `policyHelper.path`、`policyHelper.timeoutMs` 和 `policyHelper.refreshIntervalMs`、`managedSourcesBehavior`、`enforceAvailableModels`、`requiredMinimumVersion`、`requiredMaximumVersion`、`pluginSuggestionMarketplaces`、`prependPlugins`、`appendPlugins`、`allowManagedModsOnly`、`lockedEffortLevel`（2.1.340）、`permissions.webFetchAllowRulesSkipAsk`（2.1.345）、`disableSideloadFlags`（2.1.193）、`disableCommandPluginSources`（2.1.229）、`parentSettingsBehavior`），以及其他只能由托管设置设置的键 | 会应用 | 不读取。最接近的是Codex 自己的 requirements 和托管配置。 | **留给 jjcn。** | **部分目标。** 使用 jjcn 设置加载器，为受支持的键实现本地托管设置及其优先级。 |
| 命令行传入的规则和设置（`--allowedTools`、`--disallowedTools`、`--tools`、`--settings`、`--setting-sources`） | 会应用；对某些以多个值给出的列表，较新版本（2.1.333）会拒绝启动，因此列表要放在单个值中（`--allowedTools "Read,Edit,Write"`）。 | 没有此类选项。最接近的是针对 Codex 自身设置的 `-c key=value` 和 `--profile`。 | **留给 jjcn。** | **完整目标。** 按文档所述的优先级加载 Claude CLI 设置和来源选择。 |
| 对一次调用的“不再询问” | 将一条允许规则写入 `.claude/settings.local.json` | Codex 自己的“本次会话内批准”；不会向 Claude Code 的文件写入任何内容。 | **留给 jjcn。** | **完整目标。** 将审批提示中已批准的 Claude 规则模式持久化。 |
| `permissions.blockWritesOutsideWorkingDirectories`、`permissions.blockReadsOutsideWorkingDirectories` | 较新版本：`Write`、`Edit` 和 `NotebookEdit` 在所有模式下都会拒绝工作目录之外的路径（2.1.314）；读取这些位置的命令会请求确认，bypass 模式和 auto 模式下也不例外（2.1.257、2.1.327）。 | 不读取。最接近的是用于写入的 `workspace-write` 沙箱。 | **留给 jjcn。** | **部分目标。** 通过权限层和沙箱层，对受支持的工具应用目录限制。 |
| `--restricted` 和 `CLAUDE_CODE_RESTRICTED=1` | 较新版本（2.1.248）：运行命令或代码的工具以及 `WebFetch` 会被移除，文件工具保留在工作目录内，用户和项目的设置文件会被忽略。 | 没有此类选项。最接近的是`read-only` 沙箱和 `jjcn exec --ignore-user-config`。 | **留给 jjcn。** | **部分目标。** 为受支持的 jjcn 能力和配置来源提供受限模式。 |
| `/cd` 的 `Cd` 规则（`Cd`、`Cd(<path-pattern>)`，较新版本） | 单独的 `Cd` 拒绝规则会关闭 `/cd`，而 `Cd(<path>)` 拒绝规则会阻止其匹配的目标，覆盖目标的各种写法与符号链接；只要存在任何 `Cd` 允许规则，`/cd` 就会拒绝没有匹配到允许规则的目标。模式采用 `//`、`~/` 和 `/` 锚点，并匹配整个目录路径：`*` 匹配一个路径段，`**` 可跨路径段。Claude 无法调用 `Cd`。 | 不应用，Codex 的 `/cd` 移动会话时不使用这些规则。 | **留给 jjcn。** | **完整目标。** 按 `Cd` 允许规则和拒绝规则检查 `/cd` 的目标。 |
| 带单位书写的数值环境变量：`BASH_DEFAULT_TIMEOUT_MS`、`BASH_MAX_TIMEOUT_MS`、`BASH_MAX_OUTPUT_LENGTH`、`CLAUDE_CODE_FILE_READ_MAX_OUTPUT_TOKENS`、`CLAUDE_CODE_WEBFETCH_DEADLINE_MS`、`MCP_TIMEOUT`、`MCP_TOOL_TIMEOUT` | 较新版本（2.1.339）：`64k` 为 64,000，带其他单位的值（如 `60s`）会被忽略，默认值保持不变。 | 按前导数字读取，与 JavaScript 的 `parseInt` 的读取方式相同：`64k` 为 64，`60s` 为 60。 | **留给 jjcn。** | **完整目标。** 将 `k` 按千处理，其他单位忽略。 |

### 子代理

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 除 `name`、`description`、`model`、`effort`、`maxTurns`、`skills`、`mcpServers`、`tools`、`disallowedTools`、`permissionMode`、`autoCompactWindow`、`memory` 和 `hooks` 之外的 frontmatter 字段：`initialPrompt`、`background`、`isolation`、`color`，以及较新版本中的 `omitClaudeMd`（2.1.271） | 使用 | 忽略。最接近的是Codex 角色自己的配置文件。 | **留给 jjcn。** `omitClaudeMd` 需要子会话在不带 Claude Code 文件的情况下获取指令，而有一个提供商会让每个会话同时获得用户的指令和 Codex 自己的指令；`initialPrompt` 只适用于 `--agent`。 | **部分目标。** 在代理生命周期中实现后台代理和隔离。保留提供商特定的上下文限制。 |
| 由提供商托管的工具，以及代码模式和工具搜索新增的工具，均位于 `tools` 下 | 不适用 | 不过滤 | **留给 jjcn。** | **部分目标。** 对通过代码模式和搜索呈现的工具应用过滤，前提是提供商将它们暴露为可选函数。 |
| 代理团队（`TeamCreate`、团队成员、`team_name`），以及团队成员的显示位置（`teammateMode`：`in-process`、`auto`、`tmux`、`iterm2`；`--teammate-mode`） | 一项实验性功能；较新版本（2.1.178）为每个会话提供一个团队，不再使用 `TeamCreate` 和 `TeamDelete`，并用 `Agent` 工具的 `name` 启动团队成员。 | 没有。最接近的是Codex 自己的多代理工具。 | **留给 jjcn。** | **部分目标。** 支持本地团队成员、按名称路由和团队生命周期。全账户范围的协调需要服务支持。 |
| 开启和关闭 fork 子代理（`CLAUDE_CODE_FORK_SUBAGENT`） | 较新版本（2.1.117、2.1.121）：子代理从父对话的副本开始；`0` 可将其关闭（2.1.328）。 | 不读取，无论该变量取何值，`Agent` 都会提供 `subagent_type: "fork"`（见“与 Claude Code 的差异”）。 | **留给 jjcn。** | **完整目标。** 使用已配置的 Claude fork 行为来 fork 代理上下文。 |
| `@agent-<name>` 和 `@"<name> (agent)"` 提及形式 | 提示词会指明 Claude 要使用的子代理；插件提供的子代理使用其带作用域的名称（`@agent-my-plugin:code-reviewer`）；名称后紧跟的句点不属于名称（2.1.339）。 | 没有这种形式，文本会按原样传给模型。 | **留给 jjcn。** | **完整目标。** 将提示词中对代理的提及解析为对应的具名子代理。 |

### MCP 服务器

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `sse` 和 `ws` 服务器 | 会启动（`sse` 已弃用） | Codex 只支持 stdio 和 streamable HTTP。对于 `sse` 服务器，会尝试通过其 `url` 以 streamable HTTP 连接，并在日志中记录警告；因此，如果该服务器在该地址也响应 streamable HTTP，就能正常工作，而只支持旧版 SSE 传输方式的服务器则会启动失败；`ws` 服务器则无法启动 | **留给 jjcn。** | **部分目标。** 在本地服务器仍有需要时加入旧版 SSE 支持。单独评估 WebSocket 传输方式。 |
| 插件的 MCP 包（`.mcpb`） | 会使用 | 不会加载；插件本身仍会使用 | **留给 jjcn。** | **完整目标。** 通过插件包和配置生命周期处理这些包。 |
| `managed-mcp.json`、`allowedMcpServers`、`deniedMcpServers`、`managedMcpServers`（较新版本 2.1.259） | 决定哪些服务器可以运行 | 不会读取 | **留给 jjcn。** | **部分目标。** 加载托管 MCP 配置，并在支持的传输方式上应用策略。 |
| `--mcp-config`、`--strict-mcp-config` | 为单次运行指定服务器 | 没有这些选项。最接近的是 `-c mcp_servers.<name>...` | **留给 jjcn。** | **完整目标。** 采用 Claude CLI 的来源顺序，并实现严格隔离。 |
| 服务器的提示词以 `/mcp__<server>__<prompt>` 的形式提供，资源以 `@<server>:<uri>` 的形式提供 | 会提供 | 只提供 Codex 自身 MCP 客户端所提供的内容；不会添加这些形式 | **留给 jjcn。** | **完整目标。** 通过 Claude 的命令接口和提及接口，提供服务器的提示词与资源引用。 |
| MCP 调用的后台执行：任务、超过 2 分钟的调用、`CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS`、`CLAUDE_CODE_DISABLE_MCP_TASK_BACKGROUND`，以及较新版本中的 `CLAUDE_CODE_DISABLE_MCP_TASKS`（2.1.347） | 较新版本会把耗时较长的调用（2.1.212）或服务器任务（2.1.319）移到后台，并在结束时将结果告知模型；任务也会在 fork 和子代理中运行（2.1.347），而 `CLAUDE_CODE_DISABLE_MCP_TASKS=1` 会关闭这些任务；后台调用的结果超过 50,000 个字符时，会保存到文件，除非工具的 `anthropic/maxResultSizeChars` 提高了这一上限（2.1.346） | 会等待调用完成，最长等待 `tool_timeout_sec` | **留给 jjcn。** | **完整目标。** 处理基于任务的 MCP 调用和自动转入后台的 MCP 调用，并支持完成与取消。 |
| 较新协议版本的 URL 征询，以及 `bareElicitationCapability` | 较新版本（2.1.281、2.1.287）中，服务器可以要求走一遍浏览器流程，调用会等待该流程完成 | Codex 自身的 MCP 客户端会以自己的方式响应 elicitation；不会读取该键 | **留给 jjcn。** | **部分目标。** 为有可用客户端的会话提供 URL 征询 和能力协商支持。 |
| `/mcp reconnect all`、为更宽的 OAuth 作用域重新登录、`claude mcp login` 和 `logout`、`claude mcp add-json <name> -` | 较新版本（2.1.186 至 2.1.327） | Claude Code 的服务器没有这些功能。最接近的是用于 Codex 自身服务器的 `jjcn mcp login`、`logout` 和 `add` | **留给 jjcn。** | **部分目标。** 通过 jjcn 的注册表和 CLI，为兼容的 MCP 服务器提供重连、登录、登出和作用域续期支持。 |
| 来自 MCP 服务器的技能（MCP Skills 扩展）、`disableDirectMcpSkills`，以及规则 `Skill(mcp__<server>__*)` 和 `Skill(<server>:<skill>)` | 较新版本（2.1.331，beta）中，服务器可以在其工具旁列出技能，每个服务器最多 100 个；每个技能都会提供给模型，并以 `<server>:<skill>` 的形式出现在 `/` 菜单中（插件的服务器为 `plugin_<plugin>_<server>:<skill>`），该技能的其他文件会作为 MCP 资源读取。加载某个技能时，在默认模式和 `acceptEdits` 模式下会要求确认；直接输入其命令则不会要求确认；`deny` 和 `ask` 规则适用。除名称和描述外的 frontmatter、`!` 命令、`@` 引用和 `${CLAUDE_PROJECT_DIR}` 都会被忽略。仅在 Anthropic 的 API 上，或从 2.1.347 起在云服务提供商上可用，且需使用 Opus 4.8 和 Sonnet 5 起的 Claude 模型；在 `claude -p` 中不可用。`disableDirectMcpSkills`（托管设置）会关闭这些技能 | 不会读取。只提供本机上以文件形式存在的技能，以及 Codex 自有的远程技能类型（参见“不以本机文件形式存在的技能”） | **留给 jjcn。** | **部分目标。** 通过 Codex 的 MCP 客户端和 `Skill` 工具，按 Claude Code 的命名和 `Skill` 规则列出并加载 MCP 服务器的技能，同时支持 `disableDirectMcpSkills`。Anthropic 的扫描和版本审批不在范围内。 |

### 自动记忆

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 轮次结束时后台提取记忆 | 在部分构建中可用，由开关控制 | 尚未实现。记忆仅在模型于轮次中写入时才会写入。最接近的是 Codex 自有的记忆功能，其文件存放在其他位置 | **留给 jjcn。** | **部分目标。** 在符合条件的轮次结束后，使用受支持的模型和常规写入策略提取本地项目记忆。 |
| 团队记忆、助手模式的每日日志，以及部分构建加入指令中的过往对话记录搜索 | 在部分构建中提供 | 没有 | **留给 jjcn。** | **部分目标。** 覆盖本地团队记忆、每日日志和对话记录检索。云端托管的团队存储不在范围内。 |

### 插件

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 已安装或已启用的插件发生变更 | 重新加载插件后才会显示；较新版本会自动将新安装的插件加载到已打开的会话中（2.1.337 适用于在另一个终端中通过 `claude plugin install` 安装的插件，或通过 `SessionStart` 钩子安装的插件；2.1.339 适用于所有安装） | 在下一次会话开始时显示 | **留给 jjcn。** | **完整目标。** 通过插件生命周期，在会话期间重新加载已安装和已启用的插件。 |
| 从未设置过的 `userConfig` 选项值 | 在安装、启用或配置插件时，会在 `/plugin` 中询问；用户不提供值时使用清单中的 `default`，未标记 `required` 且留空的选项会被视为空值（2.1.119） | 无法询问。使用清单中的 `default`，未标记 `required` 的选项会被视为空值（完成于 2026-11-21）。如果钩子的命令提到了没有值的必需选项，该钩子会被跳过并给出警告；MCP 服务器中提及该选项的字符串会保持原样，并在日志中给出警告。请在 Claude Code 中设置该选项 | **留给 jjcn。** | **完整目标。** 提供配置提示，并将所选值保存到插件配置层。 |
| macOS 上的 `sensitive` `userConfig` 值 | 从钥匙串读取 | 不会读取。敏感选项在 macOS 上没有值。在其他系统上，这些值从 `~/.claude/.credentials.json` 读取 | **留给 jjcn。** | **部分目标。** 在支持的平台上使用平台凭据存储，并保留平台安全的回退方案。 |
| 托管的 `enabledPlugins`（其中的 `false` 会阻止用户启用的插件）、来自 `--add-dir` 和 `--plugin-dir` 的插件，以及 Claude Code 的内置插件 | 会应用；较新版本（2.1.333）会在 `/plugin` 的“内置”标签页中列出内置插件，组织设置可以锁定其中某个插件的开启或关闭状态，并将终端进度条、标签页标题的忙碌标记、随附的 spinner 提示语和文案以及示例提示改为可关闭的内置插件 | 不会读取。被托管设置阻止的插件仍会使用 | **留给 jjcn。** | **部分目标。** 应用托管插件的优先级和目录来源。为捆绑插件复用等效的本地默认设置。 |
| 插件的 `settings.json` | 会保留其 `agent` 键，使会话以该代理的身份运行；较新版本（2.1.323）会弃用该键并给出警告 | 不会加载。会话不能以子代理的身份运行（参见“子代理”） | **留给 jjcn。** | **完整目标。** 通过 jjcn 的设置层，按文档规定的优先级加载插件设置。 |
| 管理插件的 `dependencies`（较新版本）：从已添加的 marketplace 安装缺失的依赖（2.1.116），在启用插件时一并启用依赖，并拒绝禁用其他插件所需的依赖（2.1.143），用 `claude plugin prune` 移除孤立项（2.1.121），检查依赖的版本范围，以及 `optionalDependencies`（2.1.331），它们随列出它们的插件一起安装，但可以单独禁用或卸载 | 由 `/plugin` 和 `claude plugin` 完成 | 未实现。Codex 不安装 Claude Code 插件，只使用 Claude Code 已安装的插件；缺少依赖的插件不会加载（参见“差异”） | **留给 jjcn。** | **完整目标。** 在安装和激活过程中解析并校验插件依赖。 |
| marketplace 策略（`strictKnownMarketplaces`、`blockedMarketplaces`；较新版本中的所有者通配符 `"owner/*"`（2.1.223），以及名称 `additionalMarketplaces` 和 `allowedMarketplaces`（2.1.232）） | 不允许的 marketplace 中的插件不会加载 | 不会读取 | **留给 jjcn。** | **部分目标。** 对 jjcn 支持的 marketplace 来源执行策略。 |
| Mods（较新版本，2.1.287 至 2.1.339）：插件的 JavaScript 或 TypeScript 模块，以及 easel 图表 mod 等内置 mod | 通过 `$` 接口在 Claude Code 内运行的代码，会介入提示词、轮次、工具调用（`tool.check`）、代理和请求，调用模型（`$.model.complete` 和 `$.model.stream`，从 2.1.339 起支持 messages、tools 和 `from`），注册工具和命令（从 2.1.335 起也可在 `session.start` 内注册），持有长期运行的子进程（`$.process.open`，2.1.336），发送自己的 OpenTelemetry 记录（2.1.333），并绘制面板和条带；托管设置可以仅允许托管 mod（`allowManagedModsOnly`） | 不会加载，也不会有提示；插件的其余部分仍会使用。介入提示词和工具调用的部分可以映射到这个 fork 的钩子；该接口没有对应项 | **留给 jjcn。** | **部分目标。** 在明确的执行边界下评估本地 JavaScript 或 TypeScript mod。覆盖受支持的 mod API 和兼容的内置项。 |
| 较新版本的 marketplace 来源：`archive`（通过 HTTPS 提供的 zip，2.1.224）、`command`（2.1.229）、`headersHelper`（2.1.238）、GitLab（2.1.232）、`skipLfs`（2.1.153）；`defaultEnabled: false`（2.1.154）；`.claude/skills` 文件夹中的插件（2.1.157）；以 `--plugin-dir` 指定的插件文件夹（2.1.265） | 从这些来源安装并加载插件 | 不会读取。只使用由 Claude Code 安装的插件 | **留给 jjcn。** | **部分目标。** 添加受支持的 HTTPS archive 和 Git 来源、marketplace 默认值以及插件目录发现。单独评估基于命令的来源。 |
| 插件的监控器、工作流和主题（较新版本） | 会使用 | 不会加载 | **留给 jjcn。** | **部分目标。** 通过对应的本地子系统加载插件的监控器、工作流和主题。 |
| `extraKnownMarketplaces` | 按名称注册 marketplace，并带有 `source` 和 `autoUpdate`；项目的条目只有在文件夹受信任后才会注册；从 2026-11-30 起，托管条目会自动更新，除非设置为 `"autoUpdate": false`（2.1.331） | 不会读取。最接近的是 `config.toml` 中的 `marketplaces.<NAME>` | **留给 jjcn。** | **完整目标。** 注册 marketplace；项目的条目仅在受信任的项目中注册，并优先于同名的 `marketplaces` 条目。 |

### 本 fork 读取的文件之外

本程序所读取的配置不包含 Claude Code 的以下功能。

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 输出样式（`outputStyle`、`~/.claude/output-styles/`） | 替换系统提示中的部分内容；较新版本新增内置样式 `Concise`（2.1.237） | 不读取。最接近的是 `config.toml` 中的 `personality`、`developer_instructions` 和 `model_instructions_file`，以及用于[替换指令中部分章节](prompt-sections.md)的文件 | **留给 jjcn。** | **完整目标。** 加载内置和用户定义的输出样式，并将其应用于会话提示。 |
| `alwaysThinkingEnabled`、`MAX_THINKING_TOKENS`、`CLAUDE_CODE_DISABLE_ULTRATHINK`（较新版本，2.1.316） | 设置模型的思考量 | 不读取。最接近的是 `model_reasoning_effort`，它由 `effortLevel` 设置（参见“与 Claude Code 的差异”） | **留给 jjcn。** Codex 的模型接受的是推理强度，而不是思考开关。把思考关掉，就意味着采用模型支持的最低强度，而读取配置时并不知道该最低强度是多少；模型不具备的强度会被拒绝或替换。`CLAUDE_CODE_DISABLE_ULTRATHINK` 不需要额外处理，因为本 fork 从不为 `ultrathink` 提高强度。 | **部分目标。** 应用提供商所暴露的兼容推理强度控制和模型专属上限。 |
| `~/.claude/keybindings.json`、`editorMode`，以及较新版本中的 `keybindingFlavor`（2.1.238）、vim 的可视模式（2.1.118），以及动作 `selection:clear`（2.1.234）和 `effortSlider:*`（2.1.284） | 键位绑定和 vim 模式 | 不读取。最接近的是 `[tui.keymap]`，以及 Codex 的 `/keymap` 和 `/vim` | **留给 jjcn。** | **部分目标。** 导入兼容的键位绑定和编辑模式，然后在 TUI 支持的前提下实现缺失的本地编辑动作。 |
| 会话：`~/.claude/projects/` 下的对话记录，`--continue`、`--resume`、`--fork-session`、`cleanupPeriodDays`，以及较新版本中的 `claude purge`（2.1.126 时名为 `claude project purge`，2.1.288 中改名）和 `CLAUDE_CODE_PROJECT_DIR_NAME`（2.1.234） | 会保留、恢复和清理 | Codex 会继续和恢复自己的会话，`/import` 可以导入近期的 Claude Code 对话。当启动器设置 `CLAUDE_CONFIG_DIR` 时，`CLAUDE_CODE_PROJECT_DIR_NAME` 已经会选择共享的自动记忆目录 | **留给 jjcn。** | **部分目标。** 读取并导入事件类型受支持的本地对话记录，然后为这些会话提供恢复、分叉和保留能力。 |
| 作为命令的 `/rewind`，以及跨 `/clear` 的检查点 | 较新版本还可以回到 `/clear` 之前（2.1.191） | 没有 `/rewind` 命令；按两次 Esc 可以回退（参见“与 Claude Code 的差异”）。同样无法回到 `/clear` 之前 | **留给 jjcn。** | **部分目标。** 目标是 /rewind 命令，以及为受支持的检查点实现跨清除的恢复。 |
| `/compact <instructions>`、自动压缩及其开关 `autoCompactEnabled`，以及较新版本中的空闲压缩（`idleCompaction`、`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`，2.1.299）和 `/autocompact`（2.1.288） | 可按请求压缩并指定侧重点，也会自动压缩；`/config` 会显示并更改 `/autocompact` 所设定的窗口（2.1.334） | Codex 自己的 `/compact` 和 `model_auto_compact_token_limit` | **留给 jjcn。** | **部分目标。** 通过可用的提供商路径支持自定义压缩指令和本地空闲压缩设置。`autoCompactEnabled: false` 会关闭自动压缩，其优先级高于 `model_auto_compact_token_limit`。 |
| Codex 中没有对应功能的内置命令（`/security-review`、`/context`、`/cost`、`/add-dir`、`/doctor` 等；较新版本中的 `/code-review`、`/cd`、`/reload-skills`、`/subtask`、`/checkup`、`/skill-doctor`、`/doctor prompt-audit`、`/team-onboarding`、`/powerup`、`/scroll-speed`、`/focus`、`/usage`、`/list-agents`） | 已有 | Codex 自己的命令（`/review`、`/status`、`/diff` 等），其中包括 `/cd` 和 `/usage`；缺失的命令可以写成技能 | **留给 jjcn。** | **部分目标。** 在 jjcn 具备底层能力的地方添加等价的本地命令，包括 /reload-skills 和诊断命令。 |
| 工作树（`--worktree`、`.worktreeinclude`、`worktree.*`：`worktree.symlinkDirectories`、`worktree.sparsePaths`，以及较新版本中的 `worktree.baseRef`（2.1.133）） | 会话位于独立的工作树中 | `--worktree` 会在新的托管 Git 工作树中运行会话，另有 `/worktree`；`.worktreeinclude` 和 `worktree.*` 设置不读取 | **留给 jjcn。** | **完整目标。** 通过 jjcn 的工作树生命周期，支持工作树 CLI 选择、baseRef、纳入的文件、符号链接目录和稀疏检出。 |
| `claude -p` 及其选项（`--output-format`、`--input-format`、`--json-schema`、`--max-turns`、`--system-prompt`、`--append-system-prompt`；较新版本中的 `--exclude-dynamic-system-prompt-sections`（2.1.98）、`--forward-subagent-text`（2.1.212）、`--append-subagent-system-prompt-file`（2.1.261）、`--system-prompt-snapshot`（2.1.267）、`CLAUDE_CODE_DISABLE_UNCHECKED_ACTIONS_ERROR`（2.1.337）） | 支持无人参与的运行，并提供这些控制项；当 auto 模式无法检查某项操作时，较新版本会以 `is_error: true` 和退出状态 1 结束运行，除非设置了 `CLAUDE_CODE_DISABLE_UNCHECKED_ACTIONS_ERROR=1`（2.1.337） | `jjcn exec`，支持 `--json`（事件采用 Codex 自己的结构）和 `--output-schema`；其余选项没有对应项 | **留给 jjcn。** | **部分目标。** 在 jjcn 自己的 CLI 上提供兼容的打印模式命令，以及受支持的 JSON、流式传输和输入标志。 |
| `/loop` 以及 `CLAUDE_CODE_LOOP_KEEPALIVE`（较新版本，2.1.319） | 已有 | 没有 `/loop`，也不会读取该变量。最接近的是 `CronCreate`（参见“与 Claude Code 的差异”） | **留给 jjcn。** | **部分目标。** 目标包括 /loop 和持久化本地调度，并记录受支持传输方式的限制。 |
| 通道 | 向会话推送事件 | 没有 | **留给 jjcn。** | **部分目标。** 将本地通道投递与基于账户的通道分开评估。 |
| `respectGitignore`、`fileSuggestion`、`defaultShell`、`plansDirectory`、`CLAUDE_CODE_DISABLE_FILE_MENTIONS`（较新版本，2.1.299） | 调整文件补全、shell 以及计划的保存位置 | 不读取 | **留给 jjcn。** | **部分目标。** 在 CLI 中支持兼容的文件建议、shell 选择和路径自定义。 |
| 工作流：`Workflow` 工具、`/workflows`、`.claude/workflows`、`disableWorkflows`、`enableWorkflows`、`workflowKeywordTriggerEnabled`、`workflowSizeGuideline`、`ultracode` 关键字、`CLAUDE_CODE_WORKFLOW_MAX_CONCURRENT_AGENTS` | 较新版本（2.1.154 至 2.1.333；参考源码中包含一个受构建标志控制的早期形式）：Claude 编写的脚本可在后台运行数十到数百个子代理，并且 Claude 可以停止其中一个子代理，而其他子代理继续运行（2.1.333） | 没有。最接近的是 Codex 的多代理工具和 `jjcn exec` | **留给 jjcn。** | **部分目标。** 运行本地工作流脚本，并在受支持的环境中提供有界子代理调度器和工作流命令。 |
| 后台会话和代理视图：`claude --bg`、`/bg`、`claude agents`、`claude attach`、`claude logs`、`/stop`、`worktree.bgIsolation`、`disableAgentView`，以及 `~/.claude.json` 中的 `defaultToAgentsView` 和 `leftArrowOpensAgents` | 较新版本（2.1.139 至 2.1.290；参考源码中包含一个受构建标志控制的早期形式）：会话脱离终端运行，可在同一个视图中列出、应答和附加 | 没有 `--bg`、`attach` 或 `logs`。最接近的是后台服务器（`jjcn --daemon`），其会话由 `jjcn agents` 和 `/agents` 列出，`jjcn resume`、`/fork`、`/ps` 和 `/stop` 则用于这些会话 | **留给 jjcn。** | **部分目标。** 通过 jjcn 自己的守护进程和会话 UI，实现脱离终端的本地会话以及附加、日志和停止功能。`disableAgentView` 会关闭它们；另外两项设置会打开 jjcn 的代理视图。 |
| 立即发送（`ctrl+enter`） | 较新版本（2.1.275）：排队的消息会立即发送，打断当前轮次；正在运行的工具会转到后台，而不是停止 | 未提供。最接近的是 Codex 的队列，可按 Esc 中断 | **留给 jjcn。** | **完整目标。** 立即发送排队的消息，同时保留文档中说明的后台工具行为。 |
| `--safe-mode`、`CLAUDE_CODE_SAFE_MODE` | 较新版本（2.1.169）：启动时关闭 `CLAUDE.md`、插件、技能、钩子和 MCP 服务器 | 没有这样的选项，也没有等价机制。Claude Code 的配置始终会读取 | **留给 jjcn。** 这五类来源各自都需要独立的开关。 | **完整目标。** 在安全模式启动期间禁用文档中说明的配置来源和扩展来源。 |
| OpenTelemetry（`CLAUDE_CODE_ENABLE_TELEMETRY`、`OTEL_*` 变量、`otelHeadersHelper`），以及较新版本新增的内容（`OTEL_LOG_RAW_API_BODIES`、`OTEL_LOG_ASSISTANT_RESPONSES`、`OTEL_METRICS_INCLUDE_REPOSITORY`、`OTEL_RESOURCE_INCLUDE_HOST`、`TRACEPARENT`、`OTEL_LOG_SYSTEM_PROMPTS`（2.1.346）、新事件和属性、HTTP 导出的重试、IPv6 和 `user:password@` 端点（2.1.347）；2.1.98 至 2.1.347） | 导出 Claude Code 的指标、事件和追踪 | 除 `TRACEPARENT` 外不读取。最接近的是 `config.toml` 中的 `[otel]`，它使用 Codex 自己的事件；对于辅助程序，最接近的是 `otel.headers_helper` 和 `otel.headers_helper_refresh_interval_ms` | **留给 jjcn。** | **部分目标。** 为受支持的遥测事件提供兼容的指标和追踪配置。headers 辅助程序优先于 `otel.headers_helper`。 |
| 模型请求的重试和流式传输：`CLAUDE_CODE_MAX_RETRIES`、`CLAUDE_CODE_RETRY_WATCHDOG` 及其变量、`CLAUDE_CODE_OVERLOADED_RETRY_BASE_DELAY_MS` 和 `MAX_DELAY_MS`、`CLAUDE_CODE_NONSTREAMING_TIMEOUT_RETRIES`、`CLAUDE_ENABLE_STREAM_WATCHDOG`、`CLAUDE_CODE_GZIP_REQUEST_BODIES`、`CLAUDE_CODE_DISABLE_RESPONSE_COMPRESSION`、`CLAUDE_CODE_RETRY_WATCHDOG_MAX_SUBAGENT_MODEL_LIMIT_WAIT_MS` | 较新版本（2.1.186 至 2.1.336）：无人值守的重试，可等待过载和用量限制结束，并包含退避；对于会切断压缩响应的代理服务器，支持未压缩的模型响应（2.1.331）；在某些用量限制下终止子代理的等待（2.1.336） | 不读取。最接近的是 `config.toml` 中某个模型提供商的 `request_max_retries`、`stream_max_retries` 和 `stream_idle_timeout_ms` | **留给 jjcn。** | **部分目标。** 将兼容的重试和流式传输控制映射到支持它们的提供商上。 |
| 较新版本中用于调整 Claude Code 自身运行的变量：用于子进程的 `AI_AGENT`（2.1.120）、`CLAUDE_CODE_PERFORCE_MODE`（2.1.98）、`CLAUDE_CODE_SUBPROCESS_ENV_SCRUB`（2.1.98）、`CLAUDE_CODE_SCRIPT_CAPS`（2.1.98）、`CLAUDE_CODE_SIMPLE_SYSTEM_PROMPT`（2.1.330）、`CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS`（2.1.328；从 2.1.333 起，其 `0` 还会在宿主退出后保持 SDK 会话的后台命令、监控器和唤醒运行）、`CLAUDE_CODE_DISABLE_AGENT_PROGRESS_SUMMARIES` 和 `CLAUDE_CODE_RESUME_HINT_COMMAND`（2.1.323） | 读取 | 不读取 | **留给 jjcn。** | **部分目标。** 随着对应的本地功能落地，逐个支持这些变量。将与服务和模型相关的变量限定在受支持的提供商范围内。 |
| `maxEffortLevel`、`modelSettings` | 较新版本：对会话可用推理强度的上限，取所有文件中的最低值（2.1.267）；由 `/effort` 和 `/model` 选择器为每个模型保存的强度级别，优先于 `effortLevel`（2.1.251） | 不读取。最接近的是 `model_reasoning_effort` 和 `plan_mode_reasoning_effort` | **留给 jjcn。** | **部分目标。** 按该上限限制所有推理强度，并将保存的级别应用到该名称经 `[hooks.models]` 映射到的模型；两者都优先于 `model_reasoning_effort`。 |
| `fastMode`、`fastModePerSessionOptIn` | 某些模型的一种更快输出模式；除非该 opt-in 设置要求每个会话都主动请求启用，否则会为新会话保存 | 不读取。最接近的是 `config.toml` 中的 `service_tier` | **不在范围内。** 继续使用模型提供商的服务层级。 | **部分目标。** 将其映射到提供商更快的层级，优先级高于 `service_tier`。 |
| `awsAuthRefresh`、`awsCredentialExport` | 为 Bedrock 刷新 AWS 凭证或以 JSON 打印凭证的命令；`awsCredentialExport` 在 10 分钟后放弃（2.1.332） | 不读取。最接近的是 `[model_providers.amazon-bedrock.aws]` 的 `credential_export` 和 `auth_refresh` | **留给 jjcn。** | **完整目标。** 为 Bedrock 提供商运行这些命令，优先级高于其 `aws` 设置。 |
| `showThinkingSummaries` | 展开思考内容时显示完整的思考摘要；关闭时，思考摘要仅显示为占位内容 | 不读取。最接近的是 `hide_agent_reasoning` 和 `model_reasoning_summary` | **留给 jjcn。** | **完整目标。** 根据该设置显示或隐藏推理摘要，优先级高于 `hide_agent_reasoning`。 |
| `fileCheckpointingEnabled` | `false`：不会保留 Claude 编辑过的文件，因此 `/rewind` 无法将其恢复 | 不读取。最接近的是 `ccn-config.toml` 的 `harness.file_checkpoints` | **留给 jjcn。** | **完整目标。** 读取该设置，优先级高于 `harness.file_checkpoints`。 |
| `respondToBashCommands` | `false`：`!` 命令的输出会加入对话，但不会触发回复；默认情况下 Claude 会回复 | 不读取。输出会加入对话，且模型不会回复，行为与 `false` 相同 | **留给 jjcn。** | **完整目标。** 除非该设置为 `false`，否则在 `!` 命令后开始一轮。 |
| `showClearContextOnPlanAccept` | `true` 会在计划审批中添加第一个选项“是，清除上下文并……”，该选项仅从计划开始 | 不读取。Codex 的计划提示始终将“是，清除上下文并实现”作为第二个选项 | **留给 jjcn。** | **完整目标。** 仅在该设置开启时，将该选项作为第一个选项提供。 |
| `promptSuggestionEnabled` | 输入框中灰显的预测内容；在 Anthropic 的 API 上需要开启遥测，在其他情况下需要设置 `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1` | 没有 | **留给 jjcn。** | **部分目标。** 使用会话所用的模型建议下一条提示，并由该设置控制开关。 |
| `processWrapper` | 较新版本（2.1.210）：放在 Claude Code 启动的后台进程之前的启动器命令；`CLAUDE_CODE_PROCESS_WRAPPER` 优先 | 不读取；后台进程直接启动，不经过包装 | **留给 jjcn。** | **完整目标。** 通过该启动器启动 jjcn 自己的后台进程。 |
| 深度链接（`claude-cli://`）、`disableDeepLinkRegistration` | Claude Code 会注册一个协议处理程序，用于打开已填入提示的会话；该设置会停止注册 | 没有，未注册任何处理程序 | **留给 jjcn。** | **部分目标。** 注册一个用于打开 jjcn 会话的处理程序，除非该设置为 `"disable"`。 |
| `companyAnnouncements` | 启动时显示所列公告中的一条，首次启动时显示第一条 | 不读取 | **留给 jjcn。** | **完整目标。** 在启动时显示公告。 |
| `theme` | 界面的配色：`auto`、`dark`、`light`，它们的色盲友好形式和 ANSI 形式，或自定义主题 | 不读取。最接近的是 `tui.theme`，它只设置语法高亮 | **留给 jjcn。** | **部分目标。** 将内置主题映射到 jjcn 的配色，优先级高于 `tui.theme`。 |
| `syntaxHighlightingDisabled` | `true`：差异、代码块和文件预览以纯文本显示 | 不读取；高亮没有开关 | **留给 jjcn。** | **完整目标。** 根据该设置关闭高亮。 |
| `prefersReducedMotion` | 减少或关闭 spinner、微光和闪烁效果 | 不读取。最接近的是 `tui.animations` 和 `tui.effects.<NAME>` | **留给 jjcn。** | **完整目标。** 读取该设置，优先级高于 `tui.animations`。 |
| spinner 文本：`spinnerTipsEnabled`、`spinnerTipsOverride`、`spinnerVerbs` | 提示语和动词在 spinner 行中轮换显示；用户自己的提示语和动词会追加到内置内容中，或替换内置内容（提示对象，以及用户设置和托管设置中的 `tipsFile`、`label` 和 `excludeDefault`，2.1.247）；从 2.1.333 起，随附的提示和词语是内置插件，关闭这些插件后，用户自己的内容仍会显示 | 不读取。最接近的是 `tui.show_tooltips`，用于欢迎界面上的提示语；动词没有对应项 | **留给 jjcn。** | **完整目标。** 根据这些设置，在 jjcn 的 spinner 中显示提示语和动词，优先级高于 `tui.show_tooltips`。 |
| `terminalTitleFromRename` | `false` 会在会话命名后，将生成的标题保留在终端标签页上 | 不读取。最接近的是 `tui.terminal_title`，其中的 `thread-name` 项显示名称 | **留给 jjcn。** | **完整目标。** 根据该设置保留或替换标题，优先级高于 `tui.terminal_title`。 |
| `terminalProgressBarEnabled` | 在支持该功能的终端（ConEmu、Ghostty 1.2.0、iTerm2 3.6.6）中显示进度指示器，并在后台代理或工作流运行时保持显示；从 2.1.333 起，它跟随标签页的忙碌状态，并且是一个内置插件 | 没有 | **留给 jjcn。** | **完整目标。** 向此类终端报告进度，并由该设置控制开关。 |
| `verbose`、`viewMode` | 完整显示每次工具调用的输入和输出；或指定启动时使用的视图，可取 `"default"`、`"verbose"` 或 `"focus"`，其优先级高于另一项，也高于 `/focus` | 不读取。最接近的是用于查看完整记录的 Ctrl+T、`tui.collapse_turn_details` 和 `tui.raw_output_mode` | **留给 jjcn。** | **部分目标。** 以它们指定的视图启动，优先级高于 `tui.collapse_turn_details`；`--verbose` 的优先级高于两者。 |
| `showTurnDuration` | `false`：回复后隐藏显示本轮耗时的行 | 不读取，`Worked for ...` 行始终显示 | **留给 jjcn。** | **完整目标。** 根据该设置隐藏该行。 |
| `awaySummaryEnabled` | 用户离开几分钟后返回时，显示一行回顾；`CLAUDE_CODE_ENABLE_AWAY_SUMMARY` 优先 | 不读取。最接近的是 `tui.auto_recap` | **留给 jjcn。** | **完整目标。** 读取该设置，优先级高于 `tui.auto_recap`。 |
| `preferredNotifChannel` | Claude Code 的通知方式：`auto`、`terminal_bell`、`iterm2`、`iterm2_with_bell`、`kitty`、`ghostty`、`notifications_disabled` | 不读取。最接近的是 `tui.notifications` 和 `tui.notification_method` | **留给 jjcn。** | **部分目标。** 映射 jjcn 能够发送的通道，优先级高于 `tui.notification_method`；`notifications_disabled` 会关闭通知。 |
| `~/.claude.json` 中的 `copyFullResponse` | `/copy` 会跳过选择器复制整条回复 | 不读取，`/copy` 会打开选择器 | **留给 jjcn。** | **完整目标。** 根据该设置跳过选择器。 |
| `~/.claude.json` 中的 `copyOnSelect` | 鼠标选择结束时复制所选内容，适用于全屏渲染和代理视图 | 不读取。最接近的是 `tui.copy_on_select` | **留给 jjcn。** | **完整目标。** 读取该设置，优先级高于 `tui.copy_on_select`。 |
| `~/.claude.json` 中的 `externalEditorContext` | 较新版本：Ctrl+G 会打开编辑器，并把上一条回复作为以 `#` 开头的注释行带入，保存时再将其移除 | 不读取，Ctrl+G 只打开消息本身 | **留给 jjcn。** | **完整目标。** 将上一条回复作为注释放入编辑器，并移除这些注释。 |
| `~/.claude.json` 中的 `prStatusFooterEnabled` | 页脚中的徽章对应当前分支的开放拉取请求，其下划线表示审查状态 | 不读取。最接近的是 `tui.status_line` 的 `pull-request-number` 状态行项 | **留给 jjcn。** | **部分目标。** 根据该设置显示拉取请求及其状态，优先级高于 `tui.status_line`。 |

### 对 Codex 核心的改动

下列功能与 Codex 的模型、沙箱、审批路径、项目信任或由提供商运行的工具相冲突，而 jjcn 打算改动的正是 Codex 的这些方面。第三列和第四列分别说明阻碍所在，以及 Codex 的替代做法。

| 功能 | Claude Code | 阻碍所在 | Codex 的替代做法 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- | --- |
| Claude 模型：`prompt` 或 `agent` 钩子的 `model`，子代理或技能的 `model`，`Agent` 工具的 `model`（`sonnet`、`opus`、`haiku`）、`inherit`，`model`、`availableModels`、`fallbackModel` 和 `modelOverrides` 设置，`modelPicker`（`/model` 的候选列表）、`opusplan`、`[1m]`、`CLAUDE_CODE_SUBAGENT_MODEL`，以及较新版本中的 `CLAUDE_CODE_SUBAGENT_MODEL_FORCE`、`CLAUDE_CODE_WORKFLOW_SUBAGENT_MODEL`、`deniedModels`、`availableModelsMatch`、`enforceAvailableModels` 和 `ANTHROPIC_*` 变量 | 运行所指定的模型 | Codex 运行的是其自身提供商的模型，而非 Claude 的模型 | 钩子的 `model` 由 `ccn-config.toml` 的 `[hooks.models]` 映射，否则忽略。子代理的 `model` 按同样方式映射，否则省略（`inherit` 也是如此），从而使该代理运行在父代理的模型上；`Agent` 工具的 `model` 优先，按同样方式映射，否则视为 Codex 已知的模型名。技能的 `model` 会被省略，`context: fork` 的技能除外，此时它像子代理的 `model` 一样由 `[hooks.models]` 映射；这些设置不读取 | **保持现有覆盖。** 为受支持的钩子和代理保留具名模型映射。 | **部分目标。** 在受支持的提供商和代理作用域中扩展别名与覆盖设置。Claude 模型的执行依赖于已配置的提供商。对于两者都映射的名称，`modelOverrides` 优先于 `[hooks.models]`；`/model` 会提供选择器中的条目，条件是其模型为提供商所知，或由 `[hooks.models]` 映射。 |
| 权限模式：`defaultMode`、`--permission-mode`，以及钩子输入中的 `permission_mode`（`default`、`acceptEdits`、`plan`、`auto`、`dontAsk`、`bypassPermissions`）；`disableBypassPermissionsMode`；`disableAutoMode`（也包括 `permissions.disableAutoMode`）；`skipAutoPermissionPrompt` 和 `skipDangerousModePermissionPrompt` 所跳过的提示；子代理的 `permissionMode`；较新版本在未设置权限模式时以 auto 模式启动交互会话（2.1.283），并新增 `CLAUDE_CODE_AUTO_MODE_SERVER`（2.1.281）和 `CLAUDE_CODE_DISABLE_DANGEROUS_RM_TIMEOUT`（2.1.281）；此外，`acceptEdits` 会在每次 `mv` 前询问（2.1.340） | 一个模式决定哪些操作需要询问 | Claude Code 只使用一项设置，Codex 则使用两项，即审批策略和沙箱模式；Claude Code 的任何模式都不对应这两者的某种组合 | `defaultMode` 不会生效。子代理的 `permissionMode: dontAsk`（而非插件的）会让该子代理以 `never` 审批策略启动，因此原本会被询问的操作会被拒绝。其他模式沿用父代理的策略，其中 `default` 与 Claude Code 一致，`bypassPermissions` 仅在父代理也绕过时成立，`acceptEdits`、`plan` 和 `auto` 则因没有对应项而沿用（完成于 2026-11-21）。传给钩子的是 `default`；当 Codex 从不询问时，传给它的是 `bypassPermissions`。这三个开关不读取。绕过前提示最接近的对应项是 `notice.hide_full_access_warning`。 | **保持现有覆盖。** 保留现有的审批和沙箱模式，以及受支持的子代理映射。 | **部分目标。** 在 jjcn 的审批和沙箱实现之上，实现兼容 Claude 的模式选择与切换。Full Access 仍会询问 `ask` 规则或钩子要求询问的内容，与 `bypassPermissions` 一样；但它不会询问受保护文件，而 `bypassPermissions` 会（完成于 2026-12-01）。跳过开关优先于 `notice.hide_full_access_warning`。 |
| `additionalDirectories`、`--add-dir`、`/add-dir` | 模型会在那里读取而无需询问；编辑则遵循权限模式 | Codex 本来就会在不询问的情况下读取，而它允许编辑的唯一途径是沙箱的可写根目录，项目设置可能自行开放该目录 | 不生效。请自行在 `config.toml` 的 `[sandbox_workspace_write] writable_roots` 中添加目录 | **保持现有覆盖。** 会读取 Codex 自己的 `--add-dir` 所添加目录中的指令文件、技能和子代理（见“完全兼容”）；设置中的 `additionalDirectories` 不会开放任何目录。 | **完整目标。** 在指令发现、读取策略和允许的写入中体现 Claude 的 add-dir 根目录。 |
| Claude Code 自身还有并非规则的检查：其只读命令列表、对命令的路径检查、分类器及其 `autoMode` 设置（`allow`、`soft_deny`、`environment`、`hard_deny`，较新版本），以及 `useAutoModeDuringPlan`，后者让分类器在 plan 模式下审查命令。较新版本还增加了以下检查：针对根目录、主目录或工作目录的 `rm`；从 2.1.347 起，在 macOS、Linux 和 WSL 上，对主目录、整个磁盘或顶层系统目录执行的 `rm` 会被直接拒绝，脚本中的也一样；某些 `cp`、`mv` 和 `docker` 命令，以及非常长的参数；auto 模式会阻止 MCP 服务器中那些被其检查标记的浏览器和模拟器操作，即使规则允许这些操作（2.1.340）；在其检查无法运行时改为询问而不是拒绝（2.1.337、2.1.339）。此外，解析器无法拆解的命令会询问；无论规则如何规定，都会询问 `.git`、`.claude`、shell 配置文件等，并且在默认模式和 accept-edits 模式下，还会询问对从本地 marketplace 目录加载的插件所做的编辑（2.1.339） | 决定哪些操作需要询问 | 决定权属于 Codex 的审批路径，它对命令和路径有自己的判断；同一次调用若有两个裁决者，就会相互矛盾 | 在没有规则决定时，由 Codex 决定，与其自身工具的处理方式相同。最接近分类器的设置是 `approvals_reviewer = "auto_review"`。 | **留给 jjcn。** 保留 Codex 的审批和命令检查。 | **部分目标。** 为受支持的 shell 和文件系统操作增加相应的本地解析与策略行为。Claude Code 的分类器设置优先于 `approvals_reviewer` 和 `auto_review.*`。 |
| 项目一旦受信任，其钩子、指令文件、子代理、记忆和设置就会立即投入使用 | 对目录只有一项信任，询问一次后保存在 `~/.claude.json` 的 `projects["<path>"].hasTrustDialogAccepted` 中；较新版本在演示模式和后台会话中也会询问，并在使用另一个仓库（例如子模块）中尚未受信任的工作树之前询问（2.1.341） | Codex 为项目保留一个信任级别，并在此之外为项目的每个钩子单独保留信任，这样克隆下来的仓库就无法自行运行命令 | 被标记为不受信任的项目，其指令文件、子代理和记忆会被排除。项目的 `env`、对 `.mcp.json` 服务器的批准、`allow` 规则、所启用的插件和记忆目录的命名，都需要项目受信任。项目的钩子（以及仅由项目启用的插件中的钩子）需要等该钩子获得信任（`/hooks` 或 `--dangerously-bypass-hook-trust`）。用户自己的钩子无需这一信任即可运行 | **保持现有覆盖。** 保留项目信任和对单个钩子的审批。 | **部分目标。** 统一受信任的配置来源，同时保留对可执行钩子的显式授权。 |
| `WebSearch` 搭配 Codex 的常规搜索：其名称、`allowed_domains` 和 `blocked_domains`，以及匹配它的钩子 | 由 Claude Code 运行的工具 | `web_search` 托管工具由模型提供商在模型的响应内部运行：模型以自己的格式调用它，而不是作为一个 Codex 可以重命名、赋予其他参数或在其前面放置钩子的函数 | 模型继续使用 Codex 的 `web_search`。只有搭配 Codex 的独立搜索（`web.run`）时才会提供 `WebSearch`；通过 `config.toml` 中的 `[tools.web_search] filters.allowed_domains`，可以为每次搜索设置允许的域名 | **保持现有覆盖。** 独立搜索使用 Claude 适配器。 | **部分目标。** 为提供可控工具的后端暴露一致的搜索参数和事件。 |
| `ExitPlanMode` 以及匹配它的钩子 | 一次工具调用结束 plan 模式，并请求批准该计划 | Codex 的 plan 模式以最终答案中的计划结束，而不是以工具调用结束 | 只有 `Stop` 能看到该计划 | **留给 jjcn。** 保留 Codex 的计划完成流程。 | **完整目标。** 增加 ExitPlanMode，并附带计划审批请求和对应的钩子事件。 |
| `Glob`、`Grep` 和 `WebFetch` 作为独立操作 | 不是命令的工具调用 | 这一层没有自己访问文件系统或网络的途径：只有命令会经过 Codex 的沙箱、网络代理和命令规则 | 它们各自都是当前轮次的一条命令（`rg`、`curl`）：显示为命令，在要求询问命令的审批策略下会触发询问，并且需要在运行命令的机器上安装相应程序 | **保持现有覆盖。** 使用委托的命令实现。 | **部分目标。** 在执行器支持等效策略和事件报告的场景中，实现原生的文件搜索与获取。 |
| 插件的输出样式和通道，以及配置 Claude Code 界面的文件（`statusLine`、`outputStyle`、spinner 设置等） | 会使用 | 它们配置的是 Claude Code 自身的程序，而该程序并未运行 | 声明或设置这些内容的插件会被整体禁用，除非该插件列在 `[claude.plugins] enable` 中（见“使用哪些插件”） | **留给 jjcn。** 保留 Codex 的插件和显示模型。 | **部分目标。** 通过原生的 jjcn 集成加载受支持的输出样式、状态栏和本地通道。 |
| 插件的保存状态（`CLAUDE_PLUGIN_DATA`），以及在 Codex 中管理这些插件（较新版本新增了 `claude plugin init`、`configure`、`details`、`eval`、`test`、`tag`、`prune`、`restore-set-aside`、`install --marketplace`、`--config` 和 `--json`；`validate` 会列出插件文件所指定的命令和服务器（2.1.333）；`/plugin install` 可安装 git 地址（2.1.337）；`/plugin install <name>@<marketplace>` 会立即在用户作用域安装（2.1.339）） | 一个数据目录；`/plugin` | 这些插件仍然是 Claude Code 的安装：Codex 从它们的安装路径加载，但不安装它们，也不会为它们向 Claude Code 的目录写入任何内容 | `CLAUDE_PLUGIN_DATA` 是 Codex 自己的目录（`$CODEX_HOME/plugins/data/...`），因此状态不会共享；安装、启用和禁用都在 Claude Code 中进行 | **留给 jjcn。** 通过现有路径读取已安装的 Claude 插件。 | **部分目标。** 在兼容的本地注册表和显式的状态目录之上实现 Claude 插件管理。 |
| `sandbox.*` 设置（`enabled`、`excludedCommands`、`allowUnsandboxedCommands`、`autoAllowBashIfSandboxed`、`filesystem.*`、`network.*`；较新版本中的 `filesystem.disabled`、带 `credentials.preset` 的 `credentials`（2.1.341）、`ripgrep`、`allowAppleEvents`、`allowNestedUserNamespaces`、`network.strictAllowlist`、`network.tlsTerminate`、`allowNewRepositories`（macOS，2.1.346）、托管的 `bwrapPath` 和 `socatPath`（Linux）以及 `allowManagedExcludedCommandsOnly`（2.1.345）），以及为沙箱提供输入的权限规则 | 沙箱除非开启，否则处于关闭状态；它由这些设置以及 `Edit`、`Read` 和 `WebFetch` 规则构建；只有在设置 `autoAllowBashIfSandboxed` 时，沙箱中的命令才无需审批，而该设置自 2.1.324 起默认关闭，在 auto 模式下即便开启也仍需审批（2.1.345）；较新版本会对沙箱中的命令隐藏已保存的 SSH、云服务等登录信息，除非 `filesystem.allowRead` 或 `credentials.preset: "none"` 将其开放（2.1.341），并在 Linux 上启动系统自带的 `bwrap` 和 `socat`（2.1.346） | Codex 的沙箱始终存在，并且只由 Codex 的配置决定；项目能够写入的文件不得扩大其范围 | 不读取。请在 `config.toml` 中设置 `sandbox_mode`、`[sandbox_workspace_write]` 和托管的网络代理 | **留给 jjcn。** 保留 Codex 的沙箱配置。 | **部分目标。** 将可移植的文件系统和网络策略映射到 jjcn 的沙箱。平台相关选项需要匹配的后端。 |
| 较新版本的界面设置：`tui`、`autoScrollEnabled`、`maxProseWidth`、`timeFormat`、`timeZone`、`spellcheck`、`vimInsertModeRemaps`、`emojiCompletionEnabled`、`wheelScrollAccelerationEnabled`、`footerLinksRegexes`、`prUrlTemplate`、`subagentStatusLine`、`axScreenReader`、`~/.claude/themes/` 中的主题、`CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN`、`CLAUDE_CODE_HIDE_CWD`、`CLAUDE_CODE_DISABLE_TERMINAL_TITLE`，以及状态栏的新输入 | 配置 Claude Code 的终端界面 | 它们配置的是 Claude Code 自身的程序，而该程序并未运行 | 不读取。最接近的是 `config.toml` 的 `[tui]`（`alternate_screen`、`status_line`、`[tui.keymap]`） | **留给 jjcn。** 保留 Codex 的 TUI 设置。 | **部分目标。** 在 jjcn TUI 具备底层能力的地方，支持选定的本地设置、主题和状态栏输入。 |

## 不打算做

本程序不会做的事情。

### 与 Codex 核心绑定

这些差异涉及 Codex 的模型、沙箱、审批路径、项目信任和由提供商运行的工具。

| 功能 | Claude Code | 阻碍因素 | Codex 的替代做法 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- | --- |
| 凭据与提供商：`apiKeyHelper`、`gcpAuthRefresh`、`forceLoginMethod`、`forceLoginGatewayUrl`、`forceLoginOrgUUID`、`ANTHROPIC_WORKSPACE_ID`、`CLAUDE_CODE_GATEWAY_HINT_HEADERS`、Bedrock、Vertex 和网关变量；托管设置 `allowedProviders`（2.1.285）、`gatewayInternalNetworks`（2.1.268）、`enforceAnthropicSignIn`（2.1.329）；以及较新版本中的 `allowedAdminConsoleOrgUUIDs`（2.1.336）、`customHeadersHelper`（2.1.341）和 `inferenceIdpOidc`（2.1.347） | 说明 Claude Code 如何访问 Anthropic 的模型 | 这些设置属于 Codex 不与之通信的提供商 | 不读取。使用 Codex 的 `model_providers` 及其自身的登录。最接近的是：登录相关的键用 `forced_login_method` 和 `forced_chatgpt_workspace_id`，请求头辅助工具用提供商的 `http_headers`、`env_http_headers` 和 `auth` 命令 | **不在范围内。** 使用 Codex 的提供商和凭据设置。 | **不在范围内。** 使用 harness 支持的提供商和凭据存储。 |
| 在 Anthropic 侧运行的工具与连接器：定时云端任务（`RemoteTrigger`）、Artifacts、claude.ai 的 MCP 连接器、Remote Control 和 Claude Code on the web；较新版本中的 `Artifact` 与 `SendFeedback` 工具、`claude ultrareview`、Claude 应用网关，以及从 claude.ai 同步的技能和插件（`syncClaudeAiSkills`、`syncClaudeAiPlugins`）；其设置：`enableArtifact`（及其旧形式 `disableArtifact`）、`allowAllClaudeAiMcps`、`disableClaudeAiConnectors`、`disableRemoteControl`、`remoteControlAtStartup`、手机推送 `agentPushNotifEnabled` 和 `inputNeededNotifEnabled`、`remote.defaultEnvironmentId`、会话链接 `attribution.sessionUrl`、`feedbackDrafts`，以及用于服务端托管设置的 `forceRemoteSettingsRefresh`；还有 CLI 中的 computer use（macOS 14 或更高版本；Pro、Max 或 Ultra 套餐，Team 和 Enterprise 从 2.1.336 起） | 需使用 claude.ai 登录 | 它们需要 Anthropic 的服务和账号 | 没有 | **不在范围内。** 使用可用的提供商与集成。 | **不在范围内。** Anthropic 账号和云服务需要各自的后端。 |
| Anthropic 的提示缓存与价格：`promptCacheTtl`、`subagentPromptCacheTtl`、代理的 `experimental.cacheTtl`、`modelPricing`、`/cost` 和状态栏中的缓存数据 | 较新版本（2.1.243 至 2.1.334；`modelPricing` 支持 5 分钟和 1 小时的缓存写入价格，Haiku 5.5 从 2.1.334 起还支持长提示价格） | 它们涉及 Anthropic 的提示缓存及其价格 | Codex 自身的缓存和用量显示 | **不在范围内。** 使用模型提供商的缓存和用量信息。 | **不在范围内。** 使用当前提供商的缓存控制与定价。 |
| 需要 claude.ai 套餐或在 Anthropic 服务器上运行的功能：顾问（`advisorModel`）、安全分类器标记请求后的切换（`switchModelsOnFlag`）、预计算压缩（`precomputeCompactionEnabled`）、等待 claude.ai 用量上限解除（`autoContinueAtUsageLimit`，2.1.234）、语音听写（`voice`，旧名为 `voiceEnabled`）、Claude in Chrome（`~/.claude.json` 中的 `claudeInChromeDefaultEnabled`、`allowClaudeInChromeWithManagedMcp`，2.1.282）、按 claude.ai Project 统计的用量报告（`attributionProject`、`attributionProjectPolicy`，2.1.305）、会话质量调查（`feedbackSurveyRate`），以及 WebFetch 域名检查（`skipWebFetchPreflight`） | 配合 Anthropic 的 API、claude.ai 套餐或 Claude in Chrome 扩展使用 | 它们需要 Anthropic 的服务、模型或 claude.ai 登录 | 没有。`WebFetch` 从不向 Anthropic 发送主机，效果与 `skipWebFetchPreflight: true` 相同。最接近的是：预计算压缩用 `features.async_compaction`，语音用 `/voice`，浏览器用 `features.browser_use` | **不在范围内。** | **不在范围内。** Anthropic 账号和云服务需要各自的后端。 |

### 不在范围内

不纳入本程序的功能。第三列给出它目前最接近的实现。

| 功能 | Claude Code | Codex 目前的情况，以及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `WebFetch`：预先批准的文档主机 | 无需询问即可抓取 | 不会自行放行请求。最接近的是：`WebFetch(domain:...)` 允许规则，或托管网络代理的允许主机 | **不在范围内。** 保留现有的网络权限策略。 | **不在范围内。** 保留现有的文档主机网络权限策略。 |
| 本文档未列出的设置键 | 会应用 | 不读取。最接近的是：`config.toml` 中用途相同的键（前提是 Codex 有对应键） | **不在范围内。** 具体的键将在各自的行中分别考虑。 | **不在范围内。** 在明确各项受支持设置的范围时逐一跟踪。 |
| 桌面应用的设置：`disableDesktopLocalSessions`、`sshConfigs`、`sshHostAllowlist`、`sshHostCommands`、`worktree.location`、`desktopMcpServersListScope`、`disableRemotePreviewScripts`、`browserExternalPageTools`、`disableBrowserExternalNavigation`、`disableMobileSimulatorTools`、`desktopSessionCleanupPeriodDays`（2.1.248） | 由 Claude Desktop 读取；CLI 会忽略它们 | 不读取 | **不在范围内。** | **不在范围内。** jjcn 没有桌面应用。 |
| `~/.claude.json` 中的 IDE 集成：`autoConnectIde`、`autoInstallIdeExtension`、`diffTool` | 从外部终端连接到正在运行的 VS Code 或 JetBrains IDE，通过 `/ide` 安装 Claude Code 扩展，在 IDE 中显示差异 | 不读取。最接近的是：`/ide` 和 `file_opener` | **不在范围内。** | **不在范围内。** 它们驱动 Claude Code 自身的 IDE 扩展。 |
| Windows：`disableWindowsBashCommandSplit`（2.1.319）、`wslInheritsWindowsSettings` | 长 `Bash` 命令如何到达 Git Bash；WSL 读取 Windows 托管设置 | 不读取 | **不在范围内。** | **不在范围内。** jjcn 不在 Windows 上运行。 |
| 更新：`autoUpdatesChannel`、`minimumVersion` | Claude Code 自身更新使用的发布通道（`latest`、`stable`），以及更新可安装的最低版本 | 不读取。最接近的是：`check_for_update_on_startup` | **不在范围内。** | **不在范围内。** 它们选择的是 Claude Code 的发布版本，而不是 jjcn 的。 |
