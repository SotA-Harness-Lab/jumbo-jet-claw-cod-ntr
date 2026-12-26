# Claude Code 兼容性

<p align="right">
    <a href="../claude-compat.md">English</a> | <strong>中文</strong>
</p>

jjcn 会到 Claude Code 存放配置的位置读取配置，即主目录和项目中。它不会复制任何内容，也不会进行任何设置；下面这些文件只要存在，就会被使用。

用户的 Claude Code 目录是 `~/.claude`，或启动环境中 `CLAUDE_CONFIG_DIR` 指定的目录，用于 MCP 的 `.claude.json` 也包含在内。项目配置仍放在项目的 `.claude` 下。

下文中，“Codex”均指本程序。每项特性只会出现在一章中。特性只有部分可用时，可用的部分归入下面前两章之一，其余部分归入最后两章之一。

| 章节 | 收录内容 |
| --- | --- |
| 读取的内容 | 用到的每个 Claude Code 文件和设置，以及它们会变成什么 |
| 与 Claude Code 的差异 | 可以正常工作，但表现与 Claude Code 不完全一致的部分 |
| 完全兼容 | 行为与 Claude Code 一致的部分，以及实现这种一致的机制 |
| 尚未实现 | Claude Code 有而本程序缺少的功能，以及本程序最接近的替代方案 |
| 不计划实现 | 本程序不会做的事情：与 Codex 核心绑定的差异，以及超出其范围的功能 |

各状态单元格中内容的含义如下：

| 单元格中的值 | 含义 |
| --- | --- |
| **ccn status** | ccn 中该项工作的日期和提交；jjcn 基于 ccn 构建，兼容性改动也取自 ccn |
| **Keep current coverage** | 该行描述的行为是 ccn 的目标 |
| **Deferred to jjcn** | 其余部分需要在 harness 中做比 ccn 更深入的工作 |
| **P0**、**P1**、**P2** | 优先级：配置查找、信任与权限；指令，以及利用技能、钩子、工具、代理、MCP 和插件开展的日常工作；输出、呈现和边界情况 |
| **jjcn** | [jjcn](https://github.com/SotA-Harness-Lab/jumbo-jet-claw-cod-ntr) 在该行所述之外所做的工作，并注明日期和提交；或它瞄准的目标：该行记录的全部行为（**Full target**），或所指明的子集（**Partial target**）；若它自身没有对应内容，则记为短横线 |

## 对照的 Claude Code 版本

Claude Code 每隔几天就会变化，因此任何关于它的描述都只在所标注的日期内有效。每张表的“Claude Code”列最后一次核对时间为 **2026-12-15**，依据如下：

| 来源 | 状态 |
| --- | --- |
| 位于 `https://code.claude.com/docs/en/` 的 Claude Code 文档（页面 `hooks`、`skills`、`sub-agents`、`mcp`、`memory`、`permissions`、`permission-modes`、`settings`、`settings-reference`、`env-vars`、`sandboxing`、`model-config`、`tools-reference`、`plugins-reference`，以及索引 `https://code.claude.com/docs/llms.txt`） | 2026-12-15 的线上版本，当时其变更日志（`https://code.claude.com/docs/en/changelog`）中的最新版本是 **2.1.347**；该变更日志于 2026-12-15 读取，内容截至该版本 |
| Claude Code 源码的一份参考副本 | 截至 2026-11-16 的状态。它没有标明对应的 Claude Code 版本，但最早的提交日期为 2026-03-31，介于 2.1.87（2026-03-29）和 2.1.89（2026-04-01）之间；其维护者只引入了少量后续改动。从 2.1.89 起变更日志新增的特性，都已在其中逐项查找。 |

两者不一致时，以文档为准；只有文档才有的内容，单元格会写“newer versions”，文档指明了引入该改动的版本时，也会一并注明。未提及版本的单元格，表示在两者中情况相同，或仅见于源码。

保持更新：

- 阅读从上述版本到最新版本的变更日志，并查看上述页面中发生了哪些变化；更正受影响的表格行，为每个新特性增加一行，并在本 fork 或 Claude Code 的归类发生变化时，把相应行移到另一章。
- 然后才修改本节中的日期和版本，不能提前，因为日期表示每张表都是对照该版本核对的。
- 当本 fork 改变对某项 Claude Code 特性的处理方式时，要在同一次提交中修改对应的行，包括其状态；提交自身的 id 要到下一次提交时才能填入，因为一次提交无法引用自己。移到“完全兼容”或“与 Claude Code 的差异”的行，要连同其新状态一起移动。

## 本 fork 专属的设置（ccn-config.toml）

只有本程序才有的设置位于 `$CODEX_HOME/ccn-config.toml`（默认是 `~/.codex/ccn-config.toml`），绝不会放在 Codex 的 `config.toml` 中。该文件在会话开始时读取，所有键都是可选的。

文件无法解析，或给某个键设置了错误类型的值时，程序会报告一条启动警告，并使用默认值。程序不认识的键或小节只会记入日志。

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
| `hooks.models` | 字符串表 | 空 | Claude 模型名称（或其一部分）到 Codex 模型的映射。该 Codex 模型负责评判点名该 Claude 模型的 `prompt` 和 `agent` 钩子，并运行点名该 Claude 模型的子代理；`default` 用于未点名模型的钩子 |
| `ui.language` | 字符串 | 系统语言 | TUI 的语言：简体中文（`zh-CN`）或英文；没有翻译的语言使用英文 |
| `harness.output_limit_continuations` | 整数 | `3` | 在该轮失败前，最多连续续写多少个因达到输出 token 上限而被截断的响应；`0` 表示从不续写 |
| `harness.continue_unfinished` | 整数 | `3` | 一轮即将结束但工作尚未完成时，最多连续多少次会被送回继续工作；`0` 表示关闭 |
| `harness.unfinished_judge` | 布尔值 | `true` | 由模型（`hooks.models` 的 `default`，否则为会话所用的模型）读取一轮即将结束时的最后一个回答，判断是否还有工作未完成；`continue_unfinished` 为 `0` 时不做判断 |
| `harness.background_on_timeout` | 布尔值 | `true` | 达到超时时间的 `Bash` 命令会留在后台继续运行 |
| `harness.spill_long_output` | 布尔值 | `true` | 对模型来说过长的命令输出会保存在文件中，并告知模型该文件 |
| `harness.background_tools` | 布尔值 | `true` | 向模型提供 `Monitor`、`CronCreate`、`CronList` 和 `CronDelete` |
| `harness.file_checkpoints` | 布尔值 | `true` | 代理编辑时替换掉的内容会被保留，以便在对话中回退时恢复这些文件 |
| `harness.unsandboxed_commands` | 字符串列表 | `["sudo", "su", "doas"]` | 一开始就请求脱离沙箱的命令；`[]` 表示关闭 |
| `harness.context_folding` | 布尔值 | `true` | 向模型提供可把历史折叠成摘要、搜索历史并按 id 读回条目的工具 |
| `harness.git_head_notes` | 布尔值 | `true` | 当模型检出的分支或提交发生变化，且并非由它自己的 Git 命令造成时，会告知模型 |
| `version.override` | 字符串 | 未设置 | 向服务上报的 Codex 版本，按原样使用；设置期间不再查找最新版本 |
| `version.upstream` | 字符串 | 未设置 | 最新的官方 Codex 版本，由程序自行写入，并在未设置 `version.override` 时上报 |

TUI 在启动时读取一次 `ui.language`；如果设置了环境变量 `CCN_LANGUAGE`，则优先使用它。

### 向服务上报的版本

服务根据请求上报的版本，决定本程序可以使用哪些模型。当上报的版本为 `0.0.0`（从源码构建的版本）时，服务会拒绝 ChatGPT 账户，并提示：“The '<model>' model is not supported when using Codex with a ChatGPT account”。

| `[version]` 中的配置 | 上报的版本 | 最新官方版本的查找（npm 包 `@openai/codex` 的 `latest`） |
| --- | --- | --- |
| `override` | `override`，按原样上报 | 不查找 |
| 仅 `upstream` | `upstream` | 在终端启动时于后台查找，并将结果写入 `upstream` 供下次启动使用；无人值守的启动（脚本中的 `jjcn exec`、后台服务器）不查找 |
| 两者都未设置 | 构建自身的版本 | 每次启动都查找。版本为 `0.0.0` 的构建会询问是否等待查找并上报找到的版本；无人可询问的启动最多等待 15 秒 |

每个进程的版本只确定一次，因此正在运行的后台服务器会一直使用自己的版本，直到重启。两者不一致时，TUI 顶部栏会同时显示两者（`v0.0.0, reporting 0.172.0`）；`jjcn --version` 显示构建自身的版本。

## 读取的内容

| Claude Code | 在 Codex 中 | 改动何时生效 |
| --- | --- | --- |
| `~/.claude/skills/` | 用户技能根目录，与 `~/.agents/skills` 并列 | 与其他技能根目录相同 |
| 项目的 `.claude/skills/` | 仓库技能根目录，与 `.agents/skills` 并列，位于从项目根目录到工作目录的每一级目录中 | 与其他技能根目录相同 |
| `~/.claude/commands/`、项目的 `.claude/commands/` | 按文件路径命名的技能 | 与其他技能根目录相同 |
| `~/.claude/CLAUDE.md` | 追加到全局指令中，排在 `$CODEX_HOME/AGENTS.md` 之后 | 下次请求时 |
| 不带 `paths:` 的 `~/.claude/rules/**/*.md` | 追加在 `CLAUDE.md` 之后，各目录中的条目按名称排序 | 下次请求时 |
| `CLAUDE.md`、`.claude/CLAUDE.md`、不带 `paths:` 的 `.claude/rules/**/*.md`、`CLAUDE.local.md` | 项目指令，排在项目的 `AGENTS.md` 文件之后 | 加载项目指令时 |
| `~/.claude/projects/<project>/memory/` | Claude Code 关于如何编写记忆的指令和 `MEMORY.md` 索引，作为项目指令放在最后；该目录在沙箱中可写 | 加载项目指令时 |
| 带 `paths:` 的规则，以及工作目录以下各级目录中的指令文件 | 一旦处理到它们所覆盖的文件，就展示给模型 | 立即 |
| `~/.claude/settings.json`，以及工作目录和仓库根目录下的 `.claude/settings.json`、`.claude/settings.local.json` 中的 `hooks` | 钩子，与 Codex 自带的钩子并列 | 下次提示词或工具调用时 |
| 同一批文件中的 `env` | 添加到 Codex 所运行命令的环境变量中；若某个变量两边都有设置，则优先于 `shell_environment_policy.set` | 下次提示词或工具调用时 |
| 同一批文件中的 `effortLevel` | 推理强度，覆盖 Codex 自身文件和 profile 所设的值；命令行指定的强度在该次运行中优先 | 下次会话时 |
| `~/.claude/settings.json` 和受信任项目的设置中的 `language` | 回复语言，在 Codex 自身的 `developer_instructions` 之后提供给模型 | 下次会话时 |
| 同一批文件中的 `claudeMdExcludes` | 不读取 glob 所覆盖的指令文件、规则和导入项 | 加载指令时 |
| 三个设置文件中的 `permissions.allow`、`ask`、`deny` | 由 Claude 工具集在每次调用前检查 | 下次工具调用时 |
| `~/.claude/settings.json` 中的 `permissions.denyInsteadOfPrompting` | 对于按其自身 `ask` 规则本应弹出提示的调用，Claude 工具集直接拒绝 | 下次工具调用时 |
| `~/.claude/agents/**/*.md`、`.claude/agents/**/*.md` | 代理角色 | 描述在下次会话时读取，指令在每次启动代理时读取 |
| 设置文件中的 `agent` | 当 `--agent` 未指定时，会话所充当的子代理 | 下次会话时 |
| `<memory base>/agent-memory/<name>/`、`.claude/agent-memory/<name>/`、`.claude/agent-memory-local/<name>/` | 子代理自己的记忆（`memory:`）：Claude Code 关于编写记忆的指令及其 `MEMORY.md`，排在子代理提示词之后；该目录在沙箱中可写 | 每次启动子代理时 |
| `~/.claude.json` 中的 `mcpServers`，`.mcp.json` 中已获批准的服务器 | MCP 服务器，与 Codex 自带的 MCP 服务器并列 | 启动 MCP 服务器时 |
| 在 Claude Code 中安装并启用的插件 | Codex 插件，从各自的安装路径加载，包括技能、命令、代理、MCP 服务器和钩子 | 下次会话时 |

## 与 Claude Code 的差异

### 指令与规则

`CLAUDE.md`、`CLAUDE.local.md` 和规则文件。它们如何被找到和排布与 Claude Code 相同（参见“完全兼容”）；下表列出的是两者不一致的地方。

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 在模型上下文中的位置 | 系统提示之后的一条用户消息，标题为 `Codebase and user instructions are shown below` | 用户文件排在 `$CODEX_HOME/AGENTS.md` 之后，项目文件排在项目中的 `AGENTS.md` 文件之后，都放在 Codex 的指令消息中 | 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | **部分目标。** 在支持两种指令格式的同时，为仅使用 Claude 的会话对齐指令顺序与优先级。 |
| 文件前后的文字 | 没有 Codex 的这些文字 | 一段简短的引导语会告诉模型：全局指令来自 Claude Code，`/<name>` 表示同名技能，其中提到的 hooks 在 Codex 中可能不会运行 | 2026-11-17 完成（`13979cd030`）。**保持当前覆盖范围。** | **部分目标。** 为 Claude 来源使用兼容的提示词，同时保留提供商特有的上下文。 |
| 大小限制 | 没有 Codex 的限制 | 这些文件不会按 `project_doc_max_bytes` 截断；该设置仍适用于 `AGENTS.md`，全局指令则从不会被截断。Codex 启动时关于 `project_doc_max_bytes`（默认 32 KiB）的警告只统计项目的 `AGENTS.md` 文件，而这些文件确实会被该设置裁剪；全局指令和 Claude Code 的文件不计入其中。`project_doc_max_bytes = 0` 会关闭项目的 Claude Code 文件，同时也会关闭 `AGENTS.md` | 2026-11-17 完成（`13979cd030`）；2026-11-22 起，警告仅统计 `AGENTS.md`。**保持当前覆盖范围。** Claude Code 同样不会裁剪这些文件；它针对过大文件的警告已有说明（参见上文的“指令与规则”）。 | — |
| 带有 `paths:` 的规则或工作目录下某个目录的指令文件何时显示 | 当 `Read` 触及它们覆盖的文件时显示；在较新版本中，`Edit`、`Write`，以及对单个文件执行 `cat`、`head`、`tail`、`sed -n` 或 `grep`，也会触发显示（2.1.293） | 每次工具调用后，`Read`、`Write` 或 `Edit` 指定的文件、`Bash` 命令读取的文件（即 Codex 命令解析器能识别的 `cat`、`sed -n`、`head` 等命令），以及 `grep` 或 `rg` 指定单个文件时搜索的那个文件，都会显示（同一命令中 `cd` 之后不触发） | 2026-11-21 完成。**保持当前覆盖范围。** 本 fork 已经统计 Claude Code 较新版本统计的文件，此外还包括其他 shell 命令所触及的文件。 | — |
| 这类文件的显示方式 | 随触发它的读取一起显示 | 每个会话显示一次，以一条开发者消息的形式，标题与其他指令文件相同 | 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | **完整目标。** 对齐按需加载指令的消息形态与重新加载生命周期。 |
| 按需显示的超大文件 | 对于嵌套的 `CLAUDE.md`，如果它超过大小限制（40,000 个字符），则只加载开头部分（2.1.309）；如果某个文件大于剩余上下文，则仍会附加 | 每个按需显示的文件都会在 40,000 个字符处截断，并附一行说明它已被截断；如果截断后文件仍大于剩余上下文，则不会附加，而是用一行写出它的名称，并说明在压缩后处理它所覆盖的文件时会显示该文件 | 2026-11-21 完成。**保持当前覆盖范围。** 大于剩余上下文的文件会让对话进入一次压缩；在它所覆盖的文件再次被处理之前只写出文件名，可以让这一轮继续下去。 | **部分目标。** 在提供商提供必要预算的情况下，对齐附加与截断规则。 |
| 生效范围 | 所有环境 | 仅当会话环境在本机运行时 | 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | **部分目标。** 通过兼容的执行器文件 API 支持远程发现。 |
| 项目文件通过 `@<path>` 引入工作目录之外的内容 | 用户批准项目的外部引入后加载，且只询问一次 | 从不加载 | 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | **部分目标。** 通过显式的信任与审批处理来解析外部指令引入。 |
| `AGENTS.md` | 较新版本（2.1.277 起）会在未找到 `CLAUDE.md` 时读取它 | 始终先于 `CLAUDE.md` 文件读取，因为它是 Codex 自己的指令文件 | 完成（上游 Codex）。**保持当前覆盖范围。** | **部分目标。** 为 Claude 风格的会话提供仅限 Claude 的指令来源选项。 |
| 还有哪些情况算作处理文件 | 提示中用 `@` 指定的文件，以及在 IDE 中打开的文件 | 仅限工具调用 | 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | **部分目标。** 在路径元数据可用时，识别相关的 IDE 事件和附件事件。 |
| `claudeMdExcludes` | 合并后的绝对路径 glob 会按链接路径或其指向的目标，跳过指令文件、规则和导入项。托管指令无法被排除 | 用户 glob 作用于用户指令。用户设置和受信任的本地项目设置作用于项目指令和按需规则。项目设置作用于本地会话；托管设置仍不在这个加载器的范围内 | 2026-11-22 完成。**P0 部分完成。** 共享指令加载器会在读取文件之前应用排除项 | **部分目标。** 将项目设置应用于初始的用户指令加载，并在托管设置可用时使用托管排除项。 |
| `CLAUDE_CONFIG_DIR` | 选择用户配置和状态目录。它可以在启动环境、用户设置或托管设置中设置。在较新版本（2.1.347）中，设置后便不再从 `~/.claude` 加载指令。该目录下的 `CLAUDE.md` 可以引入 `@~/.claude/CLAUDE.md`，其 `rules` 可以链接到 `~/.claude/rules` | 启动环境会选择用于设置、权限、指令、hooks、技能、子代理、插件、自动记忆以及 `.claude.json` 中 MCP 条目的目录；此后不会读取 `~/.claude` 的 `CLAUDE.md` 和规则，与 2.1.347 的行为一致 | 2026-11-22 完成。**P0 部分完成。** 启动器覆盖 | **部分目标。** 在启动时解析用户设置或托管设置中声明的重定向。 |
| 针对过大的指令文件（超过 40,000 个字符）的警告 | 启动时显示；较新版本会随模型的上下文窗口调整阈值（2.1.169） | 启动警告中会出现 Claude Code 的警告（`Large CLAUDE.md file detected (N chars > 40,000)` 及相应文件），针对用户文件和项目文件；阈值保持为 40,000 个字符不变 | 2026-12-01 完成 | — |

### 技能、斜杠命令与调用方式

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 哪些文件夹算作技能 | `<root>/<name>/SKILL.md`，位于根目录下一层；跟随目录符号链接；同一技能经两条路径到达时只列出一次 | Codex 的规则：嵌套文件夹最多六层，跟随目录符号链接，跳过隐藏文件夹（如 `.trash`）；通过符号链接可从两个根目录到达的技能只列出一次 | 2026-11-17 已完成 `13979cd030`。**保持当前覆盖范围。** Codex 的规则能找到 Claude Code 能找到的每个技能；沿用这些规则，Codex 自身用户布置得更深的技能也能保留下来。 | — |
| 用到的 Frontmatter 字段 | `name`、`description`、`when_to_use`、`arguments`、`argument-hint`、`allowed-tools`、`model`、`effort`、`context`、`agent`、`hooks`、`paths`、`disable-model-invocation`、`user-invocable`、`version`、`shell` | `disable-model-invocation`、`description`、`when_to_use` 和 `arguments`（见“完全兼容”）；`user-invocable`、`argument-hint`、`paths`、`allowed-tools`、`hooks`、带 `agent`、`model` 和 `effort` 的 `context: fork`、内联运行的技能的 `model` 和 `effort`、`shell` 和 `background`（见下文）；其余见“尚未实现” | 2026-11-17 已完成 `2471894159`。**保持当前覆盖范围。** 其余字段列在“尚未实现”中，各自带有状态。 | **部分目标。** 应用需要对调用、钩子或智能体生命周期做出改动的字段。 |
| `disable-model-invocation: true` | 不会向模型提供该技能 | 行为相同，除非该技能的 `agents/openai.yaml` 中通过显式的 `allow_implicit_invocation` 另有规定；`$<name>` 仍会运行它 | 2026-11-17 已完成 `2471894159`。**保持当前覆盖范围。** 这个例外项来自 Codex 为技能自有的文件中的设置；除非作者自行添加，Claude Code 技能没有这个文件。 | — |
| 参数中的 shell 运算符和 glob | 丢弃 | 作为普通单词保留 | 2026-11-17 已完成 `0d118bdf09`。**保持当前覆盖范围。** | **部分目标。** 在经授权的 shell 调用路径上匹配文档所述的参数展开。 |
| 并非本机文件的技能（Codex 的云端和远程环境技能） | 它自有的类型：从 claude.ai 同步的技能，以及较新版本（2.1.331）中 MCP 服务器的技能（见“尚未实现”下的“来自 MCP 服务器的技能”） | 不会像 Claude Code 那样展开技能 | 2026-11-17 已完成 `0d118bdf09`。**保持当前覆盖范围。** | **部分目标。** 通过受支持的远程执行器解析并展开技能。 |
| `${CLAUDE_SESSION_ID}` | Claude Code 的会话 ID | Codex 线程的 ID | 2026-11-17 已完成 `0d118bdf09`。**保持当前覆盖范围。** | **部分目标。** 为 jjcn 自有的会话使用稳定且兼容 Claude 的会话标识。 |
| 采用 Codex 自有插件格式的插件命令 | 不适用 | 这类插件会保留 Codex 在安装它们时由其命令生成的技能；Claude Code 插件中的命令绝不会被复制 | 2026-11-18 已完成 `c58a3409c6`。**保持当前覆盖范围。** | **部分目标。** 通过 jjcn 插件加载器和命令注册表支持两种插件格式。 |
| 模型可见的技能列表规模 | 上下文窗口的 1%（`SLASH_COMMAND_TOOL_CHAR_BUDGET`），每个条目的 description 和 `when_to_use` 截断至 1,536 个字符 | Codex 自身的技能列表预算 | 2026-11-17 已完成 `aac85b1fcf`。**保持当前覆盖范围。** | **部分目标。** 针对受支持的模型上下文大小应用兼容的预算。 |
| 随程序提供的技能 | Claude Code 随附的技能；较新版本新增了 `/code-review`（2.1.147，`--fix` 自 2.1.152 起提供；从 2.1.333 起，本地审查会遵循默认分支根目录下的 `REVIEW.md`；从 2.1.334 起，还会遵循已提交改动之上各级文件夹中的 `REVIEW.md` 文件）和 `/less-permission-prompts`（2.1.111） | Codex 自身的系统技能；其中没有 Claude Code 的技能 | 已完成（上游 Codex）。**保持当前覆盖范围。** | **部分目标。** 在能够维护的范围内，提供功能等同的本地随附技能。 |
| 技能的名称 | 在参考源码中，名称取自文件夹名，frontmatter 中的 `name` 仅是显示用的名称；文档则将 `name` 描述为用户输入的内容；较新版本会忽略长度超过 256 个字符（2.1.292）或含有 `<`、`>`、隐藏字符、改变方向的字符或类空白字符的 `name`，并且不会提供文件夹名含有这些字符的技能（2.1.299） | 取 frontmatter 中的 `name`，没有时取文件夹名。`name` 与文件夹名不同的技能在这里以 `/<name>` 表示。名称超过 64 个字符会导致技能无法加载；不会检查上述字符 | 2026-11-17 已完成 `2471894159`。**保持当前覆盖范围。** 文档没有列出它称为隐藏或类空白的字符，因此无法依据文档匹配这项检查。 | — |
| 模型自行调用的技能 | 模型使用技能名称及其参数调用 `Skill` 工具，得到的技能展开结果与 `/<name> <args>` 相同 | 行为相同：`Skill` 接受 `skill` 和 `args`，拒绝设置了 `disable-model-invocation` 的技能以及并非本机文件的技能，并在结果中返回 `Launching skill: <name>`，其中包含展开后的文本；Claude Code 则会把该文本作为一条独立消息加入 | 2026-11-20 已完成 `f987126bd2`。**保持当前覆盖范围。** | **部分目标。** 在受支持的会话模式和技能来源中提供等价的调用。 |
| `Skill(<name>)` 权限规则 | 填入技能名称，或用 `<name>:*` 表示前缀；较新版本还会匹配技能的别名和显示名称，且 `Skill(anthropic-skills:*)` 和 `Skill(claude-ai:*)` 只覆盖从 claude.ai 同步的技能（2.1.282、2.1.283） | 本地精确名称，以及 `Skill(name *)` 或 `Skill(name:*)` 前缀。前缀在命名空间边界处匹配。保留的云端前缀不匹配本地技能 | 2026-11-20 已完成 `f987126bd2`。2026-11-22 已完成。**P0 部分完成。** 本地前缀匹配 | **部分目标。** 在技能元数据提供别名和显示名称时进行匹配，并在支持的情况下区分同步技能。 |
| 技能文本中的 `${CLAUDE_EFFORT}`，以及通过 `Skill` 工具调用的内置命令 | Claude Code 会填入当前 effort 等级（2.1.120），并通过 Skill 工具提供一些内置命令（2.1.108） | 如果模型提供了 effort，被调用的技能会得到当前步骤实际生效的 effort。其文本还会得到钩子接收的同一项目目录。Skill 工具提供本地技能 | 2026-11-22 已完成。**P1 部分完成。** 技能文本展开 | **部分目标。** 除普通技能外，也提供受支持的内置命令。 |
| 在提示符处退出 | 单独输入 `exit`、`quit`、`:q`、`:q!`、`:wq`、`:wq!`、`/exit` 或 `/quit`（忽略其前后的空格）会退出，即使有一轮正在运行也是如此，而不会被发送或排队。有工作正在运行时，较新版本会先弹出 `Background work is running` 对话框，其中会说明正在运行的工作，并提供停止该工作并退出或将会话移至后台的选项 | 在 TUI 中输入同样的词也是如此。没有任务运行时，会立即退出。使用嵌入式应用服务器（默认）时，若有任务运行，则会在对话框中询问，对话框会列出退出将停止的内容（进行中的一轮、其他会话和子智能体、侧边对话、后台终端），并提供 Stay 或 Exit and stop tasks 选项；使用本地守护进程时，正在运行的一轮会弹出 Codex 自有的菜单（取消该轮、将其放到后台运行，或停止它并退出） | 2026-11-20 已完成 `3ff4bc95e1`。**保持当前覆盖范围。** | — |
| 提示开头包含多个技能（`/skill-a /skill-b <text>`） | 较新版本（2.1.199）会加载开头的每个技能，最多 5 个 | 第一个技能会展开，该行其余内容（包括其他技能名）都作为它的参数 | 2026-11-17 已完成 `0d118bdf09`。**交由 jjcn 处理。** TUI 和请求路径一次只接受一个开头的技能；要支持多个，两者都需要改动。 | **完整目标。** 匹配链式调用、展开和参数边界。 |
| 会话运行期间发生变化的技能 | 技能文件变化时重新加载；较新版本只响应 `.md` 文件（2.1.144），并且不查看 `.trash`（2.1.314） | 当 `.md` 文件、文件夹或技能根目录发生变化时，Codex 的应用服务器会重新加载它们；其他文件，以及技能根目录下隐藏文件夹（`.trash`、`.pixi`）、`__pycache__` 或 `node_modules` 中的内容，都不计入。在 Linux 上，这些文件夹同样不会被监视，因此其目录不会占用文件监视句柄；在 macOS 和 Windows 上，一个监视覆盖每个根目录 | 2026-11-21 已完成。**保持当前覆盖范围。** 文件夹的变化仍然计入，因为删除技能文件夹时，可能只报告该文件夹本身发生了变化；在 macOS 和 Windows 上，系统会整体监视每个根目录，隐藏文件夹中的变化到达时会被略过。 | **完整目标。** 匹配 Claude 技能的刷新时机和会话行为。 |
| 工作目录下各级目录中的 `.claude/skills` | 启动时不加载；首次读取或编辑该目录或其下的文件时才会被发现，查找时会逐级查看到工作目录，除非该目录被 git 忽略；发现后会保留到会话结束；较新版本会把与另一个技能重名的技能称为 `<dir>:<name>`（2.1.178），不包含 `~/.claude/plugins` 内的技能（2.1.321）和 `--plugin-dir` 插件中的技能（2.1.325），并且在开启 Bash 沙箱时只从会话启动所在位置加载它们（2.1.319） | 查找方式相同，除非项目被标记为不受信任；在某个工具调用处理到该目录中的文件之后才会被发现（这些文件会触发按需规则），其中 `~/.claude/plugins` 内的技能会被排除，并从下一次模型请求起作为项目的技能列出。名称与其他技能重复的技能，用其相对于工作目录的目录名命名（`apps/web:deploy`，2026-12-01 已完成）；TUI 的斜杠弹窗不会显示这些技能（`$<name>` 和 `Skill` 工具能找到它们），Codex 的沙箱不会改变查找它们的位置 | 2026-11-21 已完成。**交由 jjcn 处理。** 剩下的部分涉及沙箱以及 Claude Code 自身进程的插件目录。 | — |
| `user-invocable: false` | 在斜杠菜单中隐藏该技能，输入 `/<name>` 时不会运行它；模型仍可使用它；只有字面值 `true` 才会让带有该字段的技能保持可由用户调用 | TUI 中行为相同，TUI 会从技能的 `SKILL.md` 读取该字段。技能不会出现在斜杠弹窗中，`/<name>` 会被视为未知命令。`$<name>` 仍会附加该技能；使用远程应用服务器时，由于 TUI 无法读取其文件，每个技能都可由用户调用 | 2026-11-21 已完成。**交由 jjcn 处理。** 远程应用服务器需要该标志出现在协议的技能元数据中。 | **完整目标。** 在所有用户调用路径和客户端模式中应用该标志。 |
| `argument-hint` | 输入 `/<name> ` 后，会在输入框中作为提示显示；YAML 解析为列表的值（`[topic: foo \| bar]`）会转换为文本。带有 `arguments` 的技能会在输入以空格结尾时显示仍需输入的参数名（`[environment] [tag]`） | 在 TUI 的斜杠弹窗中显示在技能名之后（`/deploy <environment>`），内容读取自技能的 `SKILL.md`，列表或映射按原样显示；输入 `/<name>` 和一个空格后，该提示会在输入框中变暗，并像 Claude Code 一样显示 `arguments` 中仍需输入的名称 | 2026-11-21 已完成；输入框部分于 2026-12-01 完成。**保持当前覆盖范围。** | — |
| 技能 frontmatter 中的 `paths` | 在某个被其 glob 覆盖的文件（相对于工作目录，按规则的 `paths:` 读取）被处理之前，该技能不会出现在模型的列表、`Skill` 工具和 `/` 菜单中；处理后会在本次会话剩余时间内提供该技能 | 对模型的列表、`Skill` 工具和 `$<name>` 而言相同；会触发按需规则的文件也算作已被处理；TUI 的斜杠弹窗从一开始就会列出该技能 | 2026-11-21 已完成。**交由 jjcn 处理。** TUI 的斜杠弹窗需要会话的激活状态，而协议不携带该状态。 | **完整目标。** 在发现、补全和调用时一致地应用基于路径的激活。 |
| 技能 frontmatter 中的 `allowed-tools` | 它列出的工具和规则（按括号外的空格和逗号拆分得到的字符串，或一个列表）会在调用该技能的那一轮中无需询问即可运行，无论通过 `/<name>` 还是 `Skill` 工具；规则中会填入 `${CLAUDE_SKILL_DIR}` 和 `${CLAUDE_PROJECT_DIR}`；拒绝规则和询问规则仍然优先 | 对于通过 `$<name>` 附加的技能，Claude 工具集也会遵循这些授权。适配器会在 Bash 规则中填入 `${CLAUDE_SKILL_DIR}`，并将主工作目录填入 `${CLAUDE_PROJECT_DIR}`。拒绝规则和询问规则仍然优先 | 2026-11-21 已完成。2026-11-22 已完成。**P0 部分完成。** 项目目录展开使用与钩子相同的目录。 | **部分目标。** 通过 jjcn 权限层对兼容的原生工具应用限定范围的过滤。 |
| `context: fork`，以及 `agent`、`model` 和 `effort` | 技能的文本在填入参数后，成为类型为 `agent` 的子智能体的提示（未指定时为 `general-purpose`），并使用技能的 `model` 和 `effort`；子智能体的回答以 `Skill "<name>" completed (forked execution).` 返回，用户输入 `/<name>` 时也是如此；技能的 `allowed-tools` 会在子智能体中生效 | 通过 `Skill` 工具时相同，但会委托给 `Agent` 工具（因此仅在 Codex 的多智能体工具开启时适用），`model` 会通过 `ccn-config.toml` 的 `[hooks.models]` 映射到 Codex 模型，没有匹配条目时则省略。用户以 `/<name>` 或 `$<name>` 调用的技能仍会内联运行，分叉技能的 `allowed-tools` 不会在其子智能体中授予。子智能体是否在后台运行，见下文 `background` | 2026-11-21 已完成。**保持当前覆盖范围。** | **部分目标。** 使用受支持的智能体和模型设置，对齐调用生命周期和后台行为。 |
| `skillOverrides`、`disableSkillShellExecution`、`disableBundledSkills` 和 `CLAUDE_CODE_DISABLE_BUNDLED_SKILLS`（较新版本） | 已应用 | 加载技能时会应用 `skillOverrides`：`"off"` 禁用技能，`"user-invocable-only"` 使模型无法调用该技能，`"name-only"` 列出技能但不显示描述；插件的技能不受影响。`disableSkillShellExecution` 会把技能中的每条 shell 命令替换为 `[shell command execution disabled by policy]`（Codex 没有随附或托管技能，而 Claude Code 不会处理这两类技能）；Codex 没有 Claude Code 的随附技能可供 `disableBundledSkills` 和 `CLAUDE_CODE_DISABLE_BUNDLED_SKILLS` 关闭 | 2026-12-01 已完成（`"name-only"` 取自文档摘要）。 | `disableSkillShellExecution` 于 2026-12-15 完成。 |
| 上下文压缩后的技能 | 调用过的技能文本会被放回，最近调用的优先，每段截取前 5,000 个 token，总计 25,000 个 token；较新版本会告诉模型哪些技能被截短，以便模型重新加载它们（2.1.347） | Codex 自身的压缩机制，对技能一无所知 | **交由 jjcn 处理。** | 2026-12-10 已完成。模型通过 `Skill` 工具调用的技能仍以调用它的那次调用的形式保留，其文本由一段引用替代：`SKILL "<name>" was invoked here`，并说明其指令仍约束该技能覆盖的工作，且 `Skill` 工具会再次读取它。当前方工作需要时，模型会再次调用该技能并获得完整文本；如果技能超过 5,000 个 token，放回的文本会被截短；如果前方工作用不到它，放回的文本会填满新的上下文窗口。纳入技能文本的折叠会以同样方式标明该技能（[折叠历史](context-folding.md)）。参见[技能](../skills.md#when-the-context-is-compacted-or-folded)。 |
| 技能 frontmatter 中的 `disallowed-tools` | 较新版本（2.1.152）：在技能处于活动状态期间移除相应工具 | 调用它列出的工具会被拒绝，并在消息中指明技能的 `disallowed-tools`，直到用户的下一条消息为止，模型调用该技能时也是如此。该工具仍会保留在提供给模型的工具列表中，以便请求保留其已缓存的前缀（[提示缓存](prompt-cache.md)） | 2026-12-01 已完成 | — |
| 技能 frontmatter 中的 `hooks`，以及其上的 `once` | 钩子会在技能通过 `/<name>` 或 `Skill` 工具被调用时注册，并保留到本次会话结束；`context: fork` 技能不会注册任何钩子，预加载到子智能体中的技能也不会。`once: true` 会在处理程序首次成功运行后移除该处理程序；失败或被阻塞的运行则不会将其移除。钩子会把技能文件夹视为 `CLAUDE_PLUGIN_ROOT`，并与设置文件中同一钩子的副本一并运行。较新版本（2.1.304）允许同一来源（项目的、用户的、每个插件的）的技能在单次会话中最多注册 1,024 个钩子，这些钩子的匹配器总长度最多为 16,384 个字符；超过任一上限的技能不会注册任何钩子。项目技能的钩子会等待工作区被信任 | 不会运行。最接近的是设置文件中的钩子，它们会在整个会话期间运行 | **交由 jjcn 处理。** | 2026-12-15 已完成。对于 `/<name>`、`$<name>` 和 `Skill` 工具，行为相同；钩子会在设置文件的钩子之后运行，并在设置文件被重新读取时仍然保留。项目技能的钩子会像项目设置文件的钩子一样，等待 Codex 信任该项目。以 `/<name>` 形式输入的 `context: fork` 技能会在对话中运行，并注册其钩子。再次调用技能会替换它之前注册的钩子。这些钩子不会列在 Codex 的钩子中。参见[技能](../skills.md#frontmatter-fields)。 |
| Shell 注入（```` ```! ```` 代码块和内联 ``!`command` ``） | 技能被调用时，每条命令都会经过 `Bash` 的权限检查（技能的 `allowed-tools` 允许时无需询问任何人），其输出会替换该命令，且不会进一步搜索该输出；被拒绝、需要审批或执行失败的命令会停止技能，并给出 `Shell command failed for pattern "..."` 或 `Shell command permission check failed for pattern "..."`；在自动模式下，需要审批的命令会先留给 Claude 运行（较新版本，2.1.326）；这些命令会并行运行 | 通过 `Skill` 工具或以 `/<name>` 调用技能时相同；每条命令都是一次受会话沙箱和审批策略约束的 `Bash` 调用，且没有 `PreToolUse` 钩子。任何原本会询问的情况，包括在沙箱外重试，都会被拒绝。通过 `/<name>` 调用时，被停止的技能会将其消息显示为警告，而不会询问模型。自动模式即 Codex 的“Approve for me”（`approvals_reviewer = "auto_review"`）。命令会逐条运行；达到时间限制时仍在运行的命令，会按 `Bash` 在这里的处理方式处理。通过 `$<name>` 附加的技能会保留其命令原样 | **交由 jjcn 处理。** | 2026-12-15 已完成 |
| 内联运行的技能的 `model` 和 `effort`，以及 `shell`、`background`（较新版本，2.1.218） | 以 `/<name>` 调用技能时，`model` 对该轮生效；Claude 调用技能时，会话保持自己的模型。`effort` 在该轮剩余时间内生效。`shell: powershell` 在 PowerShell 工具开启时通过该工具运行命令，否则使用 `bash`。`context: fork` 技能除非设置了 `background: false`，否则在后台运行；但在 VS Code 聊天面板中、使用 `-p` 时、在 Agent SDK 中、设置 `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` 时、同一技能的较早一次调用仍在运行时以及定时任务中，仍会等待 | `model` 会通过 `ccn-config.toml` 的 `[hooks.models]` 映射到 Codex 模型，没有匹配条目时则不设置；`effort` 按子智能体的方式映射（`max` 对应 `xhigh`）。无论 `step_model_switching` 是否开启，这两者都会像轮次设置更新那样改变正在运行的一轮。命令始终通过 `Bash` 运行，因为 Codex 没有 PowerShell 工具。分叉执行的技能会在 `jjcn exec` 中、为某个程序启动的应用服务器中、VS Code 客户端中、设置了 `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` 时，以及同一技能较早一次调用在会话后台启动的子智能体仍在工作时等待（定时任务见“尚未实现”）；在后台时，`Skill` 调用会返回 `Agent` 工具关于智能体已启动的通知 | **交由 jjcn 处理。** | 2026-12-15 已完成 |
| 返回更早的提示 | 检查点会把文件和对话恢复到更早的提示 | 在输入为空时按两次 Esc 可选择一个提示。如果被移除的轮次改动了文件，TUI 会询问要恢复代码、对话还是两者都恢复。只有本地工作区中通过 `Write`、`Edit` 和 `apply_patch` 所做的编辑会被恢复，且文件必须是不超过 10 MiB 的文本文件，同时 `[harness]` 下的 `file_checkpoints` 处于开启状态（见[回退](rewind.md)） | **交由 jjcn 处理。** | 2026-11-20 已完成 `39f6a93cc3`。 |

要从 Codex 中彻底隐藏某个 Claude Code 技能（该技能只在 Claude Code 中有意义，或与某个 Codex 技能重复），可在 `config.toml` 中禁用它：

```toml
[[skills.config]]
name = "<SKILL_NAME>"
enabled = false
```

### Hooks

Codex 的 hook 引擎与 Claude Code 的 `hooks` 键结构相同，因此设置文件中的 hook 可按原样运行。不同之处如下：

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `CLAUDE_CODE_ENTRYPOINT` | 由启动它的方式设置（`cli`、`claude-vscode`、`sdk-ts` 等），未由任何方式启动时为 `sdk-cli` | TUI 中为 `cli`，`jjcn exec` 下为 `sdk-cli`（与 `claude -p` 相同），IDE 中为 `claude-vscode`；模型启动的子代理会取得其所在进程的值（2026-12-01 完成）；其他会话（审查、压缩、MCP 和自定义客户端）不会获得该值 | 已于 2026-11-17 完成 `df06fbae01`。**保持当前覆盖范围。** 剩余会话在 Claude Code 中没有可命名的对应项。 | — |
| 输入中的 `session_id` | Claude Code 的会话 ID | Codex 的线程 ID | 已于 2026-11-17 完成 `80c1279420`。**保持当前覆盖范围。** | **部分目标。** 为 jjcn 所有的会话使用稳定且兼容 Claude 的会话标识。 |
| 工具名称 | Claude Code 的工具 | 名称相同，并使用 Claude Code 的输入和 `tool_response`（见“完全兼容”）；Codex 自己的 `hooks.json` 中匹配 `exec_command` 或 `apply_patch` 的 hook 不会针对这些工具运行。匹配器中的 `Task` 也会匹配 `Agent`。`Write`、`Edit` 或 `NotebookEdit` 调用的 `PermissionRequest` 会携带该工具的名称和输入 | 已于 2026-11-17 完成 `c14ae9210a`。**保持当前覆盖范围。** | **部分目标。** 在 jjcn 调度器中，为受支持的原生和 Claude hook 名称保持并行路由。 |
| `Notification` | 在以下情况发送：权限提示（`permission_prompt`）、空闲提示（`idle_prompt`，在回复后约 60 秒、用户此后没有输入且没有后台 agent 仍在运行时）、`auth_success`、MCP 征询（`elicitation_dialog`、`elicitation_complete`、`elicitation_response`；较新版本还有 `elicitation_url_dialog`）、较新版本中的 `agent_needs_input`（后台会话开始等待用户）以及其他通知；桌面通知发出前会等待其完成 | 当 Codex 询问用户时发送：对命令的批准（`permission_prompt`，消息为 `Codex needs your permission to use Bash`）、对补丁的批准（`... to use apply_patch`）或对更多权限的批准（`... to use request_permissions`），以及 MCP 征询（`elicitation_dialog`，针对 URL 时为 `elicitation_url_dialog`）。当征询的回答回传给服务器时发送 `elicitation_response`（2026-12-01 完成）。子代理的提示，包括其 `request_user_input`（2026-12-01 完成），则改为 `agent_needs_input`，并以该 agent 的昵称（或角色）作为 `title`。在 TUI 和 IDE 中，`idle_prompt`（消息为 `Codex is waiting for your input`）会在一轮未被中断的对话结束后 60 秒发送，除非另一轮已经开始或仍有子代理在运行；只输入不发送不会推迟它，因为 Codex 只能看到已发送的内容。不等待其完成 | 已于 2026-11-21 完成。**留待 jjcn。** `idle_prompt` 和其他通知需要 TUI 与核心所不具备的定时器和事件。 | **部分目标。** 添加受支持的通知事件及匹配的负载。 |
| `Notification`、`PostToolUseFailure`、`StopFailure`：处理器类型 | Notification 和 StopFailure 支持命令、HTTP 和 MCP 工具处理器。PostToolUseFailure 还支持 prompt 和 agent 处理器 | 对于从 Claude 设置加载的 hook，也会运行这些相同的类型。HTTP hook 使用配置的 URL 和请求头策略。这些处理器在 `/hooks` 列表之外运行 | 已于 2026-11-22 完成。**P1 部分完成。** 基于设置的分发。 | **部分目标。** 在 hooks UI 中列出这些处理器，并在其他受支持的来源中应用相同的分发。 |
| 用于 `PostToolUseFailure`、`PermissionDenied`、`TaskCreated`、`TaskCompleted` 和 `TeammateIdle` 的 `prompt` 与 `agent` 处理器 | 使用各事件的上下文运行 | PostToolUseFailure 使用现有的判定器，并将其理由与工具错误一起提供给模型 | 已于 2026-11-22 完成。**P0 部分完成。** PostToolUseFailure。 | **部分目标。** 按照文档中记录的上下文分发其余四个事件。 |
| `PostCompact` 的 `compact_summary`、`SessionStart` 的 `agent_type`，以及 `PermissionRequest` 的 `permission_suggestions` 所建议的内容；较新版本中还有 `effort.level`（2.1.133，hook 环境中带有 `$CLAUDE_EFFORT`）、`PostToolUse` 和 `PostToolUseFailure` 的 `duration_ms`（2.1.119）、`Stop` 和 `SubagentStop` 的 `background_tasks` 与 `session_crons`（2.1.145）、`SessionStart` 中恢复会话的陈旧程度和重新缓存开销（2.1.251）、工具、权限和 `Stop` hook 的 `model` 与 `context_window.context_window_size`（2.1.345），以及 MCP 工具的 `PreToolUse`、`PermissionRequest`、`PostToolUse`、`PostToolUseFailure` 和 `PermissionDenied` 的 `mcp_server`（服务器的 `name` 和 `source`，从 2.1.337 起包含 `built_in`）（2.1.274） | 输入中存在 | 本地响应压缩会向本地 Claude hook 提供其生成的纯文本 `compact_summary`。Codex 发送空的 `permission_suggestions` 数组；不发送 `mcp_server` | 已于 2026-11-22 完成。**P0 部分完成。** 添加了可用的本地压缩摘要。 | **部分目标。** 添加受支持的 agent 与模型元数据、执行耗时、后台任务与调度状态、工具调用的 MCP 服务器，以及权限建议。 |
| `PostToolUseFailure` | 当工具调用失败时发送 | 相同，`error` 会设置为出错原因；`is_interrupt` 始终为 `false`，因为被取消的调用不会运行 hook。对于失败的 shell 命令，Codex 自己的 `PostToolUse` hook 仍会运行 | 已于 2026-11-17 完成 `df06fbae01`。**保持当前覆盖范围。** Codex 中被取消的调用不会运行 hook，因此 `is_interrupt` 没有其他内容可报告。 | **完整目标。** 通过工具生命周期报告中断和其他已定义的失败。 |
| `StopFailure` | 当一轮对话因 API 错误而结束时发送，`error` 为以下之一：`rate_limit`、`billing_error`、`authentication_failed`、`invalid_request`、`server_error`、`max_output_tokens`、`unknown`（较新版本有更多种类），并带有 `last_assistant_message` | 当一轮对话因错误而非回答结束时发送，`error` 为以下之一：`rate_limit`、`billing_error`、`authentication_failed`、`invalid_request`、`server_error`、`unknown`，`error_details` 为 Codex 显示的消息，并带有 `last_assistant_message`；模型未找到时，`error` 为 `invalid_request` | 已于 2026-11-17 完成 `df06fbae01`。**保持当前覆盖范围。** Codex 中输出 token 耗尽不会让一轮对话因错误结束，因此没有 `max_output_tokens` 可报告。 | — |
| `if`，当工具输入中没有可供规则内容匹配的对象时 | hook 不运行，因为只会对 `Bash`、`Read`、`Edit`、`Write`、`Glob` 和 `Grep` 的内容，以及具有这些工具形态的输入进行匹配 | hook 会运行并自行判断，这样防护规则就不会悄无声息地停止触发 | 已于 2026-11-19 完成 `358f5dc8ca`。**保持当前覆盖范围。** | **部分目标。** 在调度器拥有结构化文件数据的地方，将 hook 条件应用于原生编辑输入。 |
| `type: "prompt"` 和 `type: "agent"`：使用哪个模型 | 处理器自身的 `model`，或一个小而快的 Claude 模型；较新版本（2.1.330）允许在 `prompt` hook 的 `model` 中使用别名 `haiku` 和 `sonnet`，并在该模型不可用时回退到会话所用的模型（2.1.300） | 处理器的 `model` 指定的是 Claude 模型，而 Codex 无法运行它。`ccn-config.toml` 的 `[hooks.models]` 指明由哪个 Codex 模型代为判定，查找时先找名称完全一致的条目，否则找名称包含在该模型名称中的最长条目（`haiku` 可覆盖 `claude-haiku-4-5`），比较名称时不区分大小写。未设置 `model` 的处理器取 `default` 条目。没有条目匹配时，忽略 `model`，由会话自身的模型判定；而当该条目的模型无法使用时（请求失败，或没有给出回答），会话自身的模型也会判定一次。别名按同样方式查找，因此 `haiku` 和 `sonnet` 两个条目可以为其提供服务 | 已于 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** 通过已配置的提供方解析 hook 模型别名。 |
| `type: "prompt"`：请求 | 一次请求，关闭思考，回答需符合 JSON schema；不运行任何工具 | 一次不带工具的请求，回答需符合 JSON schema；模型支持低推理强度时使用该强度，否则使用其默认值 | 已于 2026-11-20 完成 `d7bc2a1b13`。**保持当前覆盖范围。** | **部分目标。** 使用受支持的模型控制项，匹配判定器的请求与结果结构。 |
| 对于 `Stop` 或 `SubagentStop` 的 `prompt` 处理器，对话内容 | 放在提示之前，包含模型发出和收到的工具调用与结果 | 以会话的用户消息和助手消息形式放在提示之前，每次工具调用及其结果都写成文本（`<tool_call name="...">` 和 `<tool_result>`），因为判定器的请求不提供工具；推理内容和指令不包含在内。`agent` hook 则改为读取对话记录 | **留待 jjcn。** | 已于 2026-12-15 完成。 |
| `transcript_path` | Claude Code 自己的对话记录，位于 `~/.claude/projects/<project>/<session id>.jsonl`，会话结束后保留 | Claude Code 格式的对话记录（每行一条：提示、回复文本和思考、`tool_use` 与 `tool_result` 块、以 `compact_boundary` 和摘要表示的压缩），位于 `$CODEX_HOME/claude-transcripts/<thread id>.jsonl`；每次 hook 运行前都会从 Codex 的 rollout 更新到最新，并在会话结束时删除。它记录实际发生的内容，而历史的折叠（见 `docs/context-folding.md`）不在其中。子代理的对话记录则是它自己的文件，带有 `isSidechain` 及其 `agentId`，并且是 `SubagentStop` 的 `agent_transcript_path`。工具结果不携带 `toolUseResult` 和 `is_error`，因为 rollout 不保留调用是否失败的信息；压缩不携带 `compactMetadata` | **留待 jjcn。** | 已于 2026-12-15 完成。 |
| `type: "agent"`：验证器 | 一个独立循环，使用会话的工具（子代理、Plan 模式或提问时没有工具），关闭思考，处于从不询问的权限模式：没有规则允许的调用会被拒绝。其提示会指明对话记录文件 | 一个具有只读权限且不请求任何批准的子会话。它的每一步都携带 Codex 的完整工具定义，启动它需要一点时间，因此与每次工具调用都会触发的事件相比，它更适合每轮运行一次的 `Stop`。它内部不会运行 `prompt` 或 `agent` hook | 已于 2026-11-19 完成 `57b49d1405`。**保持当前覆盖范围。** | **部分目标。** 在保留只读策略的同时，为验证器 agent 提供独立的生命周期和匹配的工具集。 |
| `type: "agent"`：其限制 | 50 轮 | 在没有回答的情况下启动 50 次工具调用后，它会被终止，且不会阻塞；一轮中同时发起多个调用，在这里会计为更多次 | 已于 2026-11-20 完成 `d7bc2a1b13`。**保持当前覆盖范围。** | **部分目标。** 匹配受支持的验证器轮次限制和已定义的超时结果。 |
| `type: "http"`：网络路径 | 启用沙箱时通过 Claude Code 的沙箱网络代理，位于公司代理之后时也是如此（2.1.339） | 直接从 Codex 发出，不经过 Codex 的沙箱网络代理 | 已于 2026-11-19 完成 `57b49d1405`。**保持当前覆盖范围。** | **部分目标。** 通过当前生效的网络策略，应用受支持的 HTTP hook 路由。 |
| 退出码 2 | 含义取决于事件：对 `PreToolUse`、`UserPromptSubmit`、`Stop` 和 `SubagentStop` 而言，无论 stderr 中有什么，它都会阻塞，stderr 为空时理由为 `No stderr output`；对 `PermissionRequest` 而言，它不会被采纳，批准继续进行（拒绝对应 `deny` 决定）；对 `PostToolUse` 和 `PostToolUseFailure` 而言，工具已经运行，stderr 会传给模型；对 `SessionStart`、`Notification`、`StopFailure`、`SessionEnd` 等事件而言，stderr 只会被显示 | 这些事件的行为相同，但 `Stop` 或 `SubagentStop` hook 只有在向 stderr 写入理由时才会阻塞。对于 `PermissionRequest`，该 hook 会显示为失败，并附注说明退出码 2 在该场景中不会拒绝请求 | 已于 2026-11-21 完成。**保持当前覆盖范围。** 剩余部分会改变一轮对话的继续方式，这属于 jjcn。 | **完整目标。** 通过 jjcn 的 hook 与批准生命周期，按事件应用退出码 2。 |
| 与 `PermissionRequest` 拒绝一同出现的 `interrupt` | 停止 Claude 时，该轮次立即结束，如同用户中断它一样，仍在运行的工具调用会被取消 | 该调用被拒绝；等这一步骤的其他工具调用完成后，该轮次结束，模型会在下一轮读到 `PermissionRequest:<tool> hook stopped continuation: <message>` | 已于 2026-12-15 完成。 | — |
| `PermissionRequest`：与 `allow` 一同出现的 `updatedInput` | 调用会使用新的输入运行；新输入会替换整个输入，并会再次根据 deny 和 ask 规则检查 | 对于工具调用的首个批准请求也是如此：该调用会带着新输入从头再运行一次，该 hook 的 `allow` 对其生效，方式与 `PreToolUse` hook 的 `allow` 相同，并且该调用不会再接受第二个 `updatedInput`。如果该请求不是某次工具调用的第一次请求（沙箱外的重试、网络请求、工具执行途中运行的命令），或者规则或 hook 要求由人处理，该 hook 的决定会被搁置，并给出警告，批准继续进行。值不是对象时会报告为无效，效果相同 | 已于 2026-12-25 完成。 | — |
| `PostToolUse`：适用于 `Bash` 或 MCP 工具以外工具的 `updatedToolOutput` | 值必须匹配工具的输出形态，并像工具显示自身结果那样展示给 Claude；不匹配的值可能让 Claude 得到原始输出 | 字符串或内容块按原样读取；其他值则以其 JSON 形式交给模型 | 已于 2026-12-15 完成。 | — |
| `type: "prompt"`：条件不满足时，适用于 `PreToolUse` 和 `PostToolUse` 以外的事件 | 取决于事件：除非回答还设置了 `impossible: true`，否则 `Stop` 和 `SubagentStop` 会把理由反馈回去；`UserPromptSubmit` 会以警告结束这一轮；`PostToolUseFailure` 会把理由作为工具错误返回 | 按命令退出码 2 对该事件的处理方式阻塞；不读取 `impossible` | 已于 2026-11-19 完成 `57b49d1405`。 | **完整目标。** 应用按事件区分的 prompt 判定和权限行为。 |
| 用于 `PermissionRequest` 的 `type: "agent"` | 不运行；`prompt` 处理器会运行，条件不满足时没有影响 | 会运行；与 `prompt` 处理器一样，条件不满足时没有影响，因为退出码 2 不会拒绝权限请求 | 已于 2026-11-19 完成 `57b49d1405`；条件不满足时无效果这一行为于 2026-11-21 完成。**保持当前覆盖范围。** | **完整目标。** 让受支持的 agent 判定参与 PermissionRequest。 |
| `disableAllHooks` | 设置文件合并后的值，后一个文件的 `false` 会撤销前一个文件的 `true`；托管设置中的 hook 会保持开启，除非这些设置将它们关闭 | 三个文件中任意一个为 `true`，都会关闭所有 hook | 已于 2026-11-17 完成 `80c1279420`。**保持当前覆盖范围。** | **完整目标。** 按 Claude 的作用域优先级应用 disableAllHooks。 |
| 作为正则表达式的 `matcher` | JavaScript 的语法 | Rust 的 `regex` 语法：不支持环视和反向引用 | 已于 2026-11-17 完成 `80c1279420`。**保持当前覆盖范围。** | **完整目标。** 在有界匹配范围内，支持 Claude hook 匹配器使用的正则表达式特性。 |
| `SessionEnd` | `reason` 为 `clear`、`resume`、`logout`、`prompt_input_exit` 或 `other`；hook 有 1.5 秒（`CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS`） | `reason` 始终为 `other`；命令处理器有 1 秒，或其 `timeout` 指定的时间，最多 3 秒 | 已于 2026-11-17 完成 `80c1279420`。**留待 jjcn。** 这些原因需要 TUI 和核心说明会话为何结束。 | **完整目标。** 在各退出路径中匹配 SessionEnd 的原因和超时处理。 |
| 输入中的 `model` 和 `turn_id` | `SessionStart` 有 `model`；没有 `turn_id` | 大多数事件有 `model`；与一轮对话相关的事件还有 `turn_id`，即 Codex 的轮次 ID | 已于 2026-11-17 完成 `80c1279420`。**保持当前覆盖范围。** 这些字段比 Claude Code 提供的更多；不读取它们的 hook 不受影响。 | — |
| Claude Code 沙箱下的命令处理器 | 启用沙箱时，在网络关闭、文件系统开放的状态下运行 | 在 Codex 的沙箱之外运行 | 已于 2026-11-17 完成 `80c1279420`。**保持当前覆盖范围。** | **部分目标。** 通过 jjcn 受支持的沙箱和批准路径运行 hook。 |
| `PreCompact` hook 打印的内容 | 会添加到摘要的指令中，每个 hook 的文本在 10,000 个字符处截断，并带有标记 | 在 Codex 自己撰写摘要时相同；由模型提供方执行的压缩（远程压缩）没有可添加这些内容的指令 | 已于 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** 将 hook 输出传入接受指令的压缩流程。 |
| `CLAUDE_ENV_FILE` | 对于 `SessionStart`、`Setup`、`CwdChanged` 和 `FileChanged`：一个文件，其文本会在之后的每条命令执行前运行 | 用于 `SessionStart` 和 `CwdChanged`；文件中的赋值（`NAME=value`、`export NAME=value`，以及 `export -p` 打印出的 `declare -x NAME=value`）会添加到会话后续命令（`Bash`）的环境中。值按 shell 读取它们的方式读取，包括引号和 `~`，其中 `$NAME` 和 `${NAME}` 取自该命令的环境，因此 `export PATH="$PATH:./node_modules/.bin"` 会追加到该命令的 `PATH`；包含其他任何 shell 代码的行（其他命令、命令替换、`${NAME:-...}`）会被忽略 | 已于 2026-11-21 完成。**留待 jjcn。** Codex 没有 `Setup` 或 `FileChanged` 事件可用于提供该文件。 | **完整目标。** 支持文档中记载的按事件区分的环境文件行为。 |
| 输入中的 `permission_suggestions` 和 `custom_instructions` | Claude Code 为 `PermissionRequest` 建议的规则更新；为 `PreCompact` 随 `/compact` 给出的指令 | 存在：前者始终为空列表，后者始终为 `null`，因为 Codex 两者都没有 | 已于 2026-11-20 完成 `f987126bd2`。**保持当前覆盖范围。** | **完整目标。** 从批准请求中暴露真实的权限建议和可用的自定义指令。 |
| `CwdChanged` | 当主对话中的 shell 命令更改工作目录时运行，带有 `old_cwd` 和 `new_cwd`；没有匹配器。它的 hook 可以写入 `CLAUDE_ENV_FILE`，其中的变量会传递到后续命令，直到下一次变更将其清除；`watchPaths` 设置 `FileChanged` 监视的对象 | 当 `Bash` 更改下一次调用启动时所在的目录时，行为相同。`watchPaths` 和 `systemMessage` 会被忽略 | 已于 2026-12-01 完成 | **部分目标。** `FileChanged` 和 `watchPaths`。 |
| `CLAUDE_CODE_SIMPLE` | 不运行任何 hook | 不运行 Claude Code 设置文件或插件中的任何 hook；Codex 自己的 hook（`config.toml`、`hooks.json`）仍会运行 | 已于 2026-12-01 完成 | — |
| `command`、`http` 和 `mcp_tool` 处理器上的 `onFailure` | 较新版本：`"block"` 会让失败、超时或无法启动的处理器阻塞该操作，`"continue"` 则让操作继续（`command` 和 `http` 从 2.1.295 起，`mcp_tool` 从 2.1.328 起） | 相同：使用 `"block"` 时，无法启动、超时、失败（HTTP 错误、MCP 失败）、以 0 或 2 以外的退出码退出或打印无法解析的 JSON 的处理器，都按退出码 2 处理（对 `PermissionRequest` 而言即为拒绝）；不适用于 `Stop`、`SubagentStop` 或在后台运行的处理器。MCP 工具在 `PreToolUse` 和 `UserPromptSubmit` 上返回的非空回答不计为失败 | 已于 2026-12-01 完成 | — |
| `Interrupt` | 较新版本（2.1.335）：当一次中断结束主对话的轮次时运行（`Esc`、停止请求、导致该轮次结束的拒绝、回退），在 Claude Code 退出时不运行。输入包含 `source`（`user`、`session`、`system`；也是 `matcher` 匹配的对象）、`reason`（`stop`、`permission_denied`、`rewind`、`other`）以及可选的 `via`（`terminal`、`client`）。除 `terminalSequence` 外，输出和退出码都会被忽略；`async` 和 `asyncRewake` 会被忽略；没有 `prompt` 或 `agent` 处理器；默认 30 秒 | Codex 自己的同名事件：在主线程的一轮对话被中断时运行，绝不在子代理中运行。输入没有 `source`、`reason` 和 `via`（它有 `turn_id` 和 `model`），也不应用 `matcher`，因此每个处理器都会运行。输出中的 `systemMessage` 会作为警告显示。命令处理器有 1 秒，或其 `timeout` 指定的时间，最多 3 秒 | 已完成（上游 Codex）。**留待 jjcn。** | **完整目标。** 为 `Interrupt` 提供 Claude Code 的输入字段、`source` 匹配器和 30 秒超时，并在 Claude Code 结束一轮对话的每种情况下运行它。 |
| `asyncRewake` | 命令处理器在后台运行，受其 `timeout` 限制；当它以退出码 2 退出时，其 stderr（stderr 为空时为 stdout）会作为系统提醒到达模型，并唤醒空闲会话；较新版本在连续 8 次唤醒后停止唤醒它，该数量由 `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` 设置（2.1.333）。在 `Interrupt` 中忽略 | 除 `SessionEnd` 外，每个事件都相同；在 `SessionEnd` 上，处理器作为普通处理器运行。提醒中会写明 hook 的事件和工具（`PostToolUse:Write hook blocking error from command "<COMMAND>": <OUTPUT>`），而 Claude Code 的提醒对每个事件都写 `Stop`。连续唤醒次数从用户最后一条提示开始计算，无论该通知是启动了一轮对话还是到达了正在运行的一轮；超过上限后，通知不会启动新一轮，而是在下一轮被读取；`0` 会关闭该上限，`Stop` hook 也是如此。子代理、处于 Plan 模式的会话、用户刚刚中断的会话，以及已关闭唤醒的会话（[long-running-work.md](long-running-work.md)）会在它们的下一轮读取它 | 已于 2026-12-15 完成 | — |
| 作为命令处理器输出第一行的 `{"async": true}` | hook 从那一刻起在后台继续运行，没有时间限制；事件继续进行，如同该 hook 已结束且没有输出，而它之后打印的 JSON 输出中的 `systemMessage` 和 `additionalContext` 会到达模型 | 对于 Claude Code 设置文件和插件中的命令处理器，除 `SessionEnd` 外的每个事件都相同；Codex 自己的 `hooks.json` 中的 hook 不会打印这一行。后台运行且以非 0 退出码退出的 hook 会显示为失败的 hook | 已于 2026-12-15 完成 | — |

`prompt` 或 `agent` hook 可能对每次工具调用都运行，因此至少要在 `[hooks.models]` 中把 `default` 和 `haiku` 映射到一个较小的 Codex 模型。

### Claude 工具集

向模型提供的是 Claude Code 自己的工具，因此 Claude Code 配置中的 hook 匹配器和工具名可以一一对应。没有针对这一点的设置。

这些工具所代表的 Codex 工具不再提供，调用这些工具会得到 `unsupported call: <name>` 的回应：`exec_command`、`apply_patch`、`update_plan`、`view_image`、`request_user_input`、`spawn_agent`、`list_mcp_resources`、`read_mcp_resource` 以及独立的 web 搜索；在提供 `SendMessage` 时，还包括 `send_input` 和 `resume_agent`，或 v2 的 `followup_task`。

每个 Claude 工具都采用 Claude Code 的参数和描述，把工作交给它所替代的 Codex 工具，并向模型返回 Claude Code 的结果文本。审批提示与策略、沙箱、命令规则、事件、TUI 以及该轮次的 diff 仍由 Codex 负责。

各工具的实现方式如下：

| Claude 工具 | 替代 | 交由 Codex 执行 | 由该层添加 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- | --- |
| `Bash` | `exec_command` | 运行命令（按超时限制单次执行；`run_in_background` 作为持续运行的进程；`interactive` 作为终端中的进程），以及 shell、审批、沙箱、命令规则和事件；本身是 `apply_patch` heredoc 的命令会按补丁应用 | 参数（`command`；`timeout`，单位为毫秒，默认 2 分钟，最大 10 分钟；`description`；`run_in_background`；`dangerouslyDisableSandbox`，发送时使用 `sandbox_permissions: "require_escalated"`，并以 `description` 作为理由；Codex 的 `interactive`、`prefix_rule` 和 `additional_permissions`，见下一张表），结果文本（输出经裁剪并截断到模型的上限；失败命令的 `Exit code N` 和输出；`(Bash completed with no output)`）；`cd` 留下的工作目录会沿用到下一条命令 | 2026-11-17 完成 `c14ae9210a`；工作目录相关功能于 2026-11-20 完成 `897f7f4914`；`exec_command` 的参数、Windows 指引和 Guardian 的审查于 2026-12-07 完成。**保持当前覆盖范围。** | **部分目标。** 通过 jjcn 执行器覆盖任务句柄、通知和超时生命周期。 |
| `Read` | `view_image` | 在该轮次的沙箱下通过执行器文件系统读取；图像（`png`、`jpg`、`jpeg`、`gif`、`webp`）交给 `view_image` | 参数（`file_path`、`offset`、`limit`、`pages`、`allow_large`；图像的 `detail`，见下一张表），从 1 开始的 `N<TAB>line` 编号，未指定 `limit` 时的 256 KB 限制，25,000 token 限制，拒绝二进制文件和目录，空文件与短文件提醒，以及“file does not exist”消息；notebook 按单元格处理；PDF 按页处理，使用 poppler 的 `pdftoppm` 和 `pdftotext` | 2026-11-17 完成 `c14ae9210a`；notebook 和 PDF 于 2026-11-20 完成 `897f7f4914`；环境和 `detail` 于 2026-12-07 完成。**保持当前覆盖范围。** | **部分目标。** 覆盖当前提供方所支持的其余文件格式和大小处理行为。 |
| `Write` | `apply_patch` | 写入，以补丁形式进行，目标文件获得内容的精确字节；审批、沙箱、补丁事件、该轮次的 diff 和回退由 Codex 负责 | 参数（`file_path`、`content`），已存在的文件须先读取且此后未被修改的规则，以及相关消息 | 2026-11-17 完成 `c14ae9210a`；环境和 Guardian 的审查于 2026-12-07 完成。**保持当前覆盖范围。** | **完整目标。** 通过 jjcn 的文件与审批流水线，匹配直接写入的结果和编码行为。 |
| `Edit` | `apply_patch` | 写入，方式与 `Write` 相同，每一行保留原有的换行符，文件保留原有编码 | 参数（`file_path`、`old_string`、`new_string`、`replace_all`），精确匹配（未找到，或在未指定 `replace_all` 时匹配到多处，均拒绝），先读规则，以及相关消息 | 2026-11-17 完成 `c14ae9210a`；环境和 Guardian 的审查于 2026-12-07 完成。**保持当前覆盖范围。** | **完整目标。** 通过 jjcn 的文件流水线，匹配文件编辑输出和补丁语义。 |
| `Glob` | 无（随 `Bash` 提供） | 列出并排序，具体通过 `exec_command` 运行 `rg --files --glob <pattern> --sort=modified --no-ignore --hidden`（沙箱、审批、命令规则、事件）；目录检查通过执行器文件系统进行 | 参数（`pattern`、`path`），绝对模式拆分为其所在目录和其余部分，前 100 个文件和截断提示，缩短工作目录内的路径，`No files found`，以及“directory does not exist”和“not a directory”消息 | 2026-11-18 完成 `092e61dcc8`；环境相关功能于 2026-12-07 完成。**保持当前覆盖范围。** | — |
| `Grep` | 无（随 `Bash` 提供） | 搜索，与 `Glob` 一样作为一条 `rg` 命令通过 `exec_command` 运行，随后对包含匹配的文件排序，最新的在前；路径检查通过执行器文件系统进行 | 参数（`pattern`、`path`、`glob`、`type`、`output_mode`、`-i`、`-n`、`-A`、`-B`、`-C`、`context`、`multiline`、`head_limit`、`offset`），Claude Code 的 ripgrep 参数（包含隐藏文件、排除 VCS 目录、`--max-columns 500`），`head_limit`（默认 250，0 表示全部）与 `offset` 及分页提示，缩短的路径，各输出模式的文本（`Found N files`、`No matches found`、`Found N total occurrences across M files.`），以及“path does not exist”消息 | 2026-11-18 完成 `092e61dcc8`；环境相关功能于 2026-12-07 完成。**保持当前覆盖范围。** | — |
| `WebSearch` | `web.run`（独立搜索） | 搜索本身、其后端和设置（`web_search` 模式、位置、过滤器）、相关事件和 TUI | 参数（`query`，至少 2 个字符；`allowed_domains`，作为搜索的域名过滤器发送；`blocked_domains`，作为查询中的 `-site:` 运算符发送；两者不能同时使用），带 Claude Code 来源提醒的结果文本 | 2026-11-18 完成 `5e56c5502a`。**保持当前覆盖范围。** | **部分目标。** 在搜索后端支持的情况下，使用等价的结果形态和过滤器。 |
| `WebFetch` | 无（新增） | 请求通过 `exec_command` 中的 `curl` 命令发出，涉及沙箱、受管网络代理及其按主机进行的审批、命令规则、审批提示和事件；对 `prompt` 的回答由会话的模型客户端给出 | 参数（`url`、`prompt`），URL 检查（最多 2000 个字符、不带凭据、主机名带点），HTTP 升级为 HTTPS，同一站点重定向（添加或去掉 `www.`）最多跟随 10 次，其他重定向按 Claude Code 的格式报告，10 MB 大小限制和 60 秒时限，HTML 转换为 Markdown，15 分钟缓存，发给辅助模型的提示词（采用 Claude Code 的引用规则和预批准的文档主机），以及结果文本；当该轮次有多个环境时接受 `environment_id`，与 `Bash` 相同 | 2026-11-18 完成 `5e56c5502a`；环境相关功能于 2026-12-07 完成。**保持当前覆盖范围。** | **部分目标。** 在已授权执行器上，覆盖受支持内容的输出文件和结果处理。 |
| `TodoWrite` | `update_plan` | 列表作为计划发送；包括 TUI 的计划显示、计划事件，以及 Plan 模式下的拒绝 | 参数（由 `content`、`status`、`activeForm` 组成的 `todos`），校验（两种形式均非空），描述，结果文本；进行中的步骤显示其 `activeForm` | 2026-11-18 完成 `bf914e9b33`、`a965a5c156`。**保持当前覆盖范围。** | — |
| `AskUserQuestion` | `request_user_input` | 提问，涉及 TUI 的问题面板、提供该工具的模式、根线程规则、取消操作和记录的答案 | 参数（1–4 个 `questions`，每个包含 `question`、`header`，2–4 个 `options` 且每个包含 `label`、`description` 和 `preview`，另有 `multiSelect`），唯一性校验，描述，结果文本（`"question"="answer"`，带 `selected preview:` 和 `user notes:`）；多个选项和预览会随问题一起传到问题面板 | 2026-11-18 完成 `bf914e9b33`。**保持当前覆盖范围。** | **完整目标。** 在 jjcn 能跨客户端提供的前提下，支持 Claude 的完整输入 schema。 |
| `Agent` | `spawn_agent`（multi-agent v1 或 v2，视该轮次所用版本而定） | 启动代理（角色、模型、深度和线程限制、沙箱继承、TUI 事件），通过 Codex 的代理状态订阅等待（与 `wait_agent` 相同），以及后台代理的完成通知 | 参数（`description`、`prompt`、`subagent_type`、`model`、`effort`、`run_in_background`；multi-agent v2 下的 `name`；设置 `multi_agent_v2.expose_spawn_agent_service_tier` 时的 Codex `service_tier`），描述中列出代理类型及其工具和代理可运行的模型，将 `general-purpose` 作为 Codex 的默认角色，将 `fork` 作为 Codex 的完整历史分叉，未知类型时使用 Claude Code 的消息，结果文本（代理的最终消息缩进显示在标明其为子代理输出的标题下，随后是 agentId） | 2026-11-18 完成 `bf914e9b33`；fork、`name`、`service_tier` 和 `spawn_agent` 的设置于 2026-12-07 完成。**保持当前覆盖范围。** | **部分目标。** 覆盖本地代理生命周期、团队协作和结果交付。 |
| `SendMessage` | multi-agent v1 下的 `send_input` 和 `resume_agent`，或 v2 下的 `followup_task` | 负责投递消息。在 multi-agent v1 下交给 `send_input`，若代理已关闭，则先用 `resume_agent` 重新打开；在 v2 下交给 `followup_task`。代理的新结果通过 Codex 的完成通知进入对话 | 参数（`to`、`message`、`summary`），描述，拒绝情形（`to` 为空、`"*"`、结构化消息、不是本会话启动的代理），Claude Code 的结果文本，以及重新打开的 v1 代理再次结束后将其关闭 | **推迟到 jjcn。** | 2026-12-15 完成。 |
| `Skill` | 无（新增） | Codex 为该轮次列出的技能，从本机读取 | 参数（`skill`、`args`），描述，拒绝情形（`Unknown skill: <name>`、`disable-model-invocation`），与 `/<name> <args>` 相同的展开方式，结果文本 | 2026-11-20 完成 `f987126bd2`。**保持当前覆盖范围。** | — |
| `NotebookEdit` | `apply_patch` | 写入，以补丁形式进行，与 `Write` 相同 | Claude Code 的参数和校验，notebook 须先读取且此后未被修改的规则，对其单元格的编辑，以及相关消息 | 2026-12-01 完成；环境和 Guardian 的审查于 2026-12-07 完成。 | — |
| `ListMcpResourcesTool`、`ReadMcpResourceTool` | `list_mcp_resources`、`read_mcp_resource` | 向服务器发出的请求，以及调用所指的服务器归哪个环境所有 | Claude Code 的名称、参数（`server`；`server` 和 `uri`）和结果文本，资源的二进制内容保存到文件，读取的资源按模型的预算截断；沿用 Codex 工具的部分包括 `cursor`、`environment_id`，以及尚未启动的服务器 | 2026-12-01 完成；环境相关功能于 2026-12-07 完成。 | — |
| `LSP` | 无（新增） | 仅访问所询问的文件，通过该轮次沙箱下的执行器文件系统进行 | 参数（`operation`、`filePath`、`line`、`character`、`query`），该文件适用 Claude Code 的 `Read` 规则；已启用插件声明的语言服务器在本机沙箱之外作为子进程运行 | 2026-11-30 完成。 | — |
| `Monitor` | 无（新增） | 负责将命令作为后台命令启动，包括审批、沙箱和事件；`write_stdin` 仍可读取其输出 | 参数（`command`、`description`、`timeout_ms`、`pattern`），其输出行以 `<monitor_event>` 消息投递，这些消息会在空闲会话中启动一轮对话 | **推迟到 jjcn。** | 2026-11-20 完成 `aaa300e67a`。 |
| `CronCreate`、`CronList`、`CronDelete` | 无（新增） | 无 | 参数（`cron`、`prompt`、`recurring`；`id`），会话中的作业，每个到期时以 `<scheduled_prompt>` 消息投递 | **推迟到 jjcn。** | 2026-11-20 完成 `aaa300e67a`。 |

哪些 Codex 工具会保留，以及在什么情况下提供 Claude 工具：

- `write_stdin` 保留，用于读取后台命令的输出、停止该命令，以及向以 `interactive` 启动的命令输入内容。
- `SendMessage` 与 `Agent` 一同提供，前提是该轮次包含它用于转交消息的 Codex 工具（`send_input` 和 `resume_agent`，或 v2 的 `followup_task`），并取代这些工具。
- Codex 的其他代理工具（`wait_agent` 和 `close_agent`，或 v2 的 `send_message`、`wait_agent`、`interrupt_agent` 和 `list_agents`）与 `Agent` 和 `SendMessage` 并存。
- 其余所有 Codex 工具（托管 web 搜索、MCP 工具等）照旧提供。
- 模型基础指令末尾会有一段说明，指出其中提到的每个 Codex 工具由哪个已提供的工具承担其工作。
- 一个轮次中有多个执行环境时，`Bash`、`Read`、`Write`、`Edit`、`NotebookEdit`、`Glob`、`Grep`、`WebFetch` 和 `LSP` 接受 `environment_id`，不带该参数的调用会被拒绝。
- 只有一个环境时，仅 `Bash` 提供 `environment_id`，且仅在 Codex 的 `per_environment_context` 功能开启时如此；指定其他环境的调用会被拒绝。
- 没有 `Bash` 的轮次（shell 被关闭，或被工具策略移除）不会获得 `Glob`、`Grep` 和 `WebFetch`。
- 某个轮次如果经设置后没有任何核心工具，例如用于生成回顾或标题的线程，则不会获得任何 Claude Code 工具。

与 Claude Code 工具行为不同的地方如下：

| 工具 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `Bash`：描述 | Claude Code 的描述，包含其沙箱设置以及提交和拉取请求的署名行 | Claude Code 关于提交和拉取请求的说明，遵循 `includeGitInstructions` 和 `attribution`，并以一段关于 Codex 沙箱的简短说明替代 Claude Code 的沙箱设置 | 2026-11-17 完成 `c14ae9210a`。Git 说明和署名信息于 2026-12-01 完成（见“设置”）。**保持当前覆盖范围。** 沙箱说明来自 Codex，因为 Claude Code 的沙箱设置不适用于 Codex 的沙箱。 | — |
| `Read`：图像 | 显示 | 需要支持图像输入的模型以及 Codex 的 `view_image` 功能；不具备这两项时，`Read` 会返回 `Read cannot show image files because you do not support image inputs` 或 `This session cannot show images: viewing images is turned off.`。对于按原始分辨率接收图像的模型，`Read` 提供参数 `detail`（`high`，默认值，或 `original`，后者保留图像的精确分辨率）；如果该轮次的所有图像本就按原始分辨率发送，则不提供该参数 | 2026-11-17 完成 `c14ae9210a`。**保持当前覆盖范围。** | **部分目标。** 为受支持的模型匹配图像结果形态。 |
| `Bash`：工作目录 | 只要 `cd` 后仍位于项目、当前工作目录和 `additionalDirectories` 之内，它就会沿用到下一条命令（若超出这些范围，下一条命令会重新从项目开始，结果末尾为 `Shell cwd was reset to <dir>`）；失败的命令、后台命令和子代理执行的命令会使其保持原样。文件工具的相对路径以及 `Glob` 和 `Grep` 的默认目录都会跟随它 | 规则相同，但项目即会话的工作目录（不读取 `additionalDirectories`）。命令成功后会将自己的 `pwd -P` 写入一个专属文件；这一步在审批之后追加，因此审批提示、命令规则和 TUI 显示的命令与给定内容一致，而沙箱可以写入这一个文件。远程执行器上的命令不遵循这一机制。如果命令结束时仍位于起始目录，则保持原有的延续目录不变，因此在同时发出的多个调用中，某个未移动目录的调用不会撤销另一个调用的 `cd`（Claude Code 从 2.1.321 起如此）。工具描述会说明目录何时延续；运行 `cd`、`pushd`、`popd` 或 `chdir` 的后台命令，其结果末尾会带上 Claude Code 的 `Session cwd remains <dir>` 提示（2.1.311、2.1.210）。`Bash` hook 输入中的 `cwd` 是命令开始时（`PreToolUse`）或运行时（`PostToolUse`）所在的目录；文件工具的 hook 则使用会话的工作目录 | 2026-11-20 完成 `897f7f4914`；并行调用、描述和后台提示于 2026-11-21 完成。**保持当前覆盖范围。** 项目就是会话的工作目录，因为 Codex 不识别其他项目目录。 | **完整目标。** 通过执行生命周期实现与 Claude 兼容的项目和目录跟踪。 |
| `Read`：PDF | 不超过 10 页的 PDF 会作为文档整体发送；指定 `pages`（最多 20）时，或模型不支持 PDF 时，各页会用 poppler 的 `pdftoppm` 渲染为 100 dpi 图像；超过 10 页且未指定 `pages` 的 PDF 会被拒绝 | Codex 的模型不接收 PDF 文档，因此各页总是按 Claude Code 的第二种路径渲染，每一页旁边都附有来自 `pdftotext` 的文本；不支持图像的模型只得到文本。需要 poppler-utils（没有 `pdfinfo` 时长度未知，未指定 `pages` 的读取会取前 20 页）。hook 的 `tool_response` 为 `type: "parts"`，包含 `filePath`、`originalSize` 和 `count`，不含 `outputDir` | 2026-11-20 完成 `897f7f4914`。**保持当前覆盖范围。** | **部分目标。** 为接受相应文档输入的提供方匹配页面媒体和文本响应的形态。 |
| `MultiEdit` | 当前版本已移除 | 不提供 | 2026-11-17 完成 `c14ae9210a`。**保持当前覆盖范围。** | **部分目标。** 将旧版 MultiEdit 视为受支持的批量编辑路径上的可选别名。 |
| `Glob`、`Grep`：搜索程序 | Claude Code 自带的 ripgrep | 使用会话环境中的 `rg`。Codex 自己的发布包会附带一个 `rg`，并将其加入 Codex 运行的每条命令的 PATH；从源码构建的 Codex 没有它，因此需要在那里安装 ripgrep。缺少时，这两个工具会失败并给出说明这一点的消息 | 2026-11-18 完成 `092e61dcc8`。**保持当前覆盖范围。** | — |
| `Glob`、`Grep`：结果超过 1 MiB | ripgrep 的输出最多保留 20 MB；超过后停止 ripgrep，并丢弃最后一行（该行可能不完整） | 如果命令在可写入临时目录的 POSIX shell 下运行，行为相同：当返回的输出从中间截断时（Codex 保留前 512 KiB 和后 512 KiB），搜索会再运行一次，将结果写入该机器上由工具自行创建的目录中的文件；文件达到 20 MB 时停止 ripgrep（在 bash 下为 40 MB，因为 bash 以更大的块计算该限制）。在其他情况下，结果会丢失中间部分，因此计数和后续分页可能跳过一些结果 | 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** 对受支持的执行器，在配置的限制内保留搜索输出。 |
| `WebSearch`：结果 | 由模型提供方运行的 Anthropic 自有搜索，每次调用最多 8 次搜索，返回链接和模型的评述 | Codex 的搜索输出被包装成 Claude Code 的文本。`blocked_domains` 的效果取决于引擎对 `-site:` 的支持。只提供普通 web 搜索，打开页面由 `WebFetch` 负责 | 2026-11-18 完成 `5e56c5502a`。**保持当前覆盖范围。** | **部分目标。** 映射当前搜索后端提供的过滤行为和结果字段。 |
| `WebFetch`：请求如何发出 | 由 Claude Code 自身发出 | 在运行命令的机器上通过 `curl` 命令（在 PowerShell 或 `cmd` 下为 `curl.exe`）发出，因此该机器上需要 `Bash` 和 `curl`。请求遵循会话规则：如果沙箱内允许网络，或配置了受管网络代理（按主机允许、拒绝或询问），就在沙箱内运行；否则申请在沙箱外运行，形式为 `sandbox_permissions: "require_escalated"`，由 Codex 根据其审批策略批准或拒绝（在 `never` 下拒绝）。审批中会显示 `curl` 命令，适用于 `curl` 的命令规则也会生效。curl 将响应体写入一个文件，该文件位于 jjcn 为该机器临时目录中的每个请求所创建的目录内（未指定临时目录时为 `/tmp`）；读取响应体后，该文件会连同目录一起删除。如果该目录路径上已有其他内容，或沙箱不允许 curl 写入，响应体会改为通过命令输出传递，而命令输出只保留前 512 KiB 和后 512 KiB | 2026-11-18 完成 `5e56c5502a`；超过 1 MiB 的响应体于 2026-11-21 完成；独立目录于 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** 使用原生获取路径，并遵循当前执行器的网络授权。 |
| `WebFetch`：对 `prompt` 的回答 | 单独的小模型 | 由会话的模型以低推理强度作答，以指引作为请求的指令，随后附上页面和 `prompt`，并使用独立的缓存键；这部分 token 不计入会话用量 | 2026-11-18 完成 `5e56c5502a`。**保持当前覆盖范围。** | **部分目标。** 映射到已配置的评判模型，并在提供方报告用量时计入其用量。 |
| `WebFetch`：缓存 | 15 分钟，整个进程共享 | 15 分钟，按会话保存；页面到期即丢弃，即使之后没有获取请求也是如此 | 2026-11-18 完成 `5e56c5502a`；到期处理于 2026-11-21 完成。**保持当前覆盖范围。** 进程共享缓存会把在另一个会话的网络沙箱中获取的页面交给某个会话。 | — |
| `WebFetch`：深层嵌套页面 | 转换为 Markdown；较新版本（2.1.323）转换更快、占用内存更少 | 在异步线程之外转换；元素嵌套超过 1,000 层的页面会以纯文本给出，每个块一行，因为转换器每深入一层递归一次 | 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** 在有界解析器内匹配更深文档的转换行为。 |
| `WebFetch`：表格 | 每个单元格都保留在所在列中，空单元格也是如此（较新版本，2.1.323） | 空单元格、行标题（正文行中的 `<th>`）以及跨列单元格也采用同样处理：带 `colspan` 的单元格之后，会为它跨过的每个后续列补一个空单元格（最多 1,000 个，单个页面最多 10,000 个）。带 `rowspan` 的单元格会在下方各行中，为它在该处覆盖的每一列补一个空单元格（2026-12-01 完成） | 2026-11-21 完成。**保持当前覆盖范围。** 文档提到的所有表格转换均已完成。 | — |
| `LSP`：发送给服务器的文件 | `Edit` 和 `Write` 在写入文件时会再次发送该文件；通过其他方式（`Bash`、用户编辑器）修改的文件，会保持服务器上次收到的内容，直到这两个工具之一再次发送它，或后续某次 `LSP` 调用发现它尚未打开并发送它 | `Edit` 和 `Write` 的行为相同，写入后立即发送。此外，在每次 `LSP` 调用和每次此类通知之前，都会将服务器收到过的每个文件与磁盘比较（修改时间和大小），有变化就再次发送，因此通过其他方式做出的修改也能到达服务器；已不存在的文件会被关闭 | 2026-11-30 完成。**保持当前覆盖范围。** | — |
| `TodoWrite`：提供位置 | 在无人参与的会话（`claude -p`、SDK）中提供；交互式会话则改用 `TaskCreate`、`TaskGet`、`TaskList` 和 `TaskUpdate`；较新版本（2.1.233）除非设置 `CLAUDE_CODE_ENABLE_TODO_TOOLS=1`，否则只向较旧的模型（Claude 3.x、Opus 4.0 至 4.7、Sonnet 4.0 至 4.6、Haiku 4.5）提供这些工具 | 始终提供，即使 Codex 自己的计划工具关闭时也是如此（`[tools.update_plan]` 默认关闭）；工具策略将 `TodoWrite` 和 `update_plan` 视为同一个工具，因此列表只要列出其中之一就会提供它，而两者都未列出则会移除它；不检查模型，也不读取 `CLAUDE_CODE_ENABLE_TODO_TOOLS` | 2026-11-18 完成 `a965a5c156`。**保持当前覆盖范围。** 这里的模型是 Codex 的模型，较新版本的模型列表并未列出它们，而且 Codex 没有可替代提供的任务工具。 | — |
| `Agent`：已回答的代理 | 保留 | 在 multi-agent v1 下，它会关闭以释放线程：前台代理在答案返回后或调用被中断时关闭，后台代理在结束时关闭，其结果仍会加入对话。`SendMessage` 会用所携带的消息将其重新打开。在前台代理给出答案后，Codex 还会追加自己的完成通知 | 2026-11-18 完成 `bf914e9b33`；后台代理和被中断的代理于 2026-11-21 完成。**保持当前覆盖范围。** | 通过 `SendMessage` 恢复的功能于 2026-12-15 完成。 |
| `Write`、`Edit`：先读取文件 | 已存在的文件必须先读取；较新版本会将针对该文件的 `cat`、`head` 等操作视为读取，并允许较新的模型修改无需询问即可读取的未读文件 | 始终要求先读取，且只有 `Read` 调用才算数 | 2026-11-17 完成 `c14ae9210a`。**保持当前覆盖范围。** | **完整目标。** 通过 jjcn 的文件状态落实 Claude 的先读后写和先读后改规则。 |
| `Write`：非 UTF-8 文件 | 较新版本（2.1.299）会保留字节顺序标记，并拒绝覆盖 Windows-1252、Shift-JIS、GBK 或 UTF-16BE 编码的文件；参考源码会把这类文件覆盖为 UTF-8，并将带字节顺序标记的 UTF-16 文件写成不带标记的 UTF-16 | 带小端字节顺序标记的 UTF-16 文件会以带该标记的 UTF-16 写入；其他任何非 UTF-8 文件都会以 UTF-8 覆盖，且不保留 UTF-8 字节顺序标记。写入在审批、补丁事件和补丁摘要中表现为对该文件的更新，其 diff 以 `Read` 所显示的文件为基准；如果调用读取文件后文件字节发生变化，写入会失败。回退会恢复原字节 | **推迟到 jjcn。** | 2026-12-15 完成。** 完整目标。**像较新版本那样拒绝其他编码的文件，并保留 UTF-8 字节顺序标记。 |
| `Edit`：非 UTF-8 文件 | 以 UTF-16 小端字节顺序标记开头的文件会按 UTF-16 编辑，并在写回时保留该标记；较新版本（2.1.333）会拒绝字节数为奇数的文件，因为编辑会丢弃最后一个字节。参考源码会将其他任何文件按 UTF-8 读取，写回时对所有不能按 UTF-8 解码的内容使用替换字符 | 带该标记的 UTF-16 文件处理相同，编辑在文件中表现为一次更新，与 `Write` 相同；字节数为奇数或包含半个代理对的文件会被拒绝。其他任何非 UTF-8 文件也会被拒绝，以免其字节被替换 | **推迟到 jjcn。** | 2026-12-25 完成。 |
| `Read`：非 UTF-8 文本 | 以 UTF-16 小端字节顺序标记开头的文件会按 UTF-16 读取（较新版本，2.1.299），许多没有标记的 UTF-16 文件也是如此（2.1.348）；其他文本按 UTF-8 读取 | 带标记的文件处理相同，不论文件大小；没有标记的 UTF-16 文件与其他文本一样按 UTF-8 读取，对非 UTF-8 内容使用替换字符 | **推迟到 jjcn。** | **部分目标。** 识别没有字节顺序标记的 UTF-16 文本。 |
| `AskUserQuestion`：`multiSelect` 与选项 `preview` | 可以勾选多个选项，答案会用 `, ` 连接；在单选问题中，聚焦选项的预览会以 Markdown 渲染在选项旁的框中，所选选项的预览会在 `selected preview:` 之后传给模型 | 基本相同，区别在于预览是选项下方的纯等宽文本，最多 12 行，每行截断到面板宽度。在问题面板中，按空格键或选项编号即可勾选，未勾选任何选项时按 Enter 会选择高亮选项；通过 ACP 时，可多选的问题接收以逗号分隔的列表 | **推迟到 jjcn。** | 2026-12-15 完成。 |
| `Read`：25,000 token 限制 | 按模型的 token 计数 | 按每 token 四个字节估算，因此 token 密度高的文件在这里能通过，在 Claude Code 中则不能 | 2026-11-17 完成 `c14ae9210a`。**保持当前覆盖范围。** | **部分目标。** 在提供方提供分词器时使用它，并在文档中说明回退估算方式。 |
| `Write`、`Edit`：恢复前读取的文件 | 从转录记录中重新获知（`--resume`、`--continue`）：当时被完整读取或按其内容写入的文件；编辑过的文件依据恢复时磁盘上的内容重新获知；从 2.1.212 起，用 `offset` 或 `limit` 读取的文件也包括在内 | 从恢复（或分叉）后的对话中重新获知：完整读取过的文件，依据读取返回的行；写入过的文件，依据写入的内容；编辑过的文件，将先前的编辑重新应用到其内容上；最后一次使用为带 `offset` 或 `limit` 的读取的文件，依据其当时的修改时间和大小，会话历史会将这些信息与该次读取一起保存；在不知道完整内容时编辑过的文件必须重新读取 | 2026-11-21 完成。**保持当前覆盖范围。** Codex 恢复时所依据的是对话；其中保存的信息会被使用。 | — |
| `Read`：管道与设备 | 管道会作为流读取，可由中断终止；会阻塞或永不结束的设备文件（`/dev/stdin`、`/dev/tty`、`/dev/zero`、`/dev/random` 等）会被拒绝，而 `/dev/null` 等其他特殊文件会被读取 | 除常规文件和目录外，所有文件都会被拒绝，包括管道和 `/dev/null` | 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** 按配置的文件系统策略匹配受支持的特殊文件错误。 |
| `Glob`、`Grep`：提供位置 | 较新版本在 macOS 和 Linux 上不提供它们，模型会通过 `Bash` 使用 `find` 和 `grep` | 始终随 `Bash` 提供 | 2026-11-18 完成 `092e61dcc8`。**保持当前覆盖范围。** 当 Claude Code 自带的 `find` 和 `grep` 可在 `Bash` 中代替这些工具时，Claude Code 会省略它们；Codex 没有这种替代机制。 | — |
| `WebFetch`：时限 | 每个请求 60 秒；从 2.1.268 起，整次获取限时 5 分钟（`CLAUDE_CODE_WEBFETCH_DEADLINE_MS`）；较新版本会在 30 秒没有数据后让获取失败（`CLAUDE_CODE_WEBFETCH_SILENCE_MS`，2.1.333；从 2.1.336 起默认 30 秒；设为 `0` 可关闭） | 每个请求 60 秒，整次获取限时 5 分钟（`CLAUDE_CODE_WEBFETCH_DEADLINE_MS`），超过后调用失败，错误措辞由本 fork 自行确定。不读取 `CLAUDE_CODE_WEBFETCH_SILENCE_MS`。如果站点不发送任何数据，会一直等到 60 秒结束 | 2026-11-18 完成 `5e56c5502a`；总时限于 2026-12-01 完成。 | **完整目标。** 在 `CLAUDE_CODE_WEBFETCH_SILENCE_MS`（默认 30 秒）内未收到数据时，让获取失败。 |
| `Agent`：结果 | 代理的回答，接着是其 id（`agentId: ... (use SendMessage ...)`）和一个 `<usage>` 块；hook 的 `tool_response` 还包含 `totalToolUseCount`、`totalDurationMs`、`totalTokens` 和 `usage`，后台代理还带有 `outputFile` | 代理的回答缩进显示在标题下（见“`Agent`：结果如何到达模型”），随后是按 Claude Code 方式给出的 id，与 Claude Code 一样对 `Explore` 和 `Plan` 省略该 id；没有 `<usage>` 块。`tool_response` 包含 `status`、`agentId`、`content`（即回答本身）和 `prompt` | 2026-11-18 完成 `bf914e9b33`。**推迟到 jjcn。** 计数和用量需要 Codex 的代理 API 来报告。 | **完整目标。** 在整个生命周期中输出 Claude 代理结果和状态转换。 |
| `Bash`：hook 的 `tool_response` | `stdout`、`stderr`、`interrupted` 等（`isImage`、`returnCodeInterpretation`、`backgroundTaskId`、`persistedOutputPath` 等） | `stdout`、`stderr`、`interrupted`、`isImage`，以及命令仍在运行时的 `backgroundTaskId`，其第一秒的输出放在 `stdout` 中。当 `write_stdin` 调用看到后台命令结束时，`PostToolUse` 会再次运行，传入同一个对象（其中包含该命令的输出），并仅以 `{command}` 作为 `tool_input` | 2026-11-17 完成 `c14ae9210a`。**推迟到 jjcn。** 其他字段需要 Codex 的执行器来报告。 | **部分目标。** 从 jjcn 的任务注册表输出其余后台和中断字段。 |
| `NotebookEdit`、`ListMcpResourcesTool`、`ReadMcpResourceTool` | 提供（较新版本中通过工具搜索找到） | 直接提供：`NotebookEdit` 采用 Claude Code 的实现（其校验、单元格 ID、notebook 以单个空格缩进写入、须先读取且此后未被修改），基于补丁运行时；资源工具基于 Codex 自有的工具，直接提供，或者对 Codex 将资源工具置于其工具搜索之后的模型，通过该搜索找到；资源的二进制内容不论大小都保存到文件。过长的资源会按文本片段逐段截断，每段保留开头、结尾、`uri` 和 `mimeType`。沿用 Codex 工具的部分：`ListMcpResourcesTool` 的 `cursor`，并在列表后附一句给出下一页的游标；两个工具都带 `environment_id`，当多个环境中存在同名服务器时用它区分（此时列出的每个资源也会带上该字段）；在列出全部服务器后，还会给出尚未启动的服务器名称，调用时指名其中一个即可启动它。只有拥有该服务器的环境的 hook 会运行。对于未知服务器，错误由 Codex 给出，且发生在任何 hook 运行之前 | 2026-12-01 完成；环境相关功能以及 Guardian 对 `NotebookEdit` 的审查于 2026-12-07 完成 | — |
| `Read`：`allow_large` | 较新版本（2.1.296）：当上下文有空间时，模型可在一次调用中读取超出通常限制的文本文件 | 支持：超出通常限制，上限为模型上下文窗口的十分之九减去对话已用部分 | 2026-12-01 完成 | — |
| 会话上限：`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`、`CLAUDE_CODE_MAX_SUBAGENTS_PER_SESSION`、`CLAUDE_CODE_MAX_WEB_SEARCHES_PER_SESSION` | 较新版本：最多同时运行 20 个子代理（2.1.217；可用一个由普通数字组成的正整数调整该值），超过后启动子代理会失败并提示 `Concurrent subagent limit reached`；每个会话的总数不设上限（从 2.1.224 起）；超过 200 次搜索（或所设置的数量）后，`WebSearch` 会返回一条通知，让模型基于已有结果继续 | 若设置了并发上限，则使用会话的 `[agents] max_concurrent_threads_per_session`，其优先级高于 Codex 配置文件中的值（单次运行中 `-c` 的优先级更高），拒绝时使用 Codex 的提示；若未设置，则采用 Codex 自己的上限（6）。总数不设上限。`WebSearch` 会统计每个 Codex 线程的搜索次数（子代理单独计数），超过上限后返回一条由本 fork 拟定措辞的通知，因为文档未给出措辞 | 2026-12-01 完成 | — |
| `Bash`：`interactive` | 无此参数 | `interactive: true` 会在保持打开、可接收输入的终端中启动命令（例如 REPL、调试器、会提问的命令）。调用约一秒后返回，给出命令 ID 和目前的输出，之后可用 `write_stdin` 向其中输入。仅在 Codex 的统一执行和终端开启时提供；在其他情况下，设置了该参数的调用会在任何内容运行前被拒绝。未以该参数启动的命令无法接收输入。此时 `write_stdin` 只能读取其输出或中断它，并会说明这一点 | 2026-12-02 完成 | — |
| `Bash`：`prefix_rule` 与 `additional_permissions` | 无此参数 | 采用 Codex 的参数，名称也沿用 Codex。`prefix_rule` 仅在 `dangerouslyDisableSandbox: true` 时可用。它把命令开头的若干词作为命令规则提出，使之后以这些词开头的命令无需审批。`additional_permissions` 仅在 Codex 的执行权限审批开启时提供。它在命令继续受沙箱约束的前提下，提供命令所需的、超出沙箱权限的文件或网络访问，发送时使用 `sandbox_permissions: "with_additional_permissions"`，并以 `description` 作为理由。同时传入 `additional_permissions` 和 `dangerouslyDisableSandbox` 的调用会被拒绝 | 2026-12-02 完成 | — |
| `Bash`：作为补丁的命令 | 作为命令运行 | 由 `apply_patch` heredoc 组成的命令不会运行。Codex 会将其作为补丁应用，并带有补丁的审批、事件和 diff。其 `PermissionRequest` hook 输入中的工具名为 `apply_patch` | 2026-12-02 完成 | — |
| `Bash`：输出超出模型上限 | 超过 30,000 个字符时保存到文件（见“尚未实现”下的“长结果”） | 只截断一次，上限取模型的截断策略与 10,000 个 token 中的较小者，按该策略的单位计算，并使用 Codex 关于被截断内容的提示。若设置了 `BASH_MAX_OUTPUT_LENGTH`，则用它替代以上两者（每 token 四个字符）。在本机执行的命令，其完整输出还会保存到一个文件，模型会得到该文件路径，前提是 `[harness]` 下的 `spill_long_output` 处于开启状态 | 2026-12-02 完成 | 文件相关功能于 2026-11-20 完成 `f1627b6dc9`。 |
| `Bash`：被 Codex 拒绝的命令 | Claude Code 的拒绝 | Codex 审批路径的拒绝信息，以所调用工具的名称为开头：`Bash failed: ...` | 2026-12-02 完成 | — |
| `Bash`：后台命令的时限 | 较新版本（2.1.285）：在无人值守的会话（`-p`、Agent SDK 应用、CI 任务、云会话）中，后台命令会在 30 分钟后停止，或按随 `run_in_background` 传入的 `timeout` 停止，最长 2 小时；因超时转入后台的命令，从转入时起算 30 分钟；在提示词为文本的 `-p` 运行中，这两个默认值均为 10 分钟。更大的 `BASH_DEFAULT_TIMEOUT_MS` 会替代默认值；若有效上限（取 `BASH_MAX_TIMEOUT_MS` 与 `BASH_DEFAULT_TIMEOUT_MS` 中的较大者）超过 2 小时，则该值成为最大时限。模型会收到 `Background command "<description>" was stopped after reaching its background time limit`。有人值守的会话（终端、桌面应用、VS Code 扩展）没有此限制，后台命令的 `timeout` 在这些会话中也不起作用。较新版本（2.1.336）新增 `BASH_DEFAULT_BACKGROUND_TIMEOUT_MS`，用于延长 Agent SDK 和云会话中后台命令的默认时限，不影响前台超时 | 规则相同，但不读取 `BASH_DEFAULT_BACKGROUND_TIMEOUT_MS`。`jjcn exec` 是带文本提示词的无人值守运行（10 分钟）；`jjcn app-server` 无人值守（30 分钟），包括 Python SDK 启动的实例，除非以 `--attended` 启动；TUI 以 `--daemon` 启动的后台服务器也是如此；TUI、`jjcn acp` 和 `jjcn remote-control` 为有人值守；子代理和恢复的线程沿用进程客户端的值守状态。以 `interactive` 启动的命令适用 `run_in_background` 启动命令的时限。达到时限时，命令的进程组会被终止，模型会在 `<background_command_notification>` 中收到 Claude Code 的通知，其中带有命令的 `session_id`（未读输出仍可用 `write_stdin` 读取，退出码为 124）；启动结果会说明该命令将在何时被停止 | 2026-12-09 完成 | **完整目标。** 读取 `BASH_DEFAULT_BACKGROUND_TIMEOUT_MS`，作为无人值守会话的默认后台时限。 |
| `Bash`：来自 Codex 代码模式的调用 | 不适用 | 嵌套调用返回对象而非文本：`stdout`（收集到的全部输出，不截断，除非受 `BASH_MAX_OUTPUT_LENGTH` 限制）、`stderr`、`interrupted`、`isImage`，以及命令结束时的 `exit_code` 和命令仍在运行时的 `backgroundTaskId` | 2026-12-02 完成 | — |
| `Agent`：`subagent_type: "fork"` | 调用者的分叉，带有其完整对话，使用调用者的模型；它在后台运行，且分叉不能再分叉 | Codex 的完整历史分叉：不指定角色，沿用调用者的模型和推理强度（忽略调用中的 `model` 和 `effort`，但不忽略 `service_tier`，且不适用 `CLAUDE_CODE_SUBAGENT_EFFORT`）。由模型选择前台还是后台，阻止分叉再分叉的是 Codex 的深度限制。名为 `fork` 的角色会占用该名称，拒绝规则 `Agent(fork)` 会禁止分叉，`CLAUDE_CODE_FORK_SUBAGENT=0` 也会如此（见“完全兼容”下的“设置、子代理与 MCP 服务器”） | 2026-12-02 完成 | — |
| `Agent`：`name` | 使代理可通过 `SendMessage` 寻址 | 在 multi-agent v2 下，它是代理的任务名称，Codex 的其他代理工具通过该名称寻址（只能使用小写字母、数字和下划线；其他名称会被 Codex 拒绝并说明原因）。未提供时，名称由描述派生。v1 下不提供该参数 | 2026-12-02 完成 | — |
| `SendMessage`：继续代理 | 按代理的 ID 或名称：运行中的代理会在下一次工具调用轮次收到消息；已停止的代理会在后台带着完整历史和该消息恢复，完成后会通知模型；恢复的结果会给出代理的输出文件。通过工具搜索找到 | 规则相同，使用 `Agent` 结果给出的 agentId，或在 multi-agent v2 下使用其名称，结果文本与 Claude Code 相同，但没有输出文件。直接提供。在 multi-agent v1 下，已结束的代理会被关闭；发给刚结束的后台代理的消息会等待其关闭完成（最多 65 秒），重新打开的代理再次结束后会再次关闭；在前台给出回答的代理，无论其回答内容如何，都会报告为已停止，状态为 `completed`。队友、`"*"`、结构化消息和其他会话均无法触达（见“尚未实现”下的“未提供的工具”） | **推迟到 jjcn。** | 2026-12-15 完成。 |
| `Agent`：结果如何到达模型 | 较新版本（2.1.277）会将其缩进放在标明为子代理输出的标题下，使其文本不会被当成会话自身的指令；标题会说明其中的指令或审批声明来自子代理，不具备来自用户的授权。后台代理的报告会放在完成通知中送达，并标明它是自动事件，而不是用户消息 | 前台代理的回答缩进两个空格，放在使用本 fork 措辞的标题下，标题表达相同含义（Claude Code 的措辞未公开）。后台代理的回答放在 Codex 的完成通知（`<subagent_notification>`）中：先是一行代理路径和最终状态，接着一句说明该通知是自动事件而非用户消息，然后是在同一标题下的报告，并附上继续该代理所需的 id；失败或被关闭的代理只会得到状态行和那句话。hook 的 `tool_response`、Codex 的代码模式以及带 `context: fork` 的技能会得到回答本身。在 Codex 的第二套 multi-agent 运行时（`multi_agent_v2`）中，已结束代理的回答会作为 Codex 自身的代理间消息到达父代理，不带该标题 | **推迟到 jjcn。** | 前台代理于 2026-12-15 完成，后台代理于 2026-12-25 完成。 |
| `Agent`：描述中的模型 | 参数名为 `sonnet`、`opus` 和 `haiku` | 描述会列出代理可运行的模型及其推理强度，与 Codex 的 `spawn_agent` 一样，除非模型目录改为放入对话中；如果某个角色的自有文件固定了其模型或推理强度，列出时会附注说明。在 v2 下，若 `multi_agent_v2.expose_spawn_agent_model_overrides = false`，则不提供 `model` 和 `effort`，调用中的 `model` 会被忽略。`multi_agent_v2.usage_hint_text` 会放在描述的末尾 | 2026-12-02 完成 | — |
| `WebSearch`：失败的搜索 | 错误结果 | 带有 Codex 错误文本的错误结果，与成功结果一样被标记为来自会话外部的内容，因为它可能带有远程服务器的文本 | 2026-12-02 完成 | — |
| 按工具名称识别的 Codex 功能 | 不适用 | 这些功能能识别 Claude 的工具名。自动审查（Guardian）将 `Bash` 视为 shell 调用，将 `Write`、`Edit` 和 `NotebookEdit` 视为文件变更，将 `Agent` 视为启动代理；对前四个工具中某个已记录调用的直接审查，会按该调用所对应的 Codex 工具来准备它。工具允许列表会将一个 Claude 工具和它所代表的 Codex 工具视为同一个工具（`exec_command` 会提供 `Bash`；`view_image` 不会提供 `Read`）。读取技能的 `SKILL.md` 的 `Read` 调用，与读取该文件的命令一样，算作对该技能的隐式调用。Rollout 轨迹会将 `Bash` 记录为命令，将三个文件工具记录为补丁，将 `Agent` 记录为已启动的代理 | 2026-12-02 完成 | — |
| `Bash`：达到超时的命令 | 较新版本会将其转入后台 | 在 `[harness]` 下的 `background_on_timeout` 开启且 Codex 的统一执行可用时，会将其转入后台，之后可用 `write_stdin` 读取输出。在其他情况下，以及对于以 `sleep` 开头的命令，命令会被停止，模型会收到 `Command timed out after <duration>` | **推迟到 jjcn。** | 本地统一执行于 2026-11-20 完成 `f1627b6dc9`。**部分目标。** 目标是在受支持的 exec 路径上匹配超时和任务句柄。 |
| `Agent`：后台代理结束 | 模型会收到通知并继续 | 其结果会加入对话，空闲的根会话会为此启动一轮，但在 Plan 模式下以及刚发生中断之后除外；启动结果会告诉模型使用 `wait_agent` 等待它 | **推迟到 jjcn。** | 2026-11-19 完成 `6363eace6b`。**部分目标。** 目标是匹配完成结果的交付，包括后台生命周期中的边界情况。 |
| `Monitor`、`CronCreate`、`CronList`、`CronDelete` | 模型监视命令，并为自身调度提示词；较新版本会让周期性任务保留最多 30 天（2.1.330） | 在 `[harness]` 下的 `background_tools` 开启时提供，其中 `Monitor` 还需要 Codex 的统一执行可用。`Monitor` 将其命令作为后台命令启动，并以 `<monitor_event>` 消息投递其输出行；到期的作业会以 `<scheduled_prompt>` 消息到达。作业在会话结束时消失，一个会话最多保存 50 个，周期性作业在存续满 7 天时会再运行最后一次（见[长时间运行的命令与后台工作](long-running-work.md)） | **推迟到 jjcn。** | 2026-11-20 完成 `aaa300e67a`。 |

#### 权限规则

每次 Claude 工具调用在运行前，都会对照 `~/.claude/settings.json`、`.claude/settings.json` 和 `.claude/settings.local.json` 中的 `permissions.allow`、`ask` 和 `deny` 规则进行检查。规则的匹配方式与 Claude Code 相同（见“完全兼容”）。

一旦有规则匹配，决定权就交给 Codex 自身的审批路径：

| 规则 | 会发生什么 | ccn 状态 | jjcn |
| --- | --- | --- | --- |
| `deny` | 工具不会运行；模型会收到 Claude Code 的拒绝提示（`Permission to use Bash with command ... has been denied.`，`Permission to read ... has been denied.`，……）。 | 完成于 2026-11-18，`6c5d824b9f`、`4e25eb7045`。**保持当前覆盖范围。** | — |
| `allow` | Codex 本来会询问的 `Bash`、`Write` 或 `Edit` 调用会不经询问直接运行。它仍然在沙箱中运行。离开沙箱的请求（`dangerouslyDisableSandbox`）只有用户自己的 `~/.claude/settings.json` 中的 `allow` 规则才能覆盖；若依据的是项目文件中的规则，仍会询问。如果用户 `.rules` 文件中的 `forbidden` 或 `prompt` 规则覆盖同一条命令，则 `allow` 规则优先，该命令会运行；Codex 自身拒绝的命令以及管理员强制要求的规则保持原样。MCP 调用会跳过 Codex 的 MCP 审批。Codex 从不询问的工具（`Read` 等）照常运行。 | 完成于 2026-11-18，`6c5d824b9f`、`4e25eb7045`。**保持当前覆盖范围。** | **部分目标。** 转换兼容的审批，同时明确保留沙箱的最终决定权。 |
| `ask` | 即使 Codex 本来不会询问，`Bash`、`Write` 或 `Edit` 调用也会询问，并以该规则作为理由；也不会记下“本次会话内批准”供后续调用使用。对于 Codex 没有审批机制的工具（`Read`、`Glob`、`Grep`、`WebFetch`、MCP 工具等），会使用 Codex 的审批提示进行询问，显示工具及其输入；拒绝后，模型会收到 Claude Code 的拒绝提示。当审批策略无法询问时（`never`，或 `granular` 且未启用规则审批），调用会被拒绝，与 Claude Code 在非交互会话中的拒绝行为一致；在 Full Access 模式下，仍会向人工询问。 | 完成于 2026-11-18，`6c5d824b9f`、`4e25eb7045`。**保持当前覆盖范围。** | **部分目标。** 通过 jjcn 的审批接口提供受支持的工具级 ask 行为。 |
| 无 | 由 Codex 决定，与其自身工具相同。 | 完成于 2026-11-18，`6c5d824b9f`。**保持当前覆盖范围。** | — |

当规则按 Claude Code 的方式解读，但最终判定仍然不同时：

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 由超过 50 个部分组成的命令 | 会询问 | 与其他命令一样，逐个部分匹配 | 完成于 2026-11-18，`6c5d824b9f`。**保持当前覆盖范围。** | — |
| 包含多个 `cd`，或同时包含 `cd` 与 `git` 的命令 | 总是询问，即使存在精确的 `allow` 规则 | 没有 `allow` 规则覆盖它，因此由 Codex 决定 | 完成于 2026-11-18，`6c5d824b9f`。**保持当前覆盖范围。** 这类命令由 Codex 自身的审批决定，审批策略要求询问时会询问。 | — |
| 针对包含命令替换、子 shell、命令组或控制流的命令的 `allow` 规则 | 其中的命令也会被匹配，且当其中每条命令都被允许时，整条命令才会被允许；该命令替换包含的文本是 `"$(cat <<'EOF' ... EOF)"` | 没有前缀或通配符 `allow` 规则覆盖这类命令；除非精确规则直接指明它，否则由 Codex 决定；当分隔符加引号时，该命令替换包含的文本是 `"$(cat <<'EOF' ... EOF)"`，因此 `Bash(git commit:*)` 可以覆盖用这种方式编写的提交说明 | 完成于 2026-11-21。**保持当前覆盖范围。** | **部分目标。** 在 jjcn 的策略下解析并检查受支持的复合 shell 命令。 |
| 无人可询问时的 `ask`：模型收到的文本 | 取决于模式（`dontAsk`、后台代理、`claude -p`） | `Permission to use <tool> has been denied: a Claude Code permission rule asks before this call, and this session cannot ask.`；`Bash`、`Write` 或 `Edit` 调用会收到 Codex 的拒绝信息，其中会指出相应规则 | 完成于 2026-11-18，`4e25eb7045`。**保持当前覆盖范围。** Claude Code 的文本取决于 Codex 没有的模式；这里给出的是 Claude Code 拒绝时会给出的文本。 | — |
| `permissions.denyInsteadOfPrompting`、`--permission-prompts none` | 拒绝原本会等待用户的工具调用。用户或托管设置可以启用它 | 用户设置会拒绝由 Claude 适配器直接处理的显式 `ask` 规则，例如 Read 或 Skill。交给 Codex 的审批保持既有策略 | 完成于 2026-11-22。**P0 部分完成。** | **部分目标。** 在共享审批流程中，于权限请求钩子之后应用此设置，并支持该 CLI 选项。 |
| 没有 `allow` 规则覆盖的文件 | 无论 `allow` 规则如何规定，`.git`、`.vscode`、`.idea`、`.claude`（`.claude/worktrees` 除外）、shell 配置文件、`.gitconfig`、`.gitmodules`、`.ripgreprc`、`.mcp.json` 和 `.claude.json` 都会询问，即使规则针对整个 `Edit` 工具也不例外；较新版本（2.1.330）还新增了 `.config/git` 下的 Git 配置，以及 `.husky`、`.cargo` 和 `.devcontainer` 下的文件等 | 同样的这些文件会被排除在所有 `allow` 规则之外；当 `CLAUDE_CONFIG_DIR` 为用户的 Claude 目录指定了其他名称时，该目录也会被排除（其 `worktrees` 除外）。Claude 匹配器只是不给出预批准，编辑是否需要询问仍由 Codex 决定（见“尚未实现”） | 完成于 2026-11-20，`2a011b3a43`；2026-11-22 新增 2.1.330 中的名称；2026-11-23 支持重命名的 Claude 目录。**P0 部分完成。** 受保护路径匹配。 | **部分目标。** 在共享审批流程中强制执行受保护路径询问。 |
| `allow` 规则下的 exec 包装器、`find` 动作和 `xargs` | 自 2.1.113 起，前缀规则和通配符规则不能预批准 exec 包装器，也不能预批准 `find -exec`、`-delete` 和 `-fprint` 等动作；精确规则可以。较新版本（2.1.347）还会阻止针对某个命令（例如 `rm` 或 `sed`）的规则（`Bash(rm *)`、`Bash(sed *)`）在 `xargs` 运行该命令时覆盖它，此时调用会询问，或在 `claude -p` 中被拒绝 | Bash 适配器会应用这一限制，并将剩余审批交给 Codex。如果 shell 会展开 `find` 中的某些词（参数或命令替换、花括号展开、未加引号的 glob、`$'...'`），这个 `find` 也算受限制，因为展开可能产生动作。经 `xargs` 执行时，无论其选项如何，也无论是否经过 `env` 或 `nice` 等包装器，留给审批路径的都是会删除、覆盖或更改其参数所指文件的命令（`rm`、`rmdir`、`unlink`、`shred`、`mv`、`cp`、`sed`、`dd`、`truncate`、`tee`、`chmod`、`chown`、`chgrp`、`ln`、`install`），即使规则本身指定了 `xargs`（例如 `Bash(xargs *)`）也不例外；针对整条命令的精确规则可以覆盖它们。 | 完成于 2026-11-22。**P0 部分完成。** | **部分目标。** 将这些设置应用于原生 shell 工具时，保持精确命令匹配与前缀匹配相互区分。 |
| `Tool(param:value)` 和工具名通配符 | `deny` 和 `ask` 规则可以在规范化之前匹配标量参数，也可以用通配符匹配工具名。MCP 参数规则来自 CLI，而 `allow` 规则使用各工具专用的语法 | `deny` 和 `ask` 规则匹配内置工具的显式标量 JSON 字段，以及工具名中的 `*`。路径、命令和 URL 选择器保留各自的语法。以 `:*` 结尾的 `Bash` 或 `PowerShell` 规则同时是前缀规则和参数规则，这一点与 Claude Code 2.1.331 一致（已在该版本中试过；其文档并未说明），即 `Bash(run_in_background:*)` 既匹配设置了该字段的调用，也匹配以该词开头的命令。唯一的例外是 `Bash(timeout:*)`，它只针对 `timeout` 程序本身，而 Claude Code 还会用它匹配所有设置了时间限制的调用；`Bash(timeout:5000)` 在两者中都是参数规则。裸名称通配符还会从注册表中移除被拒绝的工具 | 完成于 2026-11-22。**P0 部分完成。** | **部分目标。** 应用 CLI 的 MCP 参数规则，在存在 Skill 别名时匹配这些别名，并在服务器身份可用后支持带作用域的 MCP `allow` glob |
| 关于规则的警告 | Claude Code 会在启动时报告格式错误的规则、选用了错误工具的选择器，以及某些宽泛的 Bash `allow` 规则 | ccn 会报告格式错误的括号、不受支持的主输入选择器、本应属于 Read 或 Edit 的路径规则，以及跨越子命令的简单 Bash 通配符模式。诊断信息会给出设置文件和具体数组条目 | 完成于 2026-11-22。**P0 部分完成。** 用户设置和受信任的项目设置。 | **部分目标。** 校验托管规则和 CLI 规则，并覆盖更多诊断项，例如未知工具名。 |
| 项目文件路径规则中的 `/path` | 相对于会话的第一个工作目录 | 相对于包含该文件的 `.claude` 所在目录，也就是工作目录 | 完成于 2026-11-18，`6c5d824b9f`。**保持当前覆盖范围。** 在本 fork 的会话中，这两个目录相同，因为本 fork 从自己的工作目录读取项目文件。 | — |
| Codex 不信任的项目中的 `allow` 规则（`config.toml` 中没有为其设置 `trust_level = "trusted"`） | 文件夹受信任后才会应用 | 不纳入，因为这些文件随仓库一同提供；其 `deny` 和 `ask` 规则仍然保留 | 完成于 2026-11-20，`2a011b3a43`。**保持当前覆盖范围。** | — |
| `Read` 和 `Edit` 规则，以及 shell 命令 | 拒绝规则还会检查 Claude Code 能理解的命令（`cat`、`sed`、`rm` 等）所涉及的路径，以及输出重定向的路径 | 它们只约束文件工具，命令则需要 `Bash(...)` 规则 | 完成于 2026-11-18，`6c5d824b9f`。**保持当前覆盖范围。** | **部分目标。** 在原生文件工具和已识别的 shell 操作上应用兼容的路径策略。 |
| 针对名称中含有 `__` 或以 `_` 结尾的服务器的 `mcp__<server>` 和 `mcp__<server>__*` | 较新版本（2.1.299）只覆盖指定的服务器。`mcp__a` 不覆盖名为 `a__b` 或 `a_` 的服务器，代理的 `tools` 也只接受指定服务器的工具 | 名称中含有 `__` 的服务器同样如此。每个工具所属的服务器可从 Codex 的 MCP 注册表中得知（尚未见过的工具会在其第一个 `__` 处拆分）。名称以 `_` 结尾的服务器仍会被针对去掉该 `_` 后名称的规则覆盖，因为 Codex 的工具名会丢弃这个 `_` | 完成于 2026-11-18，`6c5d824b9f`。含 `__` 的服务器于 2026-12-01 完成。**保持当前覆盖范围。** 区分 `a_` 和 `a` 需要 Codex 在其工具名中保留 `_`。 | — |
| `Read`、`Write`、`Edit`、`Glob` 和 `Grep` 路径中的符号链接 | 检查给定路径以及通向文件的沿途每个链接。其中任一链接命中 `deny` 或 `ask` 规则即由该规则决定，`allow` 规则必须覆盖所有链接。较新版本（2.1.268）还会将经由符号链接目录编写的 `deny` 或 `ask` 规则（macOS 上的 `Read(//etc/**)`）应用于按真实位置给出的路径 | 给定的路径、链接逐级指向的每个位置，以及链接最终指向的路径（对于尚不存在的文件，则解析其最近的现有目录）都会以同样方式检查，因此其中任何一个命中 `deny` 规则就会拒绝该链接，`allow` 规则必须覆盖所有位置。逐级解析链接只在 Codex 运行的机器上进行；其他位置上的执行器只提供给定路径及其最终路径。经由符号链接目录编写的 `deny` 或 `ask` 规则也会匹配按真实位置给出的路径；在会话中首次读取规则时，该目录会在 Codex 运行的机器上解析，因此之后创建的链接不会被看到 | 完成于 2026-11-21；逐级解析链接和经由符号链接目录的规则也于 2026-11-21 完成。**保持当前覆盖范围。** | — |
| `WebFetch`：非文本内容 | 与其他内容一样，会按 UTF-8 解码后交给辅助模型，同时还会保存到结果中写明的文件，并在结果之后附上 `[Binary content (<type>, <size>) also saved to <path>]` | 本地执行器上的行为相同，文件会放在系统临时目录（`ccn-webfetch/`）中；在远程执行器上，或响应体无法通过文件传递时，不会保存任何内容 | 完成于 2026-12-01 | — |
| `allow` 规则或 `dangerouslyDisableSandbox` 作为最终依据 | 调用会运行；如果请求离开沙箱，就在沙箱外运行 | 被 `allow` 规则（或钩子的 `allow`）覆盖的调用会不经询问直接运行。当调用请求离开沙箱（`dangerouslyDisableSandbox`）时，只有用户自己的 `~/.claude/settings.json` 中的 `allow` 规则允许它；项目文件中的规则、skill 的 `allowed-tools` 以及钩子的 `allow` 都不允许，因为沙箱中的命令可以写入这些规则的来源，所以该调用会进入询问。设置文件中的 `allow` 规则还优先于用户自己的 Codex 命令规则。它覆盖的命令在检查时不会应用 `.rules` 文件中的 `forbidden` 和 `prompt` 规则，因此该命令会在沙箱中运行。skill 的 `allowed-tools` 和钩子的 `allow` 不是权限规则，因此命令规则保持不变。管理员强制要求的规则（`requirements.toml` 中的 `[rules]`）以及 Codex 自身拒绝的命令仍保持原样；审批策略为 `never` 且启用沙箱的会话仍会拒绝离开沙箱的请求。在 Full Access（`--dangerously-bypass-approvals-and-sandbox`，或审批策略为 `never` 且关闭沙箱）下，Codex 不会自行询问任何事项，也不会因无法询问而拒绝任何事项。Codex 视为危险的命令会运行，离开沙箱的请求也会被接受。用户自身配置要求询问的事项仍会向人工询问，包括没有任何 `allow` 规则优先于它的 Codex `prompt` 规则、Claude Code 的 `ask` 规则以及钩子的 `ask`。无人值守的运行（`jjcn exec`）无法询问，因此会拒绝这些事项，除非指定了 `--dangerously-approve-everything`（Full Access，对每一项都予以同意）。`deny` 规则、没有 `allow` 规则优先于它的 `forbidden` 规则以及会拦截的钩子仍然生效。 | **不在范围内。** 保留 Codex 的沙箱和提权规则。 | 完成于 2026-12-25。Claude Code 的 `allow` 规则优先于用户 Codex 中禁止或询问同一命令的规则。 |

Claude Code 围绕规则提供而 Codex 未应用的内容（`defaultMode`、`additionalDirectories`、Claude Code 自身的检查、托管文件）见“尚未实现”。

#### 添加工具

这一层代码位于 `codex-rs/core/src/tools/claude/`，每个工具对应一个文件。不依赖 Codex 类型定义的部分位于 `codex-rs/claude-compat/src/tools/`，其测试文件也放在同一目录。新增一个工具时，需要完成以下步骤：

1. 添加 `<tool>.rs`，其中包含 `install(swap: &mut ToolSwap)`。它通过 `swap.take("<codex tool>")` 取得要委托的 Codex 运行时，并添加一个以 Claude Code 工具命名的处理器。如果该工具在某个环境中运行，还需要接收一个 `EnvironmentSelector`。
2. 在 `mod.rs` 的 `replace_codex_tools` 中添加 `<tool>::install` 这一行，并把工具名添加到 `OFFERED_TOOLS`。
3. 用 `delegated(&invocation, payload)` 构造 Codex 调用，并返回一个 `ClaudeToolOutput`，其中包含 Claude Code 的文本和 `tool_response`。
4. 在委托之前先检查权限规则，并保持守卫存活到调用结束：`let _permission = check_permission(&invocation, <TOOL>, PermissionInput::<input>).await?;`

| `PermissionInput` | 用途 |
| --- | --- |
| `Tool` | 仅按名称匹配的工具（`TodoWrite`、`WebSearch`、`AskUserQuestion`） |
| `ReadPath(&path)` | 读取的路径；对于 `Glob` 和 `Grep`，则是所搜索的绝对目录 |
| `EditPath(&path)` | 写入的路径 |
| `Command(&command)` | 命令 |
| `Url(&url)` | `WebFetch` |
| `Content(&text)` | `Agent`：子代理类型 |

`Bash` 由 `add_shell_tools` 注册，`WebSearch` 由 `replace_codex_search` 注册。

### 设置

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `env` | 写入 Claude Code 自身的环境（启动时加载用户文件，文件夹受信任后加载项目文件），因此 Claude Code 本身及其启动的命令、钩子和 MCP 服务器都能看到这些环境变量 | 添加到 Codex 所运行命令的环境中，而不是 Codex 自身的环境；项目文件仅在 Codex 信任该项目（`trust_level = "trusted"`）时生效。对于两处都设置的变量，`env` 中的值优先于 `config.toml` 中 `shell_environment_policy.set` 给出的值，设置文件在会话期间被编辑时也是如此；从 `env` 中移除的变量会回退到 `shell_environment_policy.set` 为它设置的值 | 2026-11-20 完成（`2a011b3a43`）；2026-12-25 起优先于 `shell_environment_policy.set`。**已推迟到 jjcn。** Codex 自身的环境在读取设置之前就已设置好，因此随 Codex 一同启动的钩子和 MCP 服务器需要调整启动顺序。 | **部分目标。** 通过 jjcn 的原生设置加载器应用文档中所述的环境变量作用域。 |
| `permissions` | 已应用 | 三个文件中的 `allow`、`ask` 和 `deny` 均受支持；参见“权限规则” | 2026-11-18 完成（`6c5d824b9f`）。**保持当前覆盖范围。** | — |
| 会话期间对设置文件的更改 | 这些文件受到监视。编辑会作用于运行中的会话，会话期间创建的文件会被加载（项目 `.claude` 中的文件也一样，即使该文件夹是在会话期间创建的），同时 `ConfigChange` 钩子也会运行 | 一旦某个设置文件（或 `~/.claude.json`）被写入、创建或删除，Codex 就会重新读取。在每次提示词和每次工具调用之前，Codex 都会将每个文件的长度和修改时间与上次读取时的值进行比较。随后会应用钩子、权限规则、`env`（对之后运行的命令生效）、Claude Code 各 MCP 服务器的批准状态以及自动记忆目录（像启动时那样设为可写）；`effortLevel` 和 `model` 则与 Claude Code 一样，在下一个会话生效。`ConfigChange` 会最先运行，针对 `user_settings`、`project_settings` 和 `local_settings`，并使用编辑前的钩子；如果某个钩子阻止更改，该编辑在文件再次变化之前不会生效，另一个在同一时刻发生变化的文件也会被一并阻止。阻止会作用于该进程的每个会话（后台服务器的会话也不例外），技能文件的更改不会触发 `ConfigChange`。更改会在下一次提示词或工具调用时生效，而不会在调用进行期间生效；已启用的插件见“尚未实现”。 | 2026-11-21 完成；`env`、MCP 批准、自动记忆和 `ConfigChange` 于 2026-12-01 完成。 | **部分目标。** 使用各项设置所属的注册表重新加载对生命周期敏感的设置。 |
| `effortLevel` | 默认 effort 级别，取自设置该项的最高优先级设置文件；`modelSettings` 中为该模型保存的级别优先，`--effort` 和 `CLAUDE_CODE_EFFORT_LEVEL` 会覆盖它，较新版本只把用户文件中的 `effortLevel` 应用于 Opus 5、Fable 5.1 及更早的模型 | 会话的推理强度，适用于所有模型，优先于 Codex 的文件（`config.toml`、项目文件、某个 profile）中的 `model_reasoning_effort`；在单次运行中，`-c model_reasoning_effort=<LEVEL>` 会覆盖它，托管配置也是如此：`low`、`medium`、`high` 和 `xhigh` 按 Codex 中同名的级别处理，`max` 按 `xhigh` 处理，其他值则忽略；后读取的文件优先，项目文件仅在 Codex 信任该项目时生效。不读取 `modelSettings` 和 `CLAUDE_CODE_EFFORT_LEVEL`。每个会话读取一次 | 2026-11-21 完成；2026-12-25 起优先于 Codex 的文件。**保持当前覆盖范围。** | **部分目标。** 通过受支持的模型映射 effort 别名和覆盖项。 |
| `language` | 回复、生成的标题和语音听写的默认语言 | 从用户设置和受信任的项目设置中读取回复语言，并告知模型用该语言回复；若已设置 Codex 自身的 `developer_instructions`，该指示会排在其后。生成的标题和听写不遵循该设置 | 2026-11-22 完成；2026-12-25 起与 `developer_instructions` 并列。**P1 部分完成。** 回复语言。 | **部分目标。** 在生成标题和听写功能可用时，让这两项也使用同一设置。 |
| `attribution`、`includeCoAuthoredBy`、`includeGitInstructions` | 决定署名行和提示词中的 Git 指令；较新版本接受 `"attribution": false`（2.1.281）；默认情况下，提交末尾会带一行 `Co-Authored-By`，注明 Claude 模型，拉取请求末尾则会带一行注明 Claude Code 的文字；`CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS` 会覆盖 `includeGitInstructions` | `Bash` 的描述遵循 `includeGitInstructions` 和该变量，并要求在提交和拉取请求末尾写入 `attribution.commit` 和 `attribution.pr`；没有 `attribution` 时不要求任何署名，因为 Claude Code 的默认值会标明 Claude Code 及其模型，但在这里并不属实，所以 `includeCoAuthoredBy` 不会产生任何效果 | 2026-12-01 完成 | — |

### 子代理

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 子代理是什么 | 一种独立的代理类型 | 同名的代理角色：其 `description` 是角色的描述，正文是角色的开发者指令，`effort` 是推理力度（`low`、`medium`、`high`、`xhigh`，`max` 视作 `xhigh`；数值会被忽略）。其 `model` 先取 `Agent` 调用自身的 `model`，否则取 `ccn-config.toml` 中 `[hooks.models]` 为其映射的 Codex 模型；映射表未覆盖的则略去（见“尚未实现”） | 已完成 2026-11-20 `f987126bd2`；`model` 已于 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** 在受支持的提供方之上，为 Claude 子代理赋予独立的角色与生命周期语义。 |
| 子代理与同名 Codex 角色 | 不适用 | 使用 Claude Code 子代理（包括插件提供的），并略去 Codex 配置中的同名角色。Claude Code 内置的 `Explore` 和 `Plan` 并非 Claude Code 的文件，仍排在同名 Codex 角色之后 | 已完成 2026-11-17 `80c1279420`。**保持当前覆盖范围。** | 已完成 2026-12-25。同名时 Claude Code 子代理优先于 Codex 角色。 |
| `tools` 与 `disallowedTools` | 已应用 | 已应用。所用名称即模型看到的名称：Claude Code 的工具名、MCP 工具的 `mcp__<server>__<tool>`、没有对应 Claude 工具的 Codex 工具则用 Codex 自己的工具名；服务于某个 Claude 工具的 Codex 工具会随其一同处理（`write_stdin` 随 `Bash`，Codex 的其他代理工具随 `Agent`）。托管工具（Codex 内置的网页搜索）以及 code mode 和 tool search 添加的工具不会被过滤 | 已完成 2026-11-18 `bf914e9b33`。**推迟至 jjcn。** 托管工具以及 code mode 和 tool search 添加的工具在工具注册表之外选定。 | **部分目标。** 在可控范围内，对受支持的原生工具、托管工具和代理工具应用过滤。 |
| 子代理自行启动代理 | 较新版本允许，最多 3 层（`CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`）；参考源码不允许 | 在 Codex 的深度限制内允许 | 已完成 2026-11-18 `bf914e9b33`。**保持当前覆盖范围。** | **部分目标。** 在文档所述的会话限制内，匹配受支持的嵌套与团队路由。 |
| `tools` 未提供任何工具的子代理 | 较新版本（2.1.208）会拒绝启动它。`Agent` 调用会失败，并在消息中列出这些条目，标明其属于无法识别、对子代理不可用，或在本会话中未匹配到任何工具；`tools` 缺失，或在移除 `disallowedTools` 后为空时，不会被拒绝 | 拒绝行为与提示文本相同，但以调用 `Agent` 的代理所拥有的工具为准；当条目指向 MCP 服务器或 Claude Code 的某个工具时，视为“本会话中未匹配到工具”，否则视为“无法识别” | 已完成 2026-11-21。**保持当前覆盖范围。** 参与判断的工具是调用方代理拥有的工具，也正是新启动的代理能够获得的工具。 | — |
| 同名子代理中哪个胜出 | 插件提供的、用户提供的、项目提供的、通过 `--agents` 提供的、托管的，后者优先 | 托管的、通过 `--agents` 提供的、项目提供的、用户提供的、插件提供的、Codex 自身的角色，前者优先 | 已完成 2026-11-19 `4ff3147125`。**保持当前覆盖范围。** | **完整目标。** 当两类插件都提供代理时，按文档规定的来源优先级处理。 |
| `maxTurns` | 子代理在达到该轮次数（模型请求次数）后停止；较新版本（2.1.246）会将其输出标记为部分结果，且可以恢复运行 | 代理的一轮在达到该数量的模型请求后结束，最后一次回答作为其结果，且不带部分结果标记；之后向它发送消息（`SendMessage`）会开启新的一轮并重新计数。不是正整数的值会被忽略 | 已完成 2026-11-21。**保持当前覆盖范围。** | **完整目标。** 匹配代理的轮次统计，并处理续接过程中的句柄生命周期。 |
| `skills` | 对于前 32 个不同名称，所列每个技能的全文会在启动时放入子代理上下文，位于提示词之后；模型不可调用的技能（`disable-model-invocation`），或未找到的技能，会被跳过，并在调试日志中记录一行 | 同样的技能，各自采用 `Skill` 工具的展开结果，跟在代理首条消息中 `Agent` 调用的提示词之后；查找时先按名称，其次按代理所属插件的同名技能，最后按任意插件的技能；其中的 `${CLAUDE_SESSION_ID}` 取自调用方会话 | 已完成 2026-11-21。**保持当前覆盖范围。** 查找方式、顺序和 32 个的上限均采用 Claude Code 的做法。 | — |
| `mcpServers` | 内联服务器会在子代理启动时连接，仅供该子代理使用，并在其结束时断开；只写名称时，指向已配置的服务器，子代理共享其连接。项目中的代理文件只有在文件夹受信任后才携带其内联服务器（2.1.238）；插件中的代理不能带有内联服务器 | 内联服务器会加到代理自身的配置中，与其父级的服务器并列，因此只有该代理会启动它们；代理已有同名服务器时，该服务器会被略去；只写名称则不会带来任何变化，因为代理本来就有父级的服务器。项目中的代理文件只有在 Codex 信任该项目后（`trust_level = "trusted"`）才携带这些服务器，用户目录（`~/.claude/agents`）中的代理文件则始终携带；插件中的代理所带的内联服务器会被忽略。`${VAR}` 按 `.mcp.json` 中的方式展开；Codex 无法读取的服务器（如 `sse` 或 `ws` 类型）会被跳过，并在日志中记录一行 | 已完成 2026-11-21。**保持当前覆盖范围。** 只写名称的服务器，代理原本就已经从父级获得。 | **完整目标。** 匹配按名称指定和内联的 MCP 服务器的隔离与作用域。 |
| `Agent`：内置类型 `Explore` 和 `Plan` | 与 `general-purpose` 一同提供；两者均为只读（`Agent`、`ExitPlanMode`、`Edit`、`Write` 和 `NotebookEdit` 被移除），且启动时不带 `CLAUDE.md` 文件 | 会提供，带有 Claude Code 的描述、提示词和工具列表，但优先级低于所有同名代理。它们会被写成子代理文件，写入 `$CODEX_HOME/ccn/claude-agents`，并像用户子代理那样加载。`Explore` 请求使用 `opus`，运行在 `[hooks.models]` 为其映射的模型上；没有映射时则使用父级的模型。`Plan` 在父级模型上运行。它们会获得 `CLAUDE.md` 文件（`omitClaudeMd` 未应用，见“尚未实现”）。其他内置类型（`statusline-setup`、`claude-code-guide`、`web-fetch`）不提供 | 已完成 2026-12-01 | — |
| `autoCompactWindow`（较新版本，2.1.296） | 子代理对话被压缩时的上下文阈值（以 token 计，100,000 或以上）；按 `parseInt` 的读取方式解析，因此 `200k` 会被读作 200 并被忽略 | 以同样的方式读取，并取窗口的十分之九作为 Codex 的自动压缩上限交给代理，正如 Codex 在模型窗口的十分之九处压缩；它只会降低代理原本会有的上限 | 已完成 2026-12-01 | — |
| `CLAUDE_CODE_SUBAGENT_EFFORT` | 较新版本（2.1.316）：未指定推理力度的子代理所使用的推理力度；不适用于 fork、fork 出的技能或队友 | 未指定推理力度的 `Agent` 调用所使用的推理力度，适用于默认类型以及文件中未指定推理力度的 Claude Code 子代理，取值来自设置文件的 `env` 和环境变量；Codex 角色保留自己的推理力度，fork（`subagent_type: "fork"`）则使用调用方的推理力度。同样适用于未指定推理力度的 `context: fork` 技能 | 已完成 2026-12-01 | — |
| 子代理的 frontmatter 中的 `hooks` | 在子代理启动时注册，注册发生在其 `SubagentStart` 钩子运行之后，仅用于其自身的事件，并在其结束时清除；其 `Stop` 钩子以 `SubagentStop` 运行。对于插件中的代理，`hooks` 会被忽略；对于项目中的代理，`hooks` 只有在工作区受信任后才运行；用户目录中的代理和通过 `--agents` 提供的代理则无需信任即可运行。通过 `--agent` 以该代理身份启动的会话也会运行这些钩子 | 不运行 | **推迟至 jjcn。** | 已完成 2026-12-15。在代理自身的会话中也是如此。对于模型启动的代理，钩子在设置文件的钩子之后运行；其 `SubagentStart` 钩子从不运行，因为其启动早于这些钩子。项目中的代理，其钩子须等待 Codex 信任该项目；用户目录（`~/.claude/agents`）中的代理和 `--agents` 提供的代理则无需信任即可运行。以代理身份运行的会话（`--agent`、`agent` 设置）会在启动时注册其钩子，与设置文件的钩子并列；其 `Stop` 钩子保留为 `Stop`。 |
| 通过 `--agents` 提供的子代理 | 一个将名称映射到定义的 JSON 对象（frontmatter 的字段，正文作为 `prompt`），或在使用 `-p` 时为存放该对象的文件路径；启动时会检查；值无效时，程序会终止，并给出 `Invalid --agents configuration:` 及其问题；它们优先于项目和用户提供的子代理，托管子代理则优先于它们 | 相同；文件形式用于 `jjcn exec`。会话通过 `--daemon` 加入的后台服务器不具备这些子代理 | 已完成 2026-12-15 | — |
| 以子代理身份运行的会话（`--agent`，否则使用 `agent` 设置） | 子代理的提示词取代默认系统提示词（提示词为空时除外），并带上其记忆；除非 `--model` 指定了模型（`inherit` 保留会话的模型），否则使用子代理的模型；其工具即会话的工具；`CLAUDE.md` 仍会加载；未找到的代理会在调试日志中注明，会话将在没有该代理的情况下运行 | 提示词取代开发者指令，与所有子代理一样位于 Codex 基础指令之后，并带上其记忆；其模型为 `[hooks.models]` 映射到的模型；其 `effort` 和 `autoCompactWindow` 生效；每一轮都会应用其工具限制。会话启动的代理不受这些工具限制，且除 fork 外，会获得会话在未使用该子代理时的指令。会话通过 `--daemon` 加入的后台服务器不会以子代理身份运行 | 已完成 2026-12-15 | — |
| 会话所充当子代理的 `initialPrompt` | 由子代理自行提交，作为会话的第一轮，位于用户给出的任何提示词之前，两者之间隔一个空行；其中的命令和技能会被处理；在插件提供的子代理中会被忽略 | 对于新会话同样如此，终端界面和 `jjcn exec` 均适用；后者随后不再需要自己的提示词（标准输入发送的内容会接在其后）。文本按原样发送。开头的 `/<name>` 不会作为命令或技能运行（见“尚未实现”中的“`/<name> <args>` 在终端界面之外”）。恢复或 fork 的会话不会提交它 | 已完成 2026-12-25 | — |

### MCP 服务器

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| Codex 自行配置的同名服务器 | 不适用 | 使用 Claude Code 的服务器，并略去 `config.toml` 中该名称的 `[mcp_servers]` 条目，其中的 `enabled = false` 也不例外。如果管理员的要求禁用了该 `[mcp_servers]` 条目，该名称保持禁用，Claude Code 的服务器也会被略去 | 已于 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | 已于 2026-12-25 完成。Claude Code 的服务器优先于同名的 Codex 服务器。 |
| 项目的某个服务器已获批准，且记录在 `~/.claude.json` 的该项目条目中 | 这是旧位置，后来已移到设置文件 | 仍然有效 | 已于 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** 该记录存放在用户自己的文件中，Claude Code 已将此类记录移到设置文件；同时读取旧位置，可以保留迁移前作出的批准。 | — |
| 在无人参与的会话中，项目的某个服务器尚未获得任何人批准 | 会启动，除非它已被禁用 | 从不启动 | 已于 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | **部分目标。** 在受支持的无头模式下，使用已存储的批准或显式授权的批准。 |
| MCP 工具的名称 | `mcp__<server>__<tool>`，服务器名称中除字母、数字、`_` 和 `-` 之外的字符都替换为 `_` | Codex 自己的 MCP 工具命名方式，权限规则和 hook 匹配器看到的就是这种名称 | 已于 2026-11-17 完成（`80c1279420`）。**保持当前覆盖范围。** | **完整目标。** 在整个 jjcn 的 MCP 注册表中应用 Claude 工具标识。 |
| 项目自身的设置文件批准其 `.mcp.json` 服务器（`.claude/settings.json` 或 `.claude/settings.local.json` 中的 `enabledMcpjsonServers`、`enableAllProjectMcpServers`） | 文件夹受信任后才计入；较新版本在不受信任的文件夹中会忽略这些设置 | 仅在 Codex 信任的项目中计入。在其他情况下，只有用户自己的文件能批准服务器；项目文件禁用的内容，无论哪种情况都会得到遵循 | 已于 2026-11-20 完成（`2a011b3a43`）。**保持当前覆盖范围。** | — |
| 远程服务器 `url` 和 `headers` 中的凭据变量 | 按空值读取，`:-default` 也包括在内，这样声明就无法把它们发送出去；文档给出的是示例，而不是完整列表 | 对于 Claude Code 列出的示例变量（`ANTHROPIC_API_KEY`、`ANTHROPIC_AUTH_TOKEN`、`AWS_BEARER_TOKEN_BEDROCK`、`HTTPS_PROXY`、`NPM_TOKEN` 等）以及 Codex 自己的变量（`OPENAI_API_KEY`、`CODEX_API_KEY`），按空值读取；其他凭据则会展开 | 已于 2026-11-20 完成（`f987126bd2`）。**保持当前覆盖范围。** | **部分目标。** 通过显式的 MCP 凭据映射，使用经授权的提供商凭据。 |
| 服务器没有 `timeout` 时，MCP 工具调用的时间限制 | `MCP_TOOL_TIMEOUT`，否则约为 28 小时；如果一次调用连续 5 分钟没有发送任何内容（stdio 服务器为 30 分钟，由 `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT` 控制），则会提前结束 | `MCP_TOOL_TIMEOUT`（见“完全兼容”），否则为 Codex 默认的 5 分钟 | 已于 2026-11-21 完成。**保持当前覆盖范围。** Codex 对调用没有空闲时限，因此若采用 Claude Code 的 28 小时，挂起的调用就会等上那么久。 | — |
| 远程服务器的 `headersHelper` | 一个 shell 命令，每次连接时运行，并在收到 `401` 或 `403` 后再次运行；其 JSON 头对象会覆盖静态 `headers` 发送，整个过程限时 10 秒；它可以读取 `CLAUDE_CODE_MCP_SERVER_NAME`、`CLAUDE_CODE_MCP_SERVER_URL`，对于插件服务器还可读取 `CLAUDE_PLUGIN_ROOT`；它根据服务器声明的位置，从插件根目录、项目目录或 `~/.claude` 运行；项目或插件的 helper 运行时不会获得凭据变量，较新版本（2.1.238）只有在文件夹受信任后，才会运行 `.mcp.json` 或 `~/.claude.json` 项目条目中的 helper；helper 失败时，静态 `headers` 保持不变；插件 helper 中的 `${user_config.*}` 会使服务器处于配置错误状态（2.1.207） | 它会变成 Codex 的 `http_headers_helper`，具有相同的变量、时限和重跑行为；其 headers 会覆盖静态 headers 发送，但 `Authorization` 除外，此时静态的 `Authorization`（或 Codex 登录令牌）优先；插件的 helper 从插件根目录运行，而 `.mcp.json` 或 `~/.claude.json` 项目条目中的 helper，在 Codex 不信任的项目中会被丢弃。其他 helper 从 Codex 的工作目录运行，并且每个 helper 只能获得 Codex 为 MCP 服务器提供的最小环境（`HOME`、`PATH`、`USER`、`LANG`、`TMPDIR` 等），用户自己的服务器也不例外。helper 失败会导致连接失败。插件 helper 中的 `${user_config.*}` 会报错并排除该服务器。它会取代同一份声明给出的 `http_headers_helper` | 已于 2026-11-21 完成。**保持当前覆盖范围。** | **部分目标。** `headersHelper` 优先于 `http_headers_helper` 的支持已于 2026-12-25 完成。在 jjcn 的凭据策略内支持兼容的 helper 优先级。 |
| 服务器的 `oauth` 块 | `clientId`、`callbackPort`、`scopes`（一个以空格分隔的字符串，优先于自动发现的 scopes）和 `authServerMetadataUrl`；客户端密钥保存在钥匙串中，并在添加服务器时设置 | `clientId` 和 `callbackPort` 会成为服务器的 `oauth.client_id` 和 `oauth.callback_port`，`scopes` 会成为其 `scopes`；`authServerMetadataUrl` 会被丢弃，并在日志中给出警告（Codex 会发现元数据）。不会读取 Claude Code 保存的密钥和登录信息。请使用 `jjcn mcp login <server>` 登录 | 已于 2026-11-21 完成。**推迟到 jjcn。** 元数据 URL 和 Claude Code 保存的密钥需要 Codex 的 OAuth 客户端来接收 | **部分目标。** 为受支持的服务器匹配兼容的 OAuth 发现与凭据存储。 |
| stdio 服务器环境中的 `CLAUDECODE=1` 和 `CLAUDE_PROJECT_DIR` | 较新版本（2.1.139 至 2.1.203）会设置 | 会为 `~/.claude.json` 和 `.mcp.json` 的 stdio 服务器设置，除非服务器自己的 `env` 设置了它们；不会为插件的服务器设置 | 已于 2026-12-01 完成 | — |
| `CLAUDE_CODE_MAX_MCP_DESCRIPTION_LENGTH`（较新版本，2.1.280） | 读取 | 设置后，会将每个 MCP 工具描述和服务器的指令截断到该字符数；Codex 默认不做任何截断，因此不会采用 Claude Code 的 4,096 和 16,384 这两个默认值 | 已于 2026-12-01 完成 | — |
| `MAX_MCP_OUTPUT_TOKENS` | 超过限制（默认 25,000 个 token）的工具结果会保存到文件，并让模型去读取；带图片的结果则改为截断到限制以内；超过 50,000 个字符的文本无论 token 数多少都会保存。每个 token 按 4 个字符估算；一旦估算值超过限制的一半，就由 API 计数；超过 10,000 个 token 的结果会在会话记录中标记；错误文本超过约 11,000 个字符时，保留首尾各 5,000 个字符 | 相同的限制和提示消息，但只使用估算值（每个 token 4 个字符，每张图片 1,600 个 token），且不做标记；文件位于 `<TMPDIR>/ccn-tool-output/<session>/`，提示消息会指出结果中的 `structuredContent` `JSON`，但不带其 schema。错误结果只会按 Codex 的工具输出限制截断，也就是上述限制所允许的每个字符对应 4 个字节。`config.toml` 中工具的 `output_token_limit` 优先，code 模式的调用则沿用 Codex 的限制 | 已于 2026-12-15 完成 | — |
| `CLAUDE_CODE_MCP_STARTUP_WAIT_MS`（较新版本，2.1.274） | 在无人参与的会话中，第一轮等待仍在连接的服务器的时长；`0` 表示不等待，但 `allow` 规则点名的服务器除外，无论该值是什么，它都会等待最多 2 秒。未设置时，插件或设置中的服务器若被规则点名，或标记为 `alwaysLoad`，则最多等待 2 秒；其他服务器完全不等待 | 在 `jjcn exec` 中行为相同，适用于所有非 `required` 的服务器；`0` 会为每台服务器等待 1 毫秒，规则点名的服务器也包括在内。未设置时，采用 `config.toml` 中的 `mcp_optional_startup_grace_ms`（1 秒） | 已于 2026-12-15 完成 | — |
| 服务器能从会话中获得什么 | 较新版本（2.1.139 至 2.1.203）会以工作目录和添加到会话的目录响应 `roots/list`，并在 stdio 服务器环境中设置 `CLAUDE_CODE_SESSION_ID` | `roots/list` 会先返回工作目录，再返回 Codex 的可写根目录，其中也包括 `--add-dir` 指定的目录；设置中的 `additionalDirectories` 不会增加任何目录（见“对 Codex 核心的改动”）。每个 stdio 服务器都会设置 `CLAUDE_CODE_SESSION_ID`，Codex 自己的服务器也一样，除非它的 `env` 已经设置该变量 | 已于 2026-12-15 完成 | — |

### 自动记忆

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 指令和索引的展示位置 | 指令位于其系统提示中，索引随 `CLAUDE.md` 文件一并呈现 | 两者放在一起，位于项目指令之后 | 已于 2026-11-17 完成（`34b9401100`）。**保持当前覆盖范围。** | **部分目标。** 为兼容的记忆来源对齐放置位置和预加载时机。 |
| 指令中的工具名称 | Claude Code 的命名 | Claude Code 的命名（记忆用 `Write` 写入，任务列表称为“tasks”）。在内容不应再次保存的文件中，`AGENTS.md` 会与 `CLAUDE.md` 并列列出 | 已于 2026-11-17 完成（`34b9401100`）；Claude Code 的工具名称部分已于 2026-12-01 完成 | — |
| 无需批准即可写入记忆 | 始终允许 | 当会话可以写入其工作区（`workspace-write`）时，该目录会被加入沙箱的可写根目录；只读会话保持只读，完全访问权限则不需要这样做。不允许额外根目录的要求会让沙箱保持原样。在会话期间选择的权限配置（`/permissions`）也会获得该根目录 | 已于 2026-11-17 完成（`34b9401100`）。**保持当前覆盖范围。** | — |
| 路径超过 200 个字符的项目 | 目录名会被截断到 200 个字符，并附带一个哈希值 | 使用 Claude Code 为它创建的目录；当按截断后的名称恰好只存在一个这样的目录时，就能找到它，因为哈希取决于 Claude Code 运行在 Bun 还是 Node 上；在 Claude Code 创建目录之前，没有记忆目录 | 已于 2026-11-17 完成（`34b9401100`）；Claude Code 所建目录一项已于 2026-12-01 完成 | — |
| 在 Codex 不信任的项目中，项目设置文件指定了该目录（`.claude/settings.local.json` 中的 `autoMemoryDirectory`，以及其 `env` 中的记忆变量） | 文件夹受信任后才会采用 | 不会采用。该目录会变为可写，相关文件随仓库一起提供。这些文件仍可关闭记忆功能 | 已于 2026-11-20 完成（`2a011b3a43`）。**保持当前覆盖范围。** | — |

要让记忆目录在任何权限模式下都保持可写，请自行将其加入 `config.toml`：

```toml
[sandbox_workspace_write]
writable_roots = ["<MEMORY_DIR>"]
```

### 插件

从 Claude Code 的安装路径加载：Claude Code 中安装并启用的每个插件，都会加载为相同 id 的已启用 Codex 插件，不会复制任何内容，也不会写入 Codex 的 `config.toml`。

Codex 配置中的 `[plugins]` 策略与 Codex 自己的插件一样，也适用于这些插件；关闭 Codex 的 `plugins` 功能后，这些插件也会全部被排除在外。

| 行为 | Claude Code | Codex | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| Codex 以相同 id 配置的插件，或已从任意市场以相同名称安装的插件 | 不适用 | 使用 Claude Code 插件。在 id 相同的情况下，它会从 Claude Code 的安装路径加载；Codex 已从另一个市场以相同名称安装的插件则会被排除在外。`[plugins]` 策略仍适用于这个 Claude Code 插件。在 `config.toml` 的 `[plugins."<plugin>@<marketplace>"]` 下或 `[plugins._default]` 下设置 `enabled = false`，都会关闭该 Claude Code 插件 | 已完成（2026-11-18，`471d20cf39`）。**保持当前覆盖范围。** | 已完成（2026-12-25）。Claude Code 插件优先于 id 或名称相同的 Codex 插件。 |
| 依赖只有 Claude Code 才具备的机制的插件 | 使用 | 整体禁用，并在启动时给出警告；参见下文“使用哪些插件” | 已完成（2026-11-18，`471d20cf39`）。**留待 jjcn 处理。** 要保留插件受支持的部分而舍弃其余部分，需要插件加载器能够按部分加载。 | **部分目标。** 通过 jjcn 的插件生命周期运行兼容的本地 LSP、设置及其他受支持的组件。 |
| 哪些文件为 `userConfig` 提供普通值 | 合并所有设置文件中的 `pluginConfigs` | 仅采用 `~/.claude/settings.json` 中的 `pluginConfigs` | 已完成（2026-11-19，`4ff3147125`）。**保持当前覆盖范围。** 这些值用于填充插件的命令和服务器；读取插件变量时并不知道会话所属的项目及其信任状态，因此无法在该处区分仓库的设置文件和用户的设置文件。 | **完整目标。** 加载受支持的来源，并在 jjcn 的设置层解析插件配置。 |
| 面向 shell、monitor 或 `headersHelper` 编写的 hook 命令中的 `${user_config.<key>}` | 较新版本（2.1.207）会将其视为 shell 注入并拒绝；hook 则通过 `args` 或 `$CLAUDE_PLUGIN_OPTION_<KEY>` 传值 | 在面向 shell 编写的插件 hook 命令中，这种写法会被拒绝；该 hook 会被跳过并在启动时给出警告，值则通过 `args` 或 `$CLAUDE_PLUGIN_OPTION_<KEY>` 传递；`headersHelper` 也会拒绝它。monitor 不会运行 | 已完成（2026-11-19，`4ff3147125`）。hook 命令于 2026-12-01 完成。 | **部分目标。** 按相同策略将这种替换扩展到 monitor 和 helper 的执行路径。 |
| manifest 中将名称映射到条目的 `commands` | 每个键对应一个命令名称；条目通过 `source` 文件或内联 `content` 提供正文，并用 `description`、`argumentHint`、`model` 和 `allowedTools` 覆盖文件的 frontmatter | 带 `source` 的条目会被读取，并以各自的键作为名称；条目中的 `description`、`argumentHint`、`model` 和 `allowedTools` 会覆盖文件的 frontmatter；内联 `content` 不会被读取 | 已完成（2026-11-21）；其余字段于 2026-12-01 完成。**留待 jjcn 处理。** 内联 `content` 没有可供 Codex 的 skill 加载器读取的文件，因为该加载器只读取文件。 | — |
| `plugin.json` 中的 `engines["claude-code"]` | 较新版本（2.1.323）中，不在其指定版本范围内的插件不会被加载 | 判断时以 Claude Code 2.1.330（这些表格所依据的版本）为基准，采用 npm 的版本范围规则（不处理预发布版本）。插件超出范围时，会像不兼容插件一样被禁用并在启动时给出警告，而 `[claude.plugins] enable` 仍会将其启用。如果版本范围无法读取，插件会保持启用，并在日志中记录一条警告。 | 已完成（2026-12-01） | — |
| 没有 `plugin.json` 的插件，以及列出了组件的市场条目 | 对于没有 `plugin.json` 的插件，其市场目录中的条目（位于 `~/.claude/plugins/known_marketplaces.json` 所给出的 `installLocation` 下的 `.claude-plugin/marketplace.json`）就是它的 manifest；该条目中的 `id`、`source` 和 `strict` 会被略去，默认文件夹仍会被读取。有 `plugin.json` 时，`strict: true`（默认值）的条目会添加它的 `commands`、`agents`、`skills` 和 `outputStyles` 路径，并替换它所指定的 hook 事件；`strict: false` 且列出了组件的条目会与 `plugin.json` 冲突，插件不会加载 | 行为相同；冲突的插件会被排除，并在启动时给出警告，内容为 Claude Code 的消息。条目的 `hooks` 若是指向文件的路径而不是映射，则不会被读取，并会在日志中记录一条警告 | **留待 jjcn 处理。** | 已完成（2026-12-15） |
| 插件的 `dependencies`（`"<name>"`、`"<name>@<marketplace>"`、`"<name>@<marketplace>@^<version>"`，或包含 `name`、`marketplace` 和 `version`（semver 范围）的对象）与 `optionalDependencies` | 插件若有依赖未安装、被禁用，或依赖的版本超出所要求的范围，就不会加载，依赖它的插件同样不会加载；只写名称的依赖会在声明它的插件所属的市场中查找。除非范围中指定了预发布版本，否则不会匹配任何预发布版本，而未指定版本的依赖不属于任何范围。可选依赖（较新版本，2.1.331）可以单独禁用或卸载 | 行为相同，每种情况都会在启动时给出警告，措辞与 Claude Code 相同（`Dependency "<dependency>" is disabled — enable it or remove the dependency`、`Dependency "<dependency>" is not installed`、`Requires "<dependency>" <range>, installed <version>`）；但 `[claude.plugins]` 下的 `enable` 不会启用这样的插件。依赖的版本是 Claude Code 安装该插件时记录的版本，不包含标签版本之后的提交；如果没有记录，则使用其 `plugin.json` 中的 `version`。预发布版本不属于任何范围，而 jjcn 无法读取的范围（例如 `^2.0.0-0` 这样指定了预发布版本的范围）不会被检查，并会在日志中注明。`optionalDependencies` 不会被读取。无论它们是否存在，插件都会加载 | **留待 jjcn 处理。** | 已完成（2026-12-15）；版本范围和 `optionalDependencies` 于 2026-12-25 完成 |

#### 使用哪些插件

所有已安装并启用的插件都会被使用，无论其中包含什么。只有当其 `engines["claude-code"]` 范围将其排除时（参见上表），或在以下任一情况下，插件才会被整体禁用：

- 它声明了 Codex 没有对应项的组件：输出样式（`.claude-plugin/plugin.json` 中的 `outputStyles`；若 manifest 未声明，则为 `output-styles/` 目录）或频道（`channels`）；
- 它的某个文件配置了 Claude Code 自身的界面。该文件提及 `settings.json` 或 `settings.local.json`，并以整词形式提及下表中的某一项设置。

| 检查项 | 内容 |
| --- | --- |
| 文件 | `commands/`、`agents/`、`skills/`、`hooks/` 和 `scripts/` 下的文件，以及 manifest 为 `commands`、`agents`、`skills` 和 `hooks` 声明的路径下的文件，最深六层、每个不超过 1 MiB；不包括 README 文件、隐藏目录或 `node_modules` |
| 设置 | `statusLine`、`statusLineEnabled`、`outputStyle`、`spinnerVerbs`、`spinnerTipsEnabled`、`spinnerTipsOverride`、`companyAnnouncements`、`prefersReducedMotion`、`syntaxHighlightingDisabled`、`terminalTitleFromRename` |

每个被禁用的插件都会在启动时报告一条警告，说明原因以及如何启用它：

```
Claude Code plugin claude-hud@claude-hud disabled: its commands/setup.md configures Claude Code's
`statusLine` setting, which Codex does not have. To use it anyway, add "claude-hud@claude-hud"
to `enable` under `[claude.plugins]` in $CODEX_HOME/ccn-config.toml
```

如果插件列在 `$CODEX_HOME/ccn-config.toml` 的 `[claude.plugins]` 下的 `enable` 中，它照样会被使用。这项检查只是纯文本匹配，因此仅仅提到这类设置的插件也会被当作设置了该设置的插件。

如果插件的安装路径已不存在，或者既没有可读的 `plugin.json`（位于 `.claude-plugin/` 或 `.codex-plugin/` 下），在其市场目录中也没有条目，那么无论 `enable` 如何设置，它都会被排除并给出警告；其依赖缺失、被禁用，或版本超出所要求范围的插件同样如此。

## 完全兼容

行为与 Claude Code 一致的部分。如果某一行存在局限，该局限会在上文“与 Claude Code 的差异”的对应领域中说明。

### 指令与规则

| 功能 | Claude Code | Codex 中的对应行为 | 状态 |
| --- | --- | --- | --- |
| 哪些文件算作指令文件 | `~/.claude/CLAUDE.md`、`~/.claude/rules/**/*.md`，以及项目中的 `CLAUDE.md`、`.claude/CLAUDE.md`、`.claude/rules/**/*.md`、`CLAUDE.local.md` | 读取同一批文件，就地读取 | 已完成 2026-11-17 `80c1279420` |
| 项目文件的顺序 | 从文件系统顶层一直到工作目录的每一级目录 | 顺序相同，每一级目录内也采用上一行的顺序。在主目录中，`.claude` 是用户自己的配置，不会被再次读取 | 已完成 2026-11-17 `80c1279420` |
| 文件的展示方式 | 一个标题为 `Contents of <path> (<kind>):` 的章节，位于说明这些指令会覆盖默认行为的那一行之后 | 标题和该行均相同 | 已完成 2026-11-17 `80c1279420` |
| Frontmatter 与注释 | 移除 YAML frontmatter 和 HTML 注释块（段落内的注释保留）；移除后为空的文件会被跳过 | 相同 | 已完成 2026-11-17 `80c1279420` |
| `@<path>` 引入 | 被引用的文件会在引用它的文件之后引入（`@./x`、`@~/x`、`@/abs/x` 或 `@x`），引用链最多向下四层文件，代码块和行内代码中不生效，并且只引入文本类型的文件；在 `CLAUDE.md`、`CLAUDE.local.md` 和适用于所有文件的规则中可以这样引入；项目文件可以引入工作目录下的文件，而 `~/.claude/CLAUDE.md` 和用户规则可以引入任意文件 | 相同；工作目录之外的引入见“差异”，Markdown 文件路径后的逗号或句号见“尚未实现” | 已完成 2026-11-20 `f987126bd2` |
| Markdown 文件的 `@<path>` 引入后紧跟的逗号或句号 | 较新版本（2.1.339）中，逗号或句号不算路径的一部分，因此 `@notes.md,` 会引入 `notes.md` | 相同；如果引入的是其他类型的文件，逗号或句号仍算路径的一部分 | 已完成 2026-12-25 |
| 规则 `paths:` 中的 glob | 使用 Gitignore 语法；用户规则相对于工作目录解析，项目规则相对于存放 `.claude` 的目录解析；`{a,b}` 会展开，较新版本（2.1.217）中展开数量受预算限制；可以是一个列表，也可以是用逗号分隔的字符串；格式错误的模式不会造成任何问题（2.1.207） | 相同；如果某个模式展开后会产生超过 1,024 个 glob，则按花括号分组原样匹配；匹配器无法解析的 glob（`docs/{draft`、`[z-a]`）会被跳过，规则中的其他 glob 仍然生效 | 已完成 2026-11-21 |
| 哪些规则会等待某个文件 | 带有 `paths:` 的规则（用户规则，以及从文件系统顶层到工作目录的每一级目录中的规则），以及工作目录之下各目录中的 `CLAUDE.md`、`.claude/CLAUDE.md`、`CLAUDE.local.md` 和规则，所等待的是工作目录内的文件，也包括通过符号链接路径访问到的文件（2.1.198） | 相同。文件路径中的 `..` 会被解析；如果解析后文件不在工作目录下，则按真实路径进行比较，任一路径中的符号链接都会被解析。工作目录之上某一级目录的规则，也会匹配该目录下其他位置的文件 | 已完成 2026-11-21 |
| 对话压缩后按需展示的文件 | 会被遗忘，下次处理它们所覆盖的文件时会再次展示 | 相同 | 已完成 2026-11-20 `f987126bd2` |
| 恢复会话后按需展示的文件 | 不会再次展示（2.1.287） | 相同。恢复或分叉的会话会从历史中的标题读回已经展示过的文件；如果历史经过压缩，其中只保留此后展示过的文件 | 已完成 2026-11-21 |
| 对话压缩后的项目指令和 `MEMORY.md` | 会再次读取，因此可以看到本次会话早些时候所做的修改（2.1.311） | 相同。压缩重建上下文时，它们会被再次读取，并在下一次请求时再读一次，若此后有变化就重新展示；在后台执行的压缩会保留它开始时读到的内容，直到下一次请求。用户文件本来就在每次请求时读取 | 已完成 2026-11-21 |
| 托管指令：位于 `/etc/claude-code` 下的 `CLAUDE.md` 和 `.claude/rules`（macOS 上为 `/Library/Application Support/ClaudeCode`） | 最先加载，且无法排除 | 相同。每次请求时都会在用户文件之前读取它们，`claudeMdExcludes` 无法排除它们 | 已完成 2026-12-01 |
| 通过 `--add-dir` 添加的目录中的指令文件（`CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD`） | 会被加载 | 相同。设置该变量后，通过 Codex 的 `--add-dir` 添加的目录（以及它的其他可写根目录）会加载其中的 `CLAUDE.md`、`.claude/CLAUDE.md` 和无条件规则，不会加载 `CLAUDE.local.md` | 已完成 2026-12-01 |
| 位于其所属仓库内的 Git worktree（`claude -w`） | 仓库中已提交的 `CLAUDE.md` 和 worktree 之上的规则会被跳过，因为该 worktree 有自己的文件；仍会读取 `CLAUDE.local.md` | 相同 | 已完成 2026-12-01 |
| `~/.claude/rules` 中文件的顺序 | 每个目录中的条目按名称排序（Node 的 `readdir` 会对它们排序；在 Bun 下则采用目录自身的顺序），子文件夹中的文件位于子文件夹所在的位置 | 与 Node 上的 Claude Code 相同 | 已完成 2026-12-01 |
| `InstructionsLoaded` 钩子 | 每加载一个指令文件，就在后台运行一次，输出会被忽略；`matcher` 匹配的是 `load_reason`：`session_start` 和 `compact` 分别对应启动时和压缩后随上下文加载的文件，`include` 对应由 `@` 引入的文件，`path_glob_match` 对应因某个文件命中规则的 `paths:` 而加载的规则，`nested_traversal` 对应工作目录之下的 `CLAUDE.md`。输入中包含 `file_path`、`memory_type`（`User`、`Project`、`Local`、`Managed`）、`load_reason`，以及适用时的 `globs`、`trigger_file_path` 和 `parent_file_path`；`MEMORY.md` 不会上报 | 相同 | 已完成 2026-12-15 |

### 技能与斜杠命令

| 功能 | Claude Code | Codex 中的对应行为 | 状态 |
| --- | --- | --- | --- |
| 技能根目录 | `~/.claude/skills/`，以及从工作目录向上直到仓库根目录的每一级目录中的 `.claude/skills/` | 每一级目录中各有一个用户技能根目录和一个仓库技能根目录，由 Codex 自己的技能加载器与 `~/.agents/skills` 和 `.agents/skills` 一并读取 | 已完成 2026-11-17 `80c1279420` |
| `description` 缺失或为空 | 用正文第一行非空内容代替，去掉其中的标题标记，并截断到 100 个字符 | 相同 | 已完成 2026-11-17 `2471894159` |
| 没有 frontmatter 的 Claude `SKILL.md` | 加载时以文件夹名作为名称，以正文第一行非空内容作为描述 | 对用户、项目、嵌套和 Claude 插件技能根目录都相同 | 已完成 2026-11-22。**P1.** |
| Claude 技能或命令既没有描述也没有正文 | 使用 `Skill` 或 `Custom command` 作为描述 | Claude 技能和命令加载器中同样如此 | 已完成 2026-11-22。**P2.** |
| `when_to_use` | 与描述一同展示 | 以 ` - <text>` 的形式追加到描述之后 | 已完成 2026-11-17 `2471894159` |
| 自定义命令 | `~/.claude/commands/<name>.md`，以及项目和一直到工作目录的各级目录中的 `.claude/commands/<name>.md` | 由同一个加载器就地作为同名技能加载，因此会像技能一样被列出、调用和展开 | 已完成 2026-11-18 `c58a3409c6` |
| 子目录中的命令 | 按路径命名，各级目录用 `:` 连接（`commands/git/commit.md` 对应 `/git:commit`）；frontmatter 中的 `name` 会被忽略 | 相同 | 已完成 2026-11-18 `c58a3409c6` |
| 命令子目录中的 `SKILL.md` | 该文件夹本身是一个命令，按文件夹路径命名。该文件夹中的其他 Markdown 文件是它的资源；它下面文件夹中的文件又会成为命令 | 对用户、项目和插件的命令目录都相同。例如，`commands/git/audit/SKILL.md` 对应 `/git:audit`，`commands/git/audit/docs/example.md` 对应 `/git:audit:docs:example` | 已完成 2026-11-22。**P1.** |
| 插件的命令 | `<plugin>:<name>`，中间带上各级子目录；如果某个文件由清单中的 `commands` 单独指定，则为 `<plugin>:<file name>` | 相同，但作为技能加载（`commands/`，或清单中 `commands` 列出的目录和 Markdown 文件） | 已完成 2026-11-19 `3134f1b61a`，2026-11-21 |
| 命令的 frontmatter | 可选；模型看到的是 `description`，若没有则是正文第一行；`disable-model-invocation: true` 会让它不出现在模型的列表中 | 相同 | 已完成 2026-11-18 `c58a3409c6` |
| `/<name> <args>` | 调用技能或命令 | 在 TUI 中，对 Codex 列出的任何技能都适用（包括 Claude Code 的技能和 Codex 自己的技能）。在 `/` 后键入名称时，斜杠弹出列表会在命令之后列出匹配的技能；按 Enter 或 Tab 会补全名称。消息按输入原样发送，技能会像 `$<name>` 那样附加 | 已完成 2026-11-17 `0d118bdf09` |
| 对于 `/<name> <args>`，模型会得到什么 | 去掉 frontmatter 的正文；如果技能是一个目录，则以 `Base directory for this skill: <dir>` 为标题 | 相同，前提是技能的 `SKILL.md` 是本机上的文件，并且由 Codex 自己把它放入对话；命令文件也会带有该标题，标题中会附上它所在的目录 | 已完成 2026-11-17 `0d118bdf09` |
| `$ARGUMENTS`、`$ARGUMENTS[N]`、`$N` | 参数按输入原样传入；第 N 个词从 0 开始计数，按 shell 拆分单词的方式分词，并识别引号。较新版本（2.1.210）在没有第 N 个词时，会原样保留 `$ARGUMENTS[N]` 和 `$N`，因此 `awk` 程序中的 `$1` 或 `$B$2` 会保持原样；较新版本（2.1.233）还会让每个值只代入一次，不会把代入后的值再当作占位符读取；较新版本（2.1.347）将 `$N` 按一位数字读取，因此 `$20`（价格）会原样保留，而 `$ARGUMENTS[10]` 会取到第十一个词；紧跟在一个或两个大写字母之后的 `$N`（如 `ID$1`）也会原样保留，需要改用 `$ARGUMENTS[1]` | 相同；但一个或两个大写字母会单独构成一个词（`ID$1`、`$A$1`），因此 `USD$1` 或 `xA$1` 中的 `$1` 会被填入 | 已完成 2026-12-25 |
| 命名参数 | `$<name>` 取 `arguments` frontmatter 中 `<name>` 所在位置的词（`arguments` 可以是列表，也可以是用空格分隔的名称）；没有这个词时为空 | 相同 | 已完成 2026-11-17 `0d118bdf09` |
| frontmatter 值中包含 `: `（`description: Triggers include: X`） | 会加上引号，并重新读取 frontmatter（2.1.69） | 相同，技能及其 `arguments` 都如此 | 已完成 2026-11-21 |
| 以 UTF-8 字节顺序标记开头的技能、命令或子代理文件 | 较新版本（2.1.239）会把它当作没有该标记来读取 | 相同，规则文件也如此 | 已完成 2026-11-21 |
| 正文中没有占位符 | 参数会以 `ARGUMENTS: <args>` 的形式追加；在较新版本（2.1.210）中，当仅有的占位符是没有第 N 个词可取的 `$ARGUMENTS[N]` 或 `$N` 时，也会追加 | 相同 | 已完成 2026-11-21 |
| `${CLAUDE_SKILL_DIR}` | 技能所在的目录 | 相同，以 `$<name>` 提及技能时也如此；这种提及会保持其余文本原样，包括 `$ARGUMENTS` | 已完成 2026-11-17 `0d118bdf09` |
| 托管技能，以及通过 `--add-dir` 添加的目录中的技能 | 会被加载 | 相同。托管目录中的 `.claude/skills` 和 `.claude/commands`，以及通过 Codex 的 `--add-dir` 添加的目录（和其他可写根目录）中的 `.claude/skills`，都会作为项目级技能加载 | 已完成 2026-12-01 |
| frontmatter 中的 yes 与 no | 较新版本（2.1.218）在技能和插件中，除 `true` 和 `false` 外，还会把任意大小写的 `yes`、`no`、`on`、`off`、`1` 和 `0` 读取为布尔值 | 相同 | 已完成 2026-12-01 |
| 内置命令与技能同名 | 在终端会话中，技能会取代内置命令，但不会取代其别名。例如，项目中的 `usage` 技能会取代 `/usage`，而别名 `/cost` 仍会运行内置命令 | TUI 中同样如此。`/<SKILL_NAME>` 会运行技能，并占据弹出列表中该命令所在的行；别名（`/exit` 的 `/quit`、`/stop` 的 `/clean`）仍会运行内置命令。以模型服务层级命名的命令会保留其名称 | 已完成 2026-12-25 |

### 钩子

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| `hooks` 键 | 事件，每个事件包含若干组，每组有一个 `matcher` 和若干处理程序；处理程序包含 `type`、`timeout`、`async`、`statusMessage`、`if`，以及其类型所需的字段（`command`；`prompt`、`model`；`url`、`headers`、`allowedEnvVars`） | 由 Codex 的钩子引擎从相同的设置文件读取，并采用相同的结构：那三个文件，以及第四个文件——当会话运行在仓库根目录以下时，该根目录下的 `.claude/settings.local.json` | 已完成 2026-11-17 `80c1279420` |
| `hooks` 下的格式错误条目（缺少 `command` 的处理程序、不是字符串的 `matcher`、不是列表的事件） | 该条目会被忽略，文件中其他钩子保留；`timeout` 接受任意正数秒数 | 行为相同，但会给出警告；带小数的 `timeout` 会向上取整为整数秒 | 已完成 2026-11-21 |
| 用户自己的钩子 | 运行时不会逐个钩子询问 | 运行时不会出现 Codex 针对每个钩子的信任提示 | 已完成 2026-11-17 `80c1279420` |
| `CLAUDE_PROJECT_DIR` | 项目目录 | 工作目录 | 已完成 2026-11-17 `df06fbae01` |
| stdin 上的输入 | `cwd`、`hook_event_name`；工具事件的 `tool_name`、`tool_input`、`tool_use_id` 和 `tool_response`；`UserPromptSubmit` 的 `prompt`；`SessionStart` 的 `source`（`startup`、`resume`、`clear`、`compact`）；`Stop` 的 `stop_hook_active` 和 `last_assistant_message`；`SubagentStop` 的 `agent_id`、`agent_type` 和 `agent_transcript_path`；子代理钩子中的 `agent_id` 和 `agent_type`；`Notification` 的 `message`、`title` 和 `notification_type` | 字段相同 | 已完成 2026-11-17 `80c1279420` |
| JSON 输出 | `hookSpecificOutput.permissionDecision`（用于 `PreToolUse`）：`deny` 阻止调用，`allow` 不经询问直接运行调用，`ask` 询问是否允许，`updatedInput` 修改调用输入；`decision: "block"` 搭配 `reason`，适用于 `PreToolUse`、`Stop`、`SubagentStop`、`UserPromptSubmit` 和 `PostToolUse`，旧版的 `decision: "approve"` 适用于 `PreToolUse`；`additionalContext` 适用于 `SessionStart`、`SubagentStart`、`UserPromptSubmit`、`PreToolUse` 和 `PostToolUse`；还有 `systemMessage`、`continue`、`stopReason` 和 `suppressOutput` | 上述字段行为相同；未生效的部分见“尚未实现”一节。被允许的调用仍要经过设置文件中 deny 和 ask 规则的检查，这一点与 Claude Code 相同。`updatedInput` 会替换整个输入，因此对 `ReadMcpResourceTool` 而言，它需要携带 `server` 和 `uri`；如果工具无法读取某个输入，调用会在工具启动前失败，并且 `environment_id` 以及 MCP 资源调用中的 `server` 无法更改 | 已完成 2026-11-20 `f987126bd2` |
| 来自 `PreToolUse`、`PostToolUse` 和 `PermissionRequest` 的 `continue: false` 与 `stopReason` | 在该步骤的工具调用完成后，这一轮就会结束，并且不会运行 `Stop` 钩子。该调用仍按钩子的决定执行，`PostToolUse` 钩子会原样保留输出，并显示 `stopReason`；模型会在下一轮读到 `<event>:<tool> hook stopped continuation: <stopReason>` | 行为相同 | 已完成 2026-12-15 |
| `PostToolUse`：`updatedToolOutput`，以及用于 MCP 工具的 `updatedMCPToolOutput` | 较新版本（2.1.121）对所有工具都接受 `updatedToolOutput`。Claude 会读取它来代替工具的输出；对于 `Bash`，它采用该工具的输出结构（`stdout`、`stderr`、`interrupted`、`isImage`）；对于 MCP 工具，它是字符串或内容块 | 相同；以最后一个钩子的值为准 | 已完成 2026-12-15 |
| `PermissionRequest`：与 `allow` 一起给出的 `updatedPermissions` | `addRules`、`replaceRules` 和 `removeRules` 会修改某一种决定（`allow`、`ask` 或 `deny`）的规则，改动可作用于当前会话，也可写入用户、项目或项目本地的设置文件；规则的写法与 Claude Code 相同（`Bash(npm test)`，其中 `(` 和 `)` 需要转义），已存在的规则不会重复添加。写入时不会运行 `ConfigChange` 钩子 | 行为相同。会话规则的判定方式与项目本地规则相同，因此其中的 `allow` 不会让任何调用脱离沙箱 | 已完成 2026-12-15 |
| 普通 stdout | 作为 `SessionStart` 和 `UserPromptSubmit` 的上下文 | 相同 | 已完成 2026-11-17 `80c1279420` |
| 工具事件 | Claude Code 的工具名称、输入和 `tool_response` | `Bash`、`Read`、`Write`、`Edit`、`Glob`、`Grep`、`WebFetch`、`WebSearch`、`TodoWrite`、`AskUserQuestion`、`Agent` 和 `Skill` 就是这些工具自己的名称：钩子输入会携带该名称以及 Claude Code 的输入（`command`、`timeout`、`description`；`file_path`、`old_string`、`new_string`；……），其中 `Read`、`Write` 和 `Edit` 的 `file_path` 会像 Claude Code 提供的那样转为绝对路径，并且 `PostToolUse` 会收到 Claude Code 的 `tool_response`（`Bash` 为 `stdout`、`stderr`、`interrupted`；`WebFetch` 为 `bytes`、`code`、`codeText`、`result`、`durationMs`、`url`；`WebSearch` 为 `query`、`results`、`durationSeconds`） | 已完成 2026-11-17 `c14ae9210a`；绝对 `file_path` 于 2026-11-21 完成 |
| 以非零退出码结束的 shell 命令 | 视为失败，此时会运行 `PostToolUseFailure`，其中 `error` 设为 `Exit code N` 并附带输出，而不会运行 `PostToolUse` | 设置文件中的钩子行为相同。`additionalContext`，或退出码为 2 时的 stderr，会传给模型 | 已完成 2026-11-17 `df06fbae01` |
| 运行期间被取消的工具调用 | 不会运行 `PostToolUseFailure` 钩子，中断信息会改为包含在工具结果中 | 相同 | 已完成 2026-11-21 |
| `Notification` 和 `StopFailure` | 在后台运行；其输出会被忽略 | 相同。匹配器会与 `notification_type` 匹配，或与错误类型匹配 | 已完成 2026-11-17 `df06fbae01` |
| `if` | 带有 `if` 的处理程序仅在其权限规则覆盖的工具调用上运行（`PreToolUse`、`PostToolUse`、`PostToolUseFailure`、`PermissionRequest`），绝不会针对其他事件运行 | 行为相同。规则指定的工具会与调用所匹配的名称进行比较。对于 Claude Code 会匹配内容的工具，内容按如下方式匹配：对于 `Bash(git *)`，会与命令行中的每条简单命令匹配，采用 deny 规则所匹配的形式（`sudo git push` 和 `"git" push` 都会运行该钩子），命令替换、反引号、子 shell、命令组和控制流中嵌套的命令也纳入匹配，因此 `echo $(date)` 不会运行该钩子（无法拆解的命令，例如引号未闭合的命令，会运行该钩子）；`Read`、`Edit` 和 `Write` 与 `file_path` 匹配，匹配方式与路径规则相同（工作目录下任意深度的 `.env`、只在顶层匹配的 `src/**`、主目录下的 `~/.ssh/**`、绝对路径 `//etc/**`）；`Glob` 和 `Grep` 匹配 `pattern`；其他工具的内容永远不会匹配 | 已完成 2026-11-19 `358f5dc8ca`；嵌套命令、单词、包装器和路径于 2026-11-21 完成 |
| 设置文件中的 `once` | 不起作用，它只适用于 skill 的 frontmatter 中的钩子 | 不起作用 | 已完成 2026-11-19 `358f5dc8ca` |
| `type: "prompt"` 和 `type: "agent"`：判定结果 | 模型会读取处理程序的 `prompt`，用钩子输入替换 `$ARGUMENTS`（如果 `prompt` 中没有提到 `$ARGUMENTS`，则把钩子输入以 `ARGUMENTS: ...` 的形式附在 `prompt` 之后），并回答 `{"ok": true}` 或 `{"ok": false, "reason": "..."}`。`prompt` 可以是一个必须成立的条件（“所有单元测试都通过”），也可以是关于阻止或允许哪些操作的规则（“阻止任何读取 `.env` 文件的 Bash 命令”）。回答不是这样的 JSON、发生错误或超时（`prompt` 为 30 秒，`agent` 为 60 秒，或使用处理程序的 `timeout`）都不会阻止 | 相同；模型会被告知如何解读这两种内容。未满足的条件在 `PreToolUse` 和 `PostToolUse` 以外事件上的行为，见“差异”一节 | 已完成 2026-11-21 |
| `type: "prompt"` 和 `type: "agent"`：在 `PreToolUse` 和 `PostToolUse` 上条件不成立 | `PreToolUse` 会拒绝该调用，`PostToolUse` 则把原因告知 Claude。此时 `prompt` 钩子会结束这一轮并显示原因，除非它设置 `continueOnBlock: true`（较新版本，2.1.139）；`agent` 钩子则会让这一轮继续 | 相同 | 已完成 2026-12-15 |
| `type: "http"` | 钩子输入会以 JSON 形式 POST 到 `url`，服务器返回的 JSON 对象（或空响应体）会像命令的 stdout 一样被读取。2xx 范围外的响应、请求失败、响应体不是 JSON 对象，以及超时（600 秒，或 `timeout`），都属于不会阻止操作的错误 | 相同 | 已完成 2026-11-19 `57b49d1405` |
| `type: "http"`：headers | `headers` 的值可以引用环境变量（`$NAME`、`${NAME}`），只有名称位于处理程序的 `allowedEnvVars` 中时才会填入对应值，否则为空 | 相同 | 已完成 2026-11-19 `57b49d1405` |
| `type: "http"`：限制 | 设置文件中的 `allowedHttpHookUrls` 和 `httpHookAllowedEnvVars`（多个文件中的列表会合并）会缩小任何处理程序可用的 URL 和变量范围；不会跟随重定向；未为主机配置代理时，解析到私有地址或链路本地地址的主机会被拒绝，回环地址除外；`http` 处理程序不会为 `SessionStart` 运行 | 相同 | 已完成 2026-11-19 `57b49d1405` |
| 已启用插件的钩子 | 无需询问即可运行 | 对于用户自己的 `~/.claude/settings.json` 所启用的插件，行为相同。这些钩子可以看到 `CLAUDE_PLUGIN_ROOT`（安装路径）、`CLAUDE_PLUGIN_DATA`、`CLAUDE_PROJECT_DIR` 和 `CLAUDE_CODE_ENTRYPOINT` | 已完成 2026-11-18 `471d20cf39` |
| 插件钩子文件中的 `http` 处理程序 | 会运行，但受设置文件中 `allowedHttpHookUrls` 和 `httpHookAllowedEnvVars` 的约束 | Claude Code 插件行为相同；Codex 插件的钩子文件保留 Codex 的格式，其中没有 `http` 处理程序 | 已完成 2026-11-21 |
| 事件 | `PreToolUse`、`PostToolUse` 和 `PermissionRequest`（匹配器：工具名称），`UserPromptSubmit`，`SessionStart`（匹配器：`source`），`SessionEnd`，`Stop`，`SubagentStart` 和 `SubagentStop`（匹配器：代理类型），`PreCompact` 和 `PostCompact`（匹配器：`manual` 或 `auto`） | Codex 自身钩子引擎中的相同事件，在 Codex 中同名的时机运行 | 已完成 2026-11-17 `80c1279420` |
| 按名称匹配的 `matcher` | 仅允许字母、数字、`_`、`-`、空格、`,` 和 `\|`：以 `\|` 或 `,` 分隔的精确名称列表，名称两侧的空格会被忽略（`Edit, Write`、`code-reviewer`、`mcp__brave-search`）；`StopFailure` 保留更窄的字符集，即字母、数字、`_` 和 `\|` | 相同 | 已完成 2026-11-21 |
| 命令处理程序的时间限制 | 600 秒，或使用其 `timeout` | 相同 | 已完成 2026-11-17 `80c1279420` |
| 在后台留下一个进程（`some-daemon &`）并让其输出保持打开状态的命令处理程序 | 在其自身进程退出后不久结束，后台进程继续运行 | 行为相同，会继续读取输出 200 毫秒，随后钩子结束，且该进程不会被终止 | 已完成 2026-11-21 |
| 同一事件的处理程序 | 并行运行 | 相同 | 已完成 2026-11-17 `80c1279420` |
| 未提供原因的阻止（`decision: "block"` 不带 `reason`，`permissionDecision: "deny"` 不带 `permissionDecisionReason`） | 会阻止，并以 `Blocked by hook` 作为原因 | 相同 | 已完成 2026-11-20 `f987126bd2` |
| 钩子 JSON 输出中存在、但程序不认识的字段（例如更高版本才有的字段，或属于其他事件的 `hookSpecificOutput`） | 会被忽略；输出的其余部分仍然生效 | 相同 | 已完成 2026-11-20 `f987126bd2` |
| 多个决定不一致的 `PreToolUse` 钩子 | 阻止优先于询问，询问优先于允许 | 相同 | 已完成 2026-11-20 `f987126bd2` |
| 位于设置文件中或同一个插件中的两个相同处理程序（命令和 `if` 相同；`prompt` 相同；URL 相同） | 只运行一次，保留其中最后一个 | 相同 | 已完成 2026-11-20 `f987126bd2` |
| 运行命令处理程序的 shell | `/bin/sh -c`（Windows 上为 Git Bash） | Claude Code 的设置文件和插件中的钩子使用 `/bin/sh -c`；Codex 自身的钩子保留用户的 shell | 已完成 2026-11-20 `f987126bd2` |
| 命令处理程序从 stdin 收到什么 | JSON 输入加一个换行符 | 相同 | 已完成 2026-11-20 `f987126bd2` |
| 退出码既不是 0 也不是 2 的钩子 | 视为不会阻止操作的错误，并显示钩子 stderr 的第一行 | 相同（`hook exited with code N: <line>`）；请求失败或超时的 `prompt` 或 `agent` 钩子，也会以同样方式显示其错误 | 已完成 2026-11-21 |
| 会话的工作目录已不存在（例如工作树被删除）时，命令处理程序的运行位置 | 在项目目录中运行，否则在主目录中运行 | 相同 | 已完成 2026-11-21 |
| `Elicitation` 和 `ElicitationResult` | 当 MCP 服务器请求用户输入时运行，并针对服务器名称进行匹配；`Elicitation` 钩子可以代用户回答（退出码为 0 时，将 `hookSpecificOutput.action` 设为 `accept` 并附上 `content`，或设为 `decline`、`cancel`），此时不会弹出对话框，也不会运行 `ElicitationResult` 钩子；`ElicitationResult` 钩子可以更改或阻止用户的回答。退出码 2 或 `"decision": "block"` 表示拒绝，某个钩子的拒绝优先于另一个钩子的回答 | 相同。Codex 自身的 `openai/userVerification` 请求会到达钩子，但不带 `mode` | 已完成 2026-12-01 |
| 来自插件钩子的 `Notification`、`PostToolUseFailure`、`StopFailure`、`CwdChanged`、`ConfigChange`、`Elicitation` 和 `ElicitationResult` | 运行 | 对于用户启用的插件，行为相同，这些事件可来自其钩子文件或清单 | 已完成 2026-12-01 |
| 命令处理程序上的 `shell`（`bash`、`powershell`） | 选择使用的 shell | 在 macOS 和 Linux 上相同。Claude Code 文件中的钩子使用 `/bin/sh -c` 运行，这就是 `"bash"` 在这些平台上的含义；`"powershell"` 用于 Windows，而这里的 Codex 不在 Windows 上运行 | 已完成 2026-12-01 |
| `args`（不经过 shell 运行命令） | 在较新版本（2.1.139）中，`args` 会直接将命令作为程序启动，并传入这些参数，每个参数按原样使用，`${...}` 占位符会被填充 | 相同 | 已完成 2026-12-01 |
| 对 `prompt` 和 `agent` 处理程序的限制 | 同一事件中最多同时运行 12 个 `prompt` 和 `agent` 处理程序；其余处理程序会在运行中的处理程序结束后启动，其时间限制从启动时开始计算 | 相同 | 已完成 2026-12-01 |
| `type: "http"`：`headers` 中的 `Content-Length` 和 `Transfer-Encoding` | 较新版本（2.1.326）会忽略它们，长度由请求体决定 | 行为相同，它们不会出现在请求中 | 已完成 2026-12-01 |
| `type: "http"`：`NO_PROXY` | 对于被它排除在代理之外的主机，会重新检查私有地址 | 相同，遵循 Claude Code 对 `no_proxy` 和 `NO_PROXY` 的规则；此类请求不经过代理，发往经过检查的地址 | 已完成 2026-12-01 |
| 写在插件清单中而非钩子文件里的 `prompt` 和 `agent` 处理程序，以及 `if` | 运行 | 相同 | 已完成 2026-12-01 |
| 来自 `Stop` 和 `SubagentStop` 的 `additionalContext` | 在较新版本（2.1.163）中会生效 | 行为相同，文本会传给模型，这一轮会继续 | 已完成 2026-12-01 |
| 反复阻止的 `Stop` 或 `SubagentStop` 钩子，以及 `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` | 在钩子连续 8 次让这一轮继续后，较新版本会覆盖下一次阻止；每次 Claude 调用工具时都会重新计数；该变量可设置其他数值，设为 `0` 会关闭这一上限 | 行为相同，但覆盖阻止时会给出警告。不是整数的值按未设置处理 | 已完成 2026-12-25 |

### Claude 工具集

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| `Bash`、`Read`、`Write`、`Edit`、`Glob`、`Grep`、`WebSearch`、`WebFetch`、`TodoWrite`、`AskUserQuestion`、`Agent` 和 `Skill` 的参数、描述与结果文本 | Claude Code 自身的实现 | 相同，由“各工具的实现方式”一节所指的 Codex 工具之上的封装层生成，其他章节指明的参数和文本除外 | 已完成 2026-11-18 `c14ae9210a`、`092e61dcc8`、`5e56c5502a`、`bf914e9b33` |
| `Bash`：`timeout` | 以毫秒计，默认 2 分钟，最多 10 分钟 | 相同；达到上限时的行为见“与 Claude Code 的差异” | 已完成 2026-11-17 `c14ae9210a` |
| `Bash`：停止命令 | 被终止的命令（在停止时、Claude Code 退出时，以及在不将命令转入后台的版本中到达超时时）会连同其整个进程树一起被终止（tree-kill），因此运行在 `timeout` 或 `setsid` 下的进程也会停止 | 相同，对因超时停止的命令也是如此：先找到该命令的进程组，以及由该命令派生、已转入独立进程组或会话的每个进程，再向该进程组发送信号；与 Claude Code 一样，父进程已退出的进程（守护进程）不会被触及 | 已完成 2026-12-01 |
| `Bash`：结果 | 输出会做裁剪；命令失败时给出 `Exit code N` 及其输出；`(Bash completed with no output)` | 相同 | 已完成 2026-11-17 `c14ae9210a` |
| `Bash`：zsh 下以 `=` 开头的词 | 较新版本（2.1.328）运行命令时关闭 zsh 的 `EQUALS` 选项，因此 `[ a == b ]` 和 `echo ====` 可以正常工作，`=cmd` 不会被展开为命令路径 | 相同：zsh 执行命令时，会在命令前加上 `setopt NO_EQUALS`，这一步在批准后进行，因此审批提示、命令规则和 TUI 显示的都是原样给出的命令 | 已完成 2026-11-21 |
| `Read`：读取 | 从 1 开始的 `N<TAB>line` 编号；文件在限制内时读取整个文件（没有 `limit` 时为 256 KB，25,000 个 token）；拒绝读取二进制文件和目录；空文件和文件过短时的提醒 | 相同 | 已完成 2026-11-17 `c14ae9210a` |
| `Read`：再次读取未变化文件的同一范围 | 重新读取（较新版本，2.1.317；参考源码返回 `File unchanged since last read`） | 相同 | 已完成 2026-11-17 `c14ae9210a` |
| `Read`：Notebook | 每个单元格以 `<cell id="...">` 表示，带上其类型或语言，然后是它的输出：文本、图像、错误的 traceback；超过 10,000 个字符的输出会被替换为一条 `jq` 命令；读取时对单元格适用 256 KB 和 25,000 个 token 的限制 | 相同；仅对接受图像的模型提供图像 | 已完成 2026-11-20 `897f7f4914` |
| `Edit`：匹配 | 精确匹配；找不到 `old_string`，或找到多处但未提供 `replace_all` 时拒绝 | 相同 | 已完成 2026-11-17 `c14ae9210a` |
| `Write`、`Edit`：文件在读取后发生变化 | 拒绝，除非文件被完整读取（或写入）且内容仍然相同，无论修改时间如何；较新版本（2.1.295）还会拒绝内容已变化但修改时间未变的文件。该调用的 `PostToolUse` hook 写入文件的内容（例如格式化工具）算作本次调用写入。系统会记住最近使用的 100 个文件，被遗忘的文件需要重新读取 | 相同；只读取了部分的文件，当其修改时间或大小与当时不同时，也算作已修改 | 已完成 2026-11-21 |
| `Glob`：结果 | 按修改时间排序，最早的在前，保留前 100 个文件并附截断提示；包含隐藏文件和被忽略的文件；工作目录内的路径会缩短显示；`No files found`；较新版本在搜索达到时间上限时说明找到的文件不完整（2.1.317） | 相同 | 已完成 2026-11-18 `092e61dcc8`；时间上限于 2026-11-21 完成 |
| `Grep`：选项与输出 | `output_mode`、`-i`、`-n`、`-A`、`-B`、`-C`、`context`、`multiline`、`glob`、`type`；`head_limit`（默认 250，0 表示全部）和 `offset`，并附分页说明；搜索隐藏文件，排除 VCS 目录，使用 `--max-columns 500`；`Found N files`、`No files found`（其他模式下为 `No matches found`）、`Found N total occurrences across M files.`；搜索在 20 秒后停止，较新版本会说明届时找到的结果不完整（2.1.317）；较新版本按路径对行和计数排序，使 `offset` 按同一顺序分页（2.1.327），在每一页统计整个搜索的总数（2.1.208），并在 `offset` 超出最后一条结果时明确说明，而不是报告没有匹配（2.1.210） | 相同 | 已完成 2026-11-18 `092e61dcc8`；分页和时间上限于 2026-11-21 完成 |
| `WebFetch`：检查与限制 | URL 最多 2000 个字符，不含凭据且主机名带点；HTTP 升级为 HTTPS；同站重定向（添加或去掉 `www.`）最多跟随 10 次，其他重定向会被报告；10 MB；HTML 转为 Markdown；向次级模型提供 100,000 个字符，并遵循其提示词中的引用规则；预先批准的主机上的 Markdown 页面按原样返回 | 相同 | 已完成 2026-11-18 `5e56c5502a` |
| `WebFetch`：次级模型未返回文本 | 较新版本（2.1.321）会让调用失败，并给出说明这一情况的错误；此前，`No response from model` 会作为页面内容返回 | 调用失败，错误信息会建议缩小提示词范围，或通过 `Bash` 使用 `curl` | 已完成 2026-11-21 |
| `WebSearch`：参数 | `query` 至少 2 个字符；`allowed_domains` 与 `blocked_domains` 不能同时提供 | 相同，其中 `allowed_domains` 作为搜索的域名过滤器发送，`blocked_domains` 作为 `-site:` 运算符发送 | 已完成 2026-11-18 `5e56c5502a` |
| `TodoWrite`：检查 | 每一项包含 `content`、`status` 和 `activeForm`，`content` 与 `activeForm` 均非空 | 相同；进行中的步骤显示其 `activeForm` | 已完成 2026-11-18 `bf914e9b33` |
| `AskUserQuestion`：结构 | 1-4 个问题，每个问题包含 `question`、`header` 和 2-4 个选项；问题与标签均不重复；答案为 `"question"="answer"`，并带 `user notes:`；不向子代理提供 | 相同 | 已完成 2026-11-18 `bf914e9b33` |
| `Agent`：类型 | 描述中列出每种代理类型及其工具；未知类型会得到 Claude Code 的消息 | 相同，其中 `general-purpose` 是 Codex 的默认角色；类型列表中不列出 `fork` | 已完成 2026-11-18 `bf914e9b33` |
| `Grep`：ripgrep 失败且未产生结果（模式无效、路径无法读取） | 自 2.1.208 起会返回 ripgrep 的消息；此前会报告没有匹配 | 模型会被告知 ripgrep 的消息 | 已完成 2026-11-18 `092e61dcc8` |
| `Write` 和 `Edit`：写入的内容 | `Write` 按给定内容写入；`Edit` 按检测到的行尾符写回整个文件，较新版本会保留混用 CRLF 与 LF 的文件的混合行尾符（2.1.339） | 相同：文件采用内容自身的行尾符，仅当内容本身带有末尾换行时才写入末尾换行；`Edit` 让每一行未改动的文本保留其原有行尾符，对混用 CRLF 与 LF 的文件也是如此；新文本的换行沿用其所替换换行的行尾符，若新文本的换行更多，多出的换行沿用本次修改结束所在行的行尾符。写入通过 Codex 的补丁运行时完成（审批、沙箱、补丁事件、该轮次的 diff、回滚），该运行时按工具给出的字节写入文件；文件在读取后发生变化会导致写入失败 | 已完成 2026-12-15 |
| `Edit`：空的 `old_string` | 创建文件，或向空文件写入内容 | 相同 | 已完成 2026-11-17 `c14ae9210a` |
| `TodoWrite`：完成与 hook 载荷 | 只包含已完成项的列表会被清空。hook 会分别通过 `oldTodos` 和 `newTodos` 接收旧列表和所提交的列表 | Claude 工具封装层跟踪会话中的实时列表，并委托更新可见计划。全部完成的列表会清空可见计划，并在该次调用中继续作为 `newTodos` 可用 | 已完成 2026-11-22。**P1.** |
| 编辑后的诊断信息 | 每当 `Edit` 或 `Write` 修改了某个语言服务器所处理的文件，就会通知该服务器（必要时启动它）；在循环的每次请求前（轮次输入之后，以及每轮工具结果之后），服务器已报告但尚未告知模型的内容会以 `<new-diagnostics>` 的形式加入 `<system-reminder>`：只包含该文件自上次编辑以来此前未告知的诊断，最严重的在前，每个文件最多 10 条，每次最多 30 条，且不做任何等待；仅在主会话中启用，且仅在提供 `Bash` 时启用；`diagnostics: false` 会关闭某个服务器的诊断 | 相同，该消息在轮次循环的每次请求前记录。 | 已完成 2026-11-30 |
| 编辑后的诊断信息：用户看到的内容 | 会话记录中出现 `Found N new diagnostic issues`，诊断信息通过 Ctrl+O 查看 | 聊天中显示同一行；诊断信息位于会话记录浮层（Ctrl+T）中 | 已完成 2026-11-30 |
| `LSP`：提供方式 | 延迟提供：声明语言服务器后通过 `ToolSearch` 找到；工具搜索关闭时直接加载 | 相同：模型支持工具搜索时通过 Codex 的工具搜索提供，否则直接加载 | 已完成 2026-11-30 |
| `LSP`：服务器发出的请求 | 对 `workspace/configuration` 以空设置应答；其他任何请求都以客户端不具备该方法为由拒绝 | 相同 | 已完成 2026-11-30 |
| `LSP`：服务器 | 已启用插件声明的服务器（`.lsp.json`、`lspServers`），首次编辑或询问它们所处理的文件时启动；会话及其子代理共用一组；崩溃的服务器最多重启 `maxRestarts` 次，`restartOnCrash` 为 false 时从不重启；退出时会要求每个服务器关闭，并给予 `shutdownTimeout` 的时间（从 2.1.333 起未设置时为 60 秒，此前没有限制）；接受 `transport: "socket"`，但使用 stdio；请求在 `requestTimeout` 后超时（60 秒）；服务器未在其 `startupTimeout` 内应答 `initialize` 就会被停止；较新版本（2.1.333）在服务器启动期间退出时会让调用立即失败，并让未设置 `startupTimeout` 的慢速服务器继续启动：本次调用在 `requestTimeout` 后放弃，其后的调用会立即失败（`is still starting`），直到服务器启动完成 | 相同。声明按 Claude Code 的校验规则读取。一组服务器为一个会话及其子代理（一棵代理树）提供服务，作用范围为工作目录，并在其中最后一个结束时关闭；仍在启动的服务器也随其他服务器一起结束。服务器作为程序的子进程运行，位于沙箱之外，运行在程序所在的机器上：远程环境的文件会被拒绝，因为 Claude Code 不会在云会话中启动服务器 | 已完成 2026-12-25 |
| `Read`、`Edit`、`Glob`、`Grep`：不存在的路径 | 会建议一个相似的路径（`Did you mean ...?`） | 相同：如果模型省略了文件夹，则建议工作目录下的该路径；否则对 `Read` 和 `Edit` 建议同名但扩展名不同的文件；仅在本地执行器上 | 已完成 2026-12-01 |
| 对 Notebook 使用 `Edit` | 拒绝，改用 `NotebookEdit` | 相同 | 已完成 2026-12-01 |
| `NotebookEdit`：将单元格改为其他类型 | 较新版本在编辑改变单元格类型时会保存有效的 Notebook，拒绝将带有附件的单元格改为代码，并在向 hook 报告时把 Markdown 单元格标为 Markdown | 相同：改为 Markdown 的单元格会丢失输出和执行计数，改为代码的单元格会得到这两项且均为空，未指定任何类型的 `replace` 会报告单元格当前的类型。拒绝消息由 jjcn 自己提供 | 已完成 2026-12-25 |
| Plan 模式之外的 `AskUserQuestion` | 在所有权限模式下都会询问 | 在用户可选择的 Default 和 Plan 两种模式下相同 | 已完成 2026-12-01 |
| `Bash`：哪些退出码算作失败 | 除 0 以外的退出码，但 `grep`、`rg`、`find`、`diff`、`test` 和 `[` 的退出码 1 除外，它算作结果 | 相同，由命令中的最后一个程序决定，带 `&&` 的命令按通常方式理解 | 已完成 2026-12-01 |
| `Write`、`Edit`：hook 的 `tool_response` | 以 `structuredPatch` 形式包含改动 | 相同：包含带三行上下文的行级差异块（hunk），新文件则为空 | 已完成 2026-12-01 |
| `Grep`：文件顺序 | 最新的在前，修改时间相同的文件按名称排序 | 相同：ripgrep 使用其所有线程进行搜索，之后按修改时间和名称对文件排序 | 已完成 2026-12-01 |
| `Bash`：后台命令结束 | 命令结束时模型会收到通知 | 相同：模型会收到包含该命令退出码的 `<background_command_notification>`，空闲会话会由此继续运行（Codex 的 `wake_on_agent_messages` 功能，默认开启） | 已完成 2026-11-19 `6363eace6b` |
| `BASH_DEFAULT_TIMEOUT_MS`、`BASH_MAX_TIMEOUT_MS`、`CLAUDE_CODE_FILE_READ_MAX_OUTPUT_TOKENS` | 读取 | 相同，从设置文件的 `env` 和环境变量中读取；带单位书写的值见下一行 | 已完成 2026-12-01 |
| 带单位书写的数值环境变量：`BASH_DEFAULT_TIMEOUT_MS`、`BASH_MAX_TIMEOUT_MS`、`BASH_MAX_OUTPUT_LENGTH`、`CLAUDE_CODE_FILE_READ_MAX_OUTPUT_TOKENS`、`CLAUDE_CODE_WEBFETCH_DEADLINE_MS`、`MCP_TIMEOUT`、`MCP_TOOL_TIMEOUT` | 较新版本（2.1.339）：`64k` 即 64,000，带有其他单位的值（例如 `60s`）会被忽略并保留默认值 | 相同 | 已完成 2026-12-25 |
| 会话以其身份运行的子代理（`--agent`）的 `tools` 中的 `Agent(type, ...)` | 只提供列出的代理类型，并且只能启动这些类型（fork 除外）；其他类型会被拒绝，并返回 `Agent type '<type>' not found. Available agents: ...`。单独使用 `Agent` 时允许所有类型，且该列表仅对会话自身的代理生效 | 相同 | 已完成 2026-12-15 |

### 权限规则

| 功能 | Claude Code | Codex 中的对应行为 | 状态 |
| --- | --- | --- | --- |
| 来源 | `~/.claude/settings.json`、`.claude/settings.json` 和 `.claude/settings.local.json` 中的 `permissions.allow`、`ask` 和 `deny` | 同样的三个文件 | 已完成 2026-11-18 `6c5d824b9f` |
| 优先级 | 拒绝优先于询问，询问优先于允许；针对整个工具的规则（`Bash`、`WebSearch`），在判断拒绝和询问时最先检查，在判断允许时最后检查 | 相同 | 已完成 2026-11-18 `6c5d824b9f` |
| 整体拒绝一个工具（`WebSearch`、`mcp__<server>`、`mcp__<server>__*`、`mcp__<server>__<tool>`） | 完全不提供给模型 | 行为相同，该工具会从提供给模型的工具列表中移除，MCP 工具也不例外；带内容的拒绝规则（`Bash(rm *)`）不会移除任何工具，且拒绝 `Bash` 时，`Glob` 和 `Grep` 仍然保留。在会话运行期间写入的规则会立即拒绝该工具的调用，并在下一个上下文窗口开始（一次压缩之后，或在下一个会话中）时将该工具从提供的工具中移除，因此其间的请求会保留已缓存的前缀（[提示缓存](prompt-cache.md)） | 已完成 2026-11-21；时序部分于 2026-12-09 完成 |
| `Bash(...)` | 精确命令；旧式前缀 `npm run:*`（该词本身，或后跟一个空格，也可位于单独的 `xargs` 之后，但在较新版本中 `rm`、`sed` 等除外，参见“与 Claude Code 的差异”中的“执行包装器、`find` 动作和 `xargs`”）；或带 `*` 通配符的模式（`git * main`；`\*` 是字面量星号；末尾的单个 ` *` 也可匹配裸命令） | 相同 | 已完成 2026-11-18 `6c5d824b9f` |
| 复合命令 | 在引号之外按 `&&`、`\|\|`、`;`、`\|`、`\|&`、`&` 和换行拆分，heredoc 正文不参与匹配，`cd <working directory>` 部分会被丢弃。任一部分命中拒绝或询问规则，就决定整条命令的结果；允许规则只有在每个部分都被允许（或整条命令本身是精确规则）时才放行。拒绝和询问规则也会匹配嵌套在命令替换、进程替换、反引号、子 shell、命令组以及 `if`、`for`、`while` 和 `case` 主体中的命令（`echo "$(git clean -f)"` 会命中 `Bash(git clean *)`） | 相同 | 已完成 2026-11-18 `6c5d824b9f`；嵌套命令已完成 2026-11-21 |
| 匹配前丢弃的内容 | 指向普通文件的输出重定向、安全的变量赋值（`LANG=C`、`NODE_ENV=...`，即 Claude Code 保留的那份列表），以及位于开头的包装器 `timeout`、`time`、`nice`、`stdbuf`、`nohup`，内建命令 `command`（不含 `command -v`）和 `builtin`，还有 zsh 的 `noglob`；单词之间多余的空白按一个空格计算。拒绝和询问规则会丢弃任何变量赋值，无论其值是什么（`TZ="$HOME" rm`）；会像 shell 那样解析带引号和转义的词（`"rm"`、`\rm`）；还会连同选项穿透 `!`、`sudo`、`doas`、`env`、`exec`、`watch`、`ionice`、`setsid` 和 `flock` 继续查看 | 相同 | 已完成 2026-11-18 `6c5d824b9f`；词和包装器已完成 2026-11-21 |
| 命令允许规则的限制 | 前缀或通配符允许规则绝不会匹配看起来仍像复合命令的部分 | 相同 | 已完成 2026-11-18 `6c5d824b9f` |
| `Read(...)` 和 `Edit(...)` | Gitignore 模式，比较时不区分大小写。`//path` 是绝对路径，`~/path` 位于主目录，`/path` 相对于设置文件的根目录（用户文件对应 `~/.claude`），其他形式（`*.env`、`./src/**`）相对于工作目录，不含斜杠的模式可匹配任意深度。`dir/**` 覆盖该目录及其中的所有内容。在允许规则中，单个目录（`Edit(src/**)`）只匹配顶层（`<cwd>/src`，较新版本，2.1.214）；在拒绝或询问规则中可匹配任意深度。`/**`、`~/**` 和 `//**` 覆盖各自锚点下的所有内容 | 相同 | 已完成 2026-11-18 `6c5d824b9f`；锚点已完成 2026-11-21 |
| 无法用作 glob 的 `Read(...)` 或 `Edit(...)` 模式 | 较新版本（2.1.260）中，拒绝或询问规则会按其字面拼写的路径生效；允许规则不批准任何内容 | 相同，并且日志中会记录该规则的名称。哪些模式会失败由模式库决定。在这里，未闭合的 `[` 按字面处理，而未闭合的 `{`、孤立的 `}` 或反向范围（`[z-a]`）会失败 | 已完成 2026-11-21 |
| 路径规则管辖哪些工具 | `Read` 规则管辖 `Read`、`Glob` 和 `Grep`，`Glob` 和 `Grep` 会排除 `Read` 拒绝规则覆盖的文件；`Edit` 规则管辖 `Edit` 和 `Write`（带路径的 `Write(...)` 规则不起作用）；`Edit` 允许规则也会允许读取 | 相同；拒绝规则覆盖的文件会由 ripgrep glob 排除（比较时不区分大小写），随后搜索会在被搜索的目录中运行 | 已完成 2026-11-18 `6c5d824b9f`。`Glob` 和 `Grep` 会在搜索前把相关的 `Read` 排除项传给 ripgrep |
| `WebFetch(domain:<host>)` | URL 主机名，移除末尾的点后按不区分大小写的方式比较 | 相同 | 已完成 2026-11-18 `6c5d824b9f` |
| 带 `*` 的 `WebFetch(domain:...)` 规则 | `*.example.com` 覆盖子域，`*` 覆盖所有主机，其他星号只能匹配单个标签 | 对 Claude 的 WebFetch 工具而言相同。拒绝规则仍然优先于询问和允许 | 已完成 2026-11-22。**P0.** |
| `mcp__<server>__<tool>`、`mcp__<server>`、`mcp__<server>__*` | 一个 MCP 工具，或某个服务器的所有工具 | 相同；Codex 的 MCP 工具也按相同名称检查。名称中包含 `__` 的服务器有所不同（参见“与 Claude Code 的差异”） | 已完成 2026-11-18 `6c5d824b9f` |
| `Agent(<type>)` 作为拒绝规则，`Task` 按 `Agent` 处理 | 该类型会被拒绝 | 决定相同，但使用该层自己的拒绝文本 | 已完成 2026-11-18 `4e25eb7045` |
| 被拒绝的调用 | 模型会收到拒绝消息（`Permission to use Bash with command ... has been denied.`、`Permission to read ... has been denied.`、……） | 相同的文本 | 已完成 2026-11-18 `6c5d824b9f` |
| 无人可询问时的 `ask` | 在无人参与的会话中，调用不会发起询问，而是直接失败 | 当审批策略无法询问时（`never`，或未启用规则审批的 `granular`），调用会被拒绝；在 Full Access 模式下仍会询问人（参见“与 Claude Code 的差异”） | 已完成 2026-11-18 `6c5d824b9f` |
| `Agent(<type>)` | 仅作为拒绝规则生效，会移除该类型；作为允许或询问规则时不起作用 | 相同 | 已完成 2026-12-01 |

### 设置、子代理和 MCP 服务器

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 设置文件中的 `env` | 先读用户级文件，再读项目级文件和本地文件，后读取的文件优先 | 顺序相同 | 已完成 2026-11-17 `80c1279420` |
| 从子目录访问时，读取仓库根目录的 `.claude/settings.local.json` | 较新版本（2.1.211）会把本地文件放在 Git 仓库的根目录（对于链接工作树，则是主检出目录的根目录），并从其下的任意目录读取该文件，同时还会读取较早版本留在工作目录中的那个文件。两份文件都设置同一个键时，以根目录的文件为准，两份文件的权限规则都会生效，`/path` 规则仍从工作目录起算。在仓库外、根目录是用户主目录、在 Windows 上，以及根目录或其 `.git`、`.claude` 不属于当前用户时，该文件只保留在工作目录中。`.claude/settings.json` 只从工作目录读取 | 相同，适用于本 fork 读取的设置文件的各个部分，包括钩子、`env`、`effortLevel`、权限规则、已启用的插件和 MCP 审批，以及自动记忆 | 已完成 2026-11-21 |
| 子代理文件 | `~/.claude/agents/**/*.md` 和 `.claude/agents/**/*.md`，frontmatter 中包含 `name` 和 `description`，正文作为提示词；项目级文件优先于用户级文件。项目级文件会在从工作目录到仓库根目录的每一级目录中查找（不在仓库内时，一直到用户主目录），最近的一份优先；没有 `.claude/agents` 的链接工作树会沿用其主检出的文件 | 相同；标记为不受信任的项目不提供任何子代理（见“尚未实现”） | 已完成 2026-11-17 `80c1279420`；不受信任项目支持已于 2026-11-21 完成；工作目录的上级目录支持已于 2026-11-21 完成 |
| agents 目录中的其他 Markdown 文件（README、笔记） | 直接跳过，不给出警告。没有 `name`（或没有 `description`）的文件不视为子代理 | 相同；这类文件只会记录在调试日志中 | 已完成 2026-11-21 |
| 子代理的 frontmatter 不合法时 | 值中包含 `: ` 或其他会被 YAML 当作语法的字符时，会为该值加上引号并重新读取 frontmatter，因此 `description: Use this agent when: ...` 可以正常加载；裸数字或布尔值（如 `name: 3000`）会按文本处理（2.1.47） | 相同；本身是合法 YAML 的值（如 `[a, b]` 这样的列表）不加引号 | 已完成 2026-11-21 |
| 子代理的 `tools` 列表 | 未提供或为 `*` 时，子代理可以使用所有工具；为空时没有任何工具；`disallowedTools` 中列出的工具会被移除，其中 `Bash(git *)` 会移除整个 `Bash` 工具；`Task` 按 `Agent` 计算；整个 MCP 服务器可用 `mcp__<server>` 或 `mcp__<server>__*` 表示（即名称以 `mcp__<server>__` 开头的所有工具），而 `disallowedTools` 中的 `mcp__*` 会移除所有 MCP 工具 | 相同。每次构建代理的工具列表时，都会从子代理文件读取该列表，并在添加 MCP 工具和动态工具之后应用 | 已完成 2026-11-18 `bf914e9b33`；整个 MCP 服务器支持已于 2026-11-21 完成 |
| 插件中的子代理 | `<plugin>:<name>`，中间包含代理目录的子目录；`name` 默认为文件名，`description` 默认为 `Agent from <plugin> plugin`；正文可以使用 `${CLAUDE_PLUGIN_ROOT}` 和 `${user_config.KEY}`（敏感选项只给出名称，不显示值）；同名的用户级或项目级代理优先 | 相同，以角色形式实现 | 已完成 2026-11-19 `4ff3147125` |
| 用户级 MCP 服务器 | `~/.claude.json` 中的 `mcpServers` | 相同 | 已完成 2026-11-17 `80c1279420` |
| 项目级 MCP 服务器 | 读取工作目录及其上级目录中的 `.mcp.json` 文件（文件系统根目录除外），越近的越优先；其中的服务器只有在经 `enabledMcpjsonServers` 或 `enableAllProjectMcpServers` 批准，且未列入 `disabledMcpjsonServers` 后才会启用；随后是 `~/.claude.json` 为该项目保存的服务器，后者优先；在 `/mcp` 中关闭的服务器（`~/.claude.json` 中该项目条目的 `disabledMcpServers`）会被排除。项目条目取仓库主检出的条目；对于 `.git` 文件具有 `git worktree add` 所生成形态的链接工作树，也是如此 | 相同 | 已完成 2026-11-20 `f987126bd2`；链接工作树支持已于 2026-11-21 完成 |
| 服务器声明中的变量 | `${VAR}` 和 `${VAR:-default}` 会在 `command`、`args`、`env`、`url` 和 `headers` 中展开；未设置且没有默认值的变量保持原样 | 相同 | 已完成 2026-11-17 `80c1279420` |
| 远程服务器的 `headers` | 每个发往该服务器的请求都会带上这些请求头 | 相同。它们会成为 `~/.claude.json`、`.mcp.json` 和 Claude Code 插件所配置服务器的 `http_headers` | 已完成 2026-11-21 |
| 服务器的 `timeout` | 该服务器每次工具调用的时限，单位为毫秒；小于 1000 的值会被忽略 | 相同。它会成为服务器的 `tool_timeout_sec`。未设置它时适用的规则见“与 Claude Code 的差异” | 已完成 2026-11-21 |
| `MCP_TIMEOUT`、`MCP_TOOL_TIMEOUT` | 服务器启动的时限，以及未单独设置 `timeout` 的服务器每次工具调用的时限，单位为毫秒（未设置、值为零或非数字时，会保留默认值；带单位书写的值见“带单位的数值环境变量”）；值从环境中读取，设置文件中的 `env` 会向环境添加变量 | `~/.claude.json`、`.mcp.json` 和 Claude Code 插件中的服务器也相同。这些服务器的声明中两者都未设置时，它们会分别成为服务器的 `startup_timeout_sec` 和 `tool_timeout_sec`；设置文件中的 `env`（项目级设置需在 Codex 信任该项目后）优先于 Codex 自身的环境。Codex 自己的服务器保持原有配置 | 已完成 2026-11-21 |
| 设置文件、`~/.claude.json` 和 `.mcp.json` 的读取方式 | 开头的 UTF-8 字节顺序标记会被忽略；若 `.mcp.json` 是 FIFO 或指向设备的链接，则不会被读取（2.1.257） | 相同。非普通文件会按缺失处理，并在日志中记录一条警告；超过 16 MiB 的文件会报错 | 已完成 2026-11-21 |
| 会话运行的位置 | 在 `claude` 进程中运行，随该进程结束；仅在明确要求时才使用后台会话（`claude --bg`） | 相同。它在 TUI 内运行，随 TUI 一起结束。`jjcn --daemon` 会让会话在 Codex 的共享后台服务器中运行，该服务器的生命周期长于 TUI；`jjcn agents` 列出该服务器上的会话 | 已完成 2026-12-01 |
| 受管子代理，以及通过 `--add-dir` 添加的目录中的子代理 | 都会被加载。受管目录中的 `.claude/agents` 优先于项目级的，添加目录中的 `.claude/agents` 则与项目级的并列加载 | 相同。受管子代理优先于项目级；通过 Codex 的 `--add-dir` 添加的目录（以及它的其他可写根目录）中的子代理优先级高于用户级、低于项目级；Codex 自己的角色仍然优先 | 已完成 2026-12-01 |
| 正文为空的子代理文件 | 会被接受 | 相同。该代理没有自己的指令 | 已完成 2026-12-01 |
| fork 子代理的开关（`CLAUDE_CODE_FORK_SUBAGENT`） | 在较新版本（2.1.117、2.1.121；从 2.1.302 起默认开启）中，除非该变量为 `0`（或其他假值），否则 fork 模式处于开启状态；开启期间，`Agent` 接受 `subagent_type: "fork"`，即调用者的一个副本，包含其完整对话。无论 fork 模式是否开启，`context: fork` 技能都照常运行 | 相同，取值来自设置文件的 `env` 与环境。值为假值（`0`、`false`、`no`、`off`）时，描述中不会提到 fork，且 `fork` 是未知的代理类型 | 已完成 2026-12-15 |
| 子代理的名称 | 较新版本会拒绝超过 256 个字符的名称（2.1.292），也会拒绝名称中含 `:` 的代理文件（2.1.218），冒号保留给插件的命名空间使用 | 相同。这类文件会被跳过，并在日志中记录警告 | 已完成 2026-12-01 |
| 名为 `workspace` 的 MCP 服务器 | 较新版本（2.1.128）中，该名称是保留名称，该服务器会被跳过 | 相同，并在日志中记录警告 | 已完成 2026-12-01 |
| 子代理自己的记忆（`memory: user`、`project` 或 `local`） | 自动记忆开启时，子代理会拥有独立的目录，该目录在代理启动时创建。`user` 对应记忆基目录（`~/.claude` 或 `CLAUDE_CODE_REMOTE_MEMORY_DIR`）下的 `agent-memory/<name>/`，`project` 对应 `.claude/agent-memory/<name>/`，`local` 对应 `.claude/agent-memory-local/<name>/`（设置了 `CLAUDE_CODE_REMOTE_MEMORY_DIR` 时，位于该目录下）。标题为 `Persistent Agent Memory` 的自动记忆指令及其 `MEMORY.md` 会跟在提示词之后，`tools` 列表会增加 `Write`、`Edit` 和 `Read`。其他值会被忽略 | 相同，适用于由该子代理启动的代理，以及以该子代理身份运行的会话；该目录在沙箱中可写 | 已完成 2026-12-15 |
| `alwaysLoad`、工具的 `_meta["anthropic/alwaysLoad"]` 和 `_meta["anthropic/maxResultSizeChars"]` | 较新版本中，服务器的 `alwaysLoad: true` 会让其工具不进入工具搜索的延迟加载，`false` 则会让这些工具全部延迟加载（2.1.121）；工具的 `anthropic/alwaysLoad: true` 会使其预先加载，除非其所在服务器将所有工具都设为延迟加载，而 `false` 可以让服务器设为预先加载的插件工具保持延迟加载；工具的 `anthropic/maxResultSizeChars` 允许不超过该字符数的文本结果（最多 500,000 个字符）完整返回，取代 token 上限（2.1.91） | 相同，适用于 `~/.claude.json`、`.mcp.json` 和 Claude Code 插件中的服务器；同一份声明还给出 `omit_tools_from` 时，在工具搜索上 `alwaysLoad` 优先于 `omit_tools_from`，后者的其他作用保持不变 | 已完成 2026-12-15；`alwaysLoad` 优先于 `omit_tools_from` 的支持已于 2026-12-25 完成 |

### 自动记忆

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 目录 | `~/.claude/projects/<project>/memory/`，其中 `<project>` 是 Git 仓库主检出（或工作目录）的路径，除字母和数字外的每个字符都替换为 `-`；只有当链接工作树的 `.git` 文件具有 `git worktree add` 所生成的形态时，它才指向主检出 | 使用同一个目录，因此一个工具保存的记忆，另一个工具也能读取。该目录在加载会话配置时创建 | 已完成 2026-11-17 `34b9401100`；工作树检查已于 2026-11-21 完成 |
| 移动目录 | `autoMemoryDirectory`（绝对路径，或以 `~/` 开头）可设置在 `~/.claude/settings.json` 或项目的 `.claude/settings.local.json` 中，不能设置在项目共享的 `.claude/settings.json` 中（较新版本在受信任的文件夹中也接受该文件）；`CLAUDE_COWORK_MEMORY_PATH_OVERRIDE` 直接指定目录本身；`CLAUDE_CODE_REMOTE_MEMORY_DIR` 在其路径中代表 `~/.claude` | 相同，与参考来源的实现一致 | 已完成 2026-11-17 `34b9401100` |
| 指令 | 包含四类记忆，每条记忆一个文件，frontmatter 中包含 `name`、`description` 和 `type`，`MEMORY.md` 中有一行指向该文件，并说明哪些内容不应保存、何时读取记忆以及应对记忆信任到什么程度；会追加 `CLAUDE_COWORK_MEMORY_EXTRA_GUIDELINES` | 使用 Claude Code 自身的文本并填入目录 | 已完成 2026-11-17 `34b9401100` |
| 索引 | `MEMORY.md` 截断为 200 行和 25,000 个字符，截断时会附带一行警告；较新版本中，不可见字符和模仿 Claude Code 自身标记的标签会被中和（2.1.284） | 相同，但按字节计数；零宽字符和双向控制字符会被移除，Codex 或 Claude Code 自身包装标签（`</INSTRUCTIONS>`、`<environment_context>`、`<system-reminder>`）中的 `<` 会变为 `&lt;` | 已完成 2026-11-21 |
| 关闭自动记忆 | `CLAUDE_CODE_DISABLE_AUTO_MEMORY` 为 `1` 或 `true`（`0` 或 `false` 会将其开启，无论设置文件怎么写）；设置了 `CLAUDE_CODE_SIMPLE`；在 Claude Code 网页版中运行且未设置 `CLAUDE_CODE_REMOTE_MEMORY_DIR`；最后一个设置 `autoMemoryEnabled` 的设置文件将其设为 `false` | 相同。这些变量先从设置文件的 `env` 中读取，再读取 Codex 自身的环境。关闭时，指令和索引都不会显示，也不会将任何目录设为可写 | 已完成 2026-11-17 `34b9401100` |
| 重定位后的 Claude Code 配置中的自动记忆 | 使用 `CLAUDE_CONFIG_DIR` 启动时，采用 `CLAUDE_CONFIG_DIR/projects/<project>/memory`。启动时有效的 `CLAUDE_CODE_PROJECT_DIR_NAME` 会提供项目目录名 | 共享的自动记忆目录也相同 | 已完成 2026-11-22。**P0.** |
| 会话期间权限变更后的记忆目录 | 仍可写 | 相同。在要求允许的情况下，会话期间选择的权限配置（`/permissions`）会像会话启动时的配置一样，使该目录保持可写 | 已完成 2026-12-01 |

### 插件

| 功能 | Claude Code | Codex 中的对应实现 | 状态 |
| --- | --- | --- | --- |
| 安装了哪些插件 | 通过 `~/.claude/plugins/installed_plugins.json` 读取；对于每个插件，取它记录中的第一个安装项的 `installPath`，无论该安装的作用域是什么 | 相同 | 已完成 2026-11-18 `471d20cf39` |
| 启用了哪些插件 | 依次合并 `~/.claude/settings.json`、项目的 `.claude/settings.json` 和 `.claude/settings.local.json` 中的 `enabledPlugins`；对于某个 `<plugin>@<marketplace>` ID，后合并文件中的值优先，只有值为 `true` 才会启用 | 相同。已启用但未安装的 ID 会在启动时报告 | 已完成 2026-11-18 `471d20cf39` |
| 插件提供的内容 | 以 `<plugin>:<skill>` 形式命名的技能、命令、代理、MCP 服务器和钩子 | 相同的组件，由 Codex 的插件加载器从安装路径加载 | 已完成 2026-11-19 `471d20cf39`，`c58a3409c6`，`3134f1b61a`，`4ff3147125` |
| `${CLAUDE_PLUGIN_ROOT}` | 插件的安装路径；会在钩子、MCP 和 LSP 声明中以及技能、命令和代理的正文中填充，并会设置到钩子以及 MCP 和 LSP 服务器的环境中（服务器自身的 `env` 优先） | 相同 | 已完成 2026-11-18 `471d20cf39`，2026-11-21 |
| `${CLAUDE_PLUGIN_DATA}` | 插件的数据目录，在有内容引用它时创建；填充和设置的位置与 `${CLAUDE_PLUGIN_ROOT}` 相同 | 相同，但使用 Codex 为该插件保留的目录 `$CODEX_HOME/plugins/data/<plugin>-<marketplace>`（参见“尚未实现”），插件的钩子也能看到该目录 | 已完成 2026-11-21 |
| `userConfig`：值的保存位置 | 普通值保存在设置的 `pluginConfigs.<plugin id>.options` 下，标记为 `sensitive` 的值保存在安全存储中 | 普通值来自 `~/.claude/settings.json`，敏感值来自 `~/.claude/.credentials.json` 中的 `pluginSecrets.<plugin id>` | 已完成 2026-11-19 `4ff3147125` |
| `userConfig`：`${user_config.KEY}` | 会在 MCP 服务器声明以及技能、命令和代理的正文中填充（敏感选项只显示名称，不显示值），也会在钩子命令的引用处填充（较新版本在钩子的 shell 命令中拒绝使用它，要求在那里使用 `CLAUDE_PLUGIN_OPTION_<KEY>`） | 在所有这些位置都会填充 | 已完成 2026-11-19 `4ff3147125`，2026-11-21 |
| `userConfig`：`CLAUDE_PLUGIN_OPTION_<KEY>` | 出现在插件的钩子环境中；键名转为大写，除字母、数字和 `_` 之外的字符都替换为 `_` | 相同 | 已完成 2026-11-19 `4ff3147125` |
| 清单中的 `agents` 列表 | 代替 `agents/` 目录；其中单独列出的 Markdown 文件就是代理 `<plugin>:<name>` | 相同，适用于它列出的目录和文件 | 已完成 2026-11-20 `f987126bd2`，2026-11-21 |
| 清单中的 `hooks` 和 `mcpServers` | 与先加载的 `hooks/hooks.json` 和 `.mcp.json` 合并：然后按顺序处理每个条目，条目可以是另一个文件的路径，也可以是内联映射，二者可混在同一个列表中；已经加载过的钩子文件不会再次加载，后声明的服务器会替换同名服务器 | 相同；其中的 MCP bundle 不会加载（参见“尚未实现”） | 已完成 2026-11-21 |
| frontmatter 中的 `name` 已以 `<plugin>:` 开头的插件技能 | 较新版本（2.1.246）不会再次添加前缀：插件 `acme` 中的 `name: acme:review` 就是 `/acme:review` | 相同 | 已完成 2026-11-21 |
| 清单中的 `skills` 列表 | 向 `skills/` 文件夹追加内容，该文件夹仍会被扫描（较新版本 2.1.136 起不再隐藏 `skills/`） | 相同 | 已完成 2026-11-21 |
| 以 UTF-8 字节顺序标记开头的 `plugin.json` | 读取时按没有该标记处理（较新版本 2.1.246 在安装时也如此） | 相同 | 已完成 2026-11-21 |
| 项目的设置及其启用的插件 | 只有在文件夹受信任后才会计入 | 在 Codex 信任的项目中会计入；在其他项目中，它们可以关闭插件，但不能开启插件 | 已完成 2026-11-20 `f987126bd2` |
| 插件的 LSP 服务器（`lspServers`、`.lsp.json`） | 会启动；它们在编辑后向模型提供诊断信息，并提供 `LSP` 工具 | 相同（参见“Claude 工具集”）。为服务器设置 `CLAUDE_PLUGIN_ROOT`、`CLAUDE_PLUGIN_DATA` 和 `CLAUDE_PROJECT_DIR`，并在 `command`、`args`、`env` 和 `workspaceFolder` 中填充 `${CLAUDE_PLUGIN_ROOT}`、`${CLAUDE_PLUGIN_DATA}`、`${user_config.<key>}` 和 `${VAR}` | 已完成 2026-11-30 |
| 插件 `bin/` 出现在命令路径中 | 插件启用期间，其中的文件位于 `Bash` 工具的 `PATH` 中 | 相同，Codex 使用的每个 Claude Code 插件的 `bin/` 都排在模型所运行命令的 `PATH` 最前面 | 已完成 2026-12-01 |
| 根目录就是其技能的插件：根目录下的 `SKILL.md`，且没有 `skills/`、`"skills": "./"` 或 `"."` | 较新版本（2.1.94、2.1.142、2.1.221）会加载它，名称取自其 frontmatter 的 `name` | 相同 | 已完成 2026-12-01 |
| 插件 MCP 服务器的名称 | 服务器名称为 `plugin:<plugin>:<server>`，工具名称为 `mcp__plugin_<plugin>_<server>__<tool>`，权限规则和钩子匹配器也以该名称指代服务器 | 相同；名称中的字符按“与 Claude Code 的差异”下“MCP 工具的名称”所述转为 `_`。`config.toml` 中的插件设置（`plugins."<PLUGIN>@<MARKETPLACE>".mcp_servers.<SERVER>`）和 requirements 中，服务器名称与插件文件中的写法一致 | 已完成 2026-12-15 |

## 尚未实现

本节列出本程序尚未支持的 Claude Code 功能。第三列给出本程序现有的最接近的实现。

### 指令与规则

| 功能 | Claude Code | Codex 当前的情况及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `/memory` | 列出指令与记忆文件并打开它们；开启和关闭自动记忆 | 缺失。最接近的是 Codex 的 `/memories`，它针对的是 Codex 自己的记忆 | **推迟到 jjcn。** | **部分目标。** 用一条命令列出并打开已加载的指令与记忆文件，并切换自动记忆 |
| `/init` | 为项目写入 `CLAUDE.md` | Codex 的 `/init` 写入 `AGENTS.md` | **推迟到 jjcn。** | **完整目标。** 让 Claude 风格的 /init 使用项目设置流程写入 CLAUDE.md |

### 技能与斜杠命令

| 功能 | Claude Code | Codex 当前的情况及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 由定时任务调用的 `context: fork` 技能的 `background` | 当会话的定时任务以该技能作为提示词触发时，等待结果 | 在后台运行：由 `CronCreate` 调度的提示词以消息形式到达模型，模型随后调用的技能会像在任何轮次中一样启动 | **推迟到 jjcn。** | **完整目标。** 等待在由定时提示词开启的轮次中调用的 fork 技能 |
| 终端界面之外的 `/<name> <args>` | 在 `claude -p` 中也可用，适用于用户可以调用的技能 | 这是 TUI 的功能。`jjcn exec` 和其他客户端用 `$<name>` 附加技能，只有当它们像 TUI 那样，把文本与技能一起作为结构化的技能输入发送时，才会得到展开结果 | **推迟到 jjcn。** | **部分目标。** 作为 Claude CLI 接口的一部分，在非交互式 CLI 输入中展开斜杠技能及其参数 |
| 技能文本中的 `@<file>` | 调用技能时会附加该文件 | 文本保持原样 | **推迟到 jjcn。** Claude Code 的文档没有说明文件如何附加（使用哪些路径、技能目录还是工作目录、文件大小如何），因此无法依据文档进行匹配。 | — |
| frontmatter 超过 64 KB 的技能、命令或子代理 | 较新版本（2.1.340）：来自项目或插件的这类文件不会被加载，且 `/status` 会列出该文件 | 无论 frontmatter 多大都会加载 | **推迟到 jjcn。** | **完整目标。** 不加载项目或插件中的这类文件，并在 `/status` 中列出它 |
| `skillListingBudgetFraction`、`skillListingMaxDescChars` | 较新版本中，前者是技能列表可占用的上下文窗口比例（默认 `0.01`），后者是每个条目的 `description` 和 `when_to_use` 的字符数（默认 `1536`） | 不会读取，应用的是默认值。最接近的是 `skills.max_context_tokens` | **推迟到 jjcn。** | **完整目标。** 读取这两项，并使其优先于 `skills.max_context_tokens` |

### 钩子

| 功能 | Claude Code | Codex 当前的情况及最接近的实现 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| Codex 没有的事件：`PermissionDenied`、`Setup`、`TeammateIdle`、`TaskCreated`、`TaskCompleted`、`WorktreeCreate`、`WorktreeRemove`、`FileChanged`，以及较新版本中的事件：`MessageDisplay`（2.1.152）、`DirectoryAdded`（2.1.219）、`PreModelSwitch` 和 `PostModelSwitch`（2.1.251）、`PostToolBatch`（截至 2.1.328）、`PreSkillShellCommand`（2.1.332） | 运行 | 忽略。Codex 有自己的、Claude Code 没有的事件（`PreModelRequest` 和 `PostModelRequest`），设置文件的 `hooks` 也可以指定这些事件。Claude Code 的 `Interrupt`（2.1.335）就是 Codex 的同名事件（参见“与 Claude Code 的差异”） | **推迟到 jjcn。** | **部分目标。** 实现缺失的本地生命周期事件，并发出文档中所述的载荷。仅托管环境支持的事件取决于相应服务。 |
| 类型为 `auth_success`、`elicitation_complete` 的 `Notification`，以及较新版本中的 `agent_completed`（2.1.198） | 发送 | 从不发送。最接近的是 Codex 自己在 `config.toml` 中的 `notify` 程序，它在一轮结束时运行 | **推迟到 jjcn。** `agent_completed` 需要 Claude Code 的代理视图，`auth_success` 和 `elicitation_complete` 则需要对登录流程和 MCP 客户端做改动。 | **部分目标。** 覆盖与受支持的登录和 elicitation 流程相关的其余通知 |
| 写入 Codex 自己的 `hooks.json` 的 `prompt` 和 `agent` 处理器以及 `if` | 不适用 | 那里不会读取，因为 Codex 自己的 `hooks.json` 没有这些处理器 | **推迟到 jjcn。** | — |
| `PermissionRequest`：`updatedPermissions` 中的 `setMode`、`addDirectories` 和 `removeDirectories` 条目 | 会生效，权限模式或工作目录会随之改变 | 这三个条目会被跳过并给出警告，因为 Codex 没有权限模式，也没有已添加的目录（参见“对 Codex 核心的改动”） | **推迟到 jjcn。** | **完整目标。** 将模式和目录条目应用到会话和设置文件 |
| 来自 `SessionStart` 的 `watchPaths` 和 `initialUserMessage`；来自 `Notification` 的 `additionalContext`；较新版本中的以下内容：来自 `SessionStart` 的 `reloadSkills`（2.1.152）和 `sessionTitle`（2.1.152），来自 `UserPromptSubmit` 的 `sessionTitle`（2.1.94），来自任意钩子的 `terminalSequence`（2.1.141），以及 `PreCompact` 钩子通过退出码 2 或 `decision: "block"` 进行的阻断（2.1.105） | 会生效 | 忽略 | **推迟到 jjcn。** Claude Code 的文档没有列出 `Notification` 的 `additionalContext`。`sessionTitle` 需要为客户端新增一个事件，`PreCompact` 的阻断则需要改动轮次循环。 | **部分目标。** 覆盖可变的会话状态、技能重载和压缩决策。终端控制序列需要单独审查。 |
| 托管设置中的钩子、`allowManagedHooksOnly` | 无论用户的文件怎么设置，托管钩子都会运行；该设置会只保留这些钩子 | 不读取 | **推迟到 jjcn。** | **完整目标。** 应用托管钩子的优先级以及 allowManagedHooksOnly |
| 由 SDK 注册的钩子 | 通过 SDK 运行 Claude Code 的程序所提供的回调（`hooks` 选项），其运行方式与设置文件中的钩子相同，并以相同的 JSON 应答 | 缺失，因为 app-server 协议中没有让服务器为某个钩子回调客户端的请求。最接近的是线程 `config` 覆盖项中的钩子，它们作为 Codex 自己的钩子运行，并受 Codex 的信任机制约束 | **推迟到 jjcn。** | **完整目标。** 让 SDK 客户端为其线程注册钩子，并在该线程的生命周期内通过 app-server 协议对它们作出应答 |
| 作为 `PreToolUse` 决策的 `"defer"`，以及 `CLAUDE_CODE_DISABLE_DEFERRED_TOOL_RESUME` | 较新版本（截至 2.1.328）中，在 `claude -p` 里，轮次会结束，由宿主稍后应答该调用，再用 `--resume` 恢复；该变量会阻止恢复过程运行被延迟的调用。在交互式会话中，该调用走正常的权限流程。多个钩子之间，`deny` 先于 `defer`，`defer` 先于 `ask`，`ask` 先于 `allow`，并且 `defer` 旁的 `updatedInput` 会被忽略 | 会读取 `defer`，钩子间的顺序相同，其 `updatedInput` 会被忽略；在每个会话中，该调用都走正常的权限流程，`jjcn exec` 也不例外，轮次不会因延迟调用而结束，也不会为 `jjcn exec resume` 保留任何延迟调用 | **推迟到 jjcn。** | **完整目标。** 持久化延迟调用，并在非交互式恢复时接受其决策 |

### Claude 工具集

| 功能 | Claude Code | Codex 现状及最接近的能力 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 未提供的工具 | `TaskCreate`、`TaskGet`、`TaskList`、`TaskUpdate`、`TaskStop`、`EnterPlanMode`、`ExitPlanMode`、`EnterWorktree`、`ExitWorktree`、`ToolSearch`、`PowerShell`，以及供 agent 团队使用的 `TeamCreate` 和 `TeamDelete`；较新版本还有 `EndConversation`（2.1.214）和 `ListAgents`（2.1.224）；`SendMessage` 仅用于继续本会话已启动的 agent，不用于队友、向 `"*"` 的广播、结构化消息或其他会话。 | 未提供。最接近的是：任务工具可用 `update_plan`，后台命令可用 `write_stdin`，Codex 自有的 agent 工具（`wait_agent`、`send_input`、`close_agent`，或 v2 的 `send_message`、`followup_task`、`list_agents`），以及 Codex 的计划模式和工具搜索。 | **推迟到 jjcn。** | **部分目标。** 暴露任务与消息工具，以及 worktree 和计划模式接口。 |
| `Bash`：后台命令的输出与停止 | 命令会写入结果中指定的输出文件，模型用 `Read` 读取（2.1.277 之前为 `TaskOutput`），停止命令则使用 `TaskStop`。 | 读取和停止都通过 `write_stdin`；启动结果会带上命令 ID，并在 `Output so far:` 之后给出该命令在第一秒内写出的内容。 | **推迟到 jjcn。** | **部分目标。** 目标是通过后台任务注册表提供 Claude 风格的输出句柄和任务取消能力。 |
| 长结果：`Bash` 之外的其余工具，以及相应限制 | 超过工具限制时，结果会保存到文件（`Bash` 为 30,000 个字符，`Grep` 为 20,000 个，其余工具最高 50,000 个）；模型会得到路径和前 2 KB 内容；较新版本将保存文件的大小上限定为 1 GB（2.1.265），而 `bashOutputMaxChars` 和 `taskOutputMaxChars`（最高 128K 字符，2.1.261）可调整该限制。 | `Bash` 的输出见“与 Claude Code 的差异”。其他结果会像 Codex 历史记录中的任何工具输出一样被截断。不读取 Claude Code 的阈值、`bashOutputMaxChars` 和 `taskOutputMaxChars`。 | **推迟到 jjcn。** | **部分目标。** 目标是在截断前保留完整的已捕获输出，并为搜索结果和获取结果提供溢写。 |
| `Agent`：`isolation`、`team_name`、`mode` | 已接受；较新版本会忽略 `mode`（2.1.212）。 | 未接受。最接近的是 Codex 的角色及自有 agent 工具。 | **推迟到 jjcn。** `effort` 已于 2026-12-01 完成（`max` 按 Codex 的 `xhigh` 处理）；`name` 已于 2026-12-02 完成（见“差异”）；`team_name` 和 `isolation` 属于 agent 团队和 worktree。 | **部分目标。** 通过本地 agent 生命周期增加 worktree 隔离和团队角色。 |
| `CLAUDE_CODE_GLOB_TIMEOUT_SECONDS`，以及较新版本中的 `bashOutputMaxChars` 和 `taskOutputMaxChars`（2.1.261）、`CLAUDE_CODE_TOOL_MEMORY_LIMIT` 和 `CLAUDE_CODE_WEBFETCH_CACHE_TTL_MS`（2.1.233）、`CLAUDE_CODE_DISABLE_WEB_FETCH`（2.1.285）、`CLAUDE_CODE_WEB_SEARCH_REFILLS_PER_HOUR`（2.1.290），以及其他可调整工具限制的变量 | 读取。 | 不会读取，因为限制是固定的。 | **推迟到 jjcn。** | **部分目标。** 在后台任务和溢写文件中一致地应用共享输出上限。 |
| `WebFetch`：`offset`，用于在长页面中继续读取（较新版本） | 已接受。 | 无此参数。 | **推迟到 jjcn。** Claude Code 的文档提到了该参数，但没有说明页面如何据此切分。 | — |
| `Bash`：命令所改动文件的 diff（`bashEditDiffEnabled`） | 较新版本（2.1.269）会将其加入结果。 | 不读取，结果中只有命令的输出。最接近的是 Codex 界面中该轮次的 diff。 | **推迟到 jjcn。** | **部分目标。** 将命令引起的编辑与该命令关联，供渲染和符合条件的检查点使用。 |
| 代码模式（`CLAUDE_CODE_EXPERIMENTAL_CODE_MODE=1`） | 较新版本（2.1.323，实验性功能；从 2.1.333 起，开启 OpenTelemetry 跟踪时也可用）中，模型在 `REPL` 工具中编写 JavaScript，在一步内调用其他工具，每次调用都受各自规则和 `PreToolUse` hooks 约束；在代码模式关闭时恢复的会话会继续使用普通工具（2.1.339）。 | 未提供。最接近的是 Codex 自有的代码模式（功能 `code_mode`），其脚本会调用该轮次提供的工具；嵌套的 `Bash` 调用会返回一个对象（见“差异”）。 | **推迟到 jjcn。** | **部分目标。** 暴露等价的、与提供方无关的代码工具接口和兼容标志。 |
| 会话间消息：使用 `SendMessage` 向本机或账号下的另一个会话发送消息，`ListAgents`，提示词中的 `@<name>`，`crossSessionInbound`，`dialogExpiry`，`isolatePeerMachines`（消息离开本机前需要批准，在 `bypassPermissions` 下同样如此） | 较新版本（2.1.224）中，会话之间可以互发消息；不弹出权限提示的会话会将收到的消息挂起，等待批准。 | 未提供。最接近的是 v2 的 `send_message` 和 `list_agents`，它们只能触达单个会话中的 agent。 | **推迟到 jjcn。** | **部分目标。** 支持本地会话发现和消息传递。账号级消息传递取决于提供方。 |
| `AskUserQuestion`：同一回复中的其他调用 | 较新版本（2.1.345）中，一旦提出问题，该回复原本计划的其他操作就不会执行，模型会根据回答重新决策。 | 该问题不会中止该回复中的其他调用。 | **推迟到 jjcn。** | **完整目标。** 一旦提出问题，就丢弃该回复中的其他工具调用。 |
| `AskUserQuestion`：`askUserQuestionTimeout` | 较新版本中，未回答的问题在空闲 `60s`、`5m` 或 `10m` 后，会按已选项继续。该设置仅在用户设置和托管设置中有效。 | 不读取，问题会一直等待，直到得到回答。 | **推迟到 jjcn。** | **完整目标。** 在空闲时间结束后提交已选中的选项。 |

### 权限规则与设置

| 功能 | Claude Code | Codex 现状及最接近的能力 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 托管设置（`/etc/claude-code/managed-settings.json` 和 `managed-settings.d/`，即系统的设备管理），其优先级高于其他所有文件；`allowManagedPermissionRulesOnly`、`strictPluginOnlyCustomization`、`allowManagedMcpServersOnly`、`allowedChannelPlugins`、`channelsEnabled`、`pluginTrustMessage`，较新版本的键（`claudeMd`，`policyHelper` 及其 `policyHelper.path`、`policyHelper.timeoutMs` 和 `policyHelper.refreshIntervalMs`，`managedSourcesBehavior`、`enforceAvailableModels`、`requiredMinimumVersion`、`requiredMaximumVersion`、`pluginSuggestionMarketplaces`、`prependPlugins`、`appendPlugins`、`allowManagedModsOnly`、`lockedEffortLevel`（2.1.340）、`permissions.webFetchAllowRulesSkipAsk`（2.1.345）、`disableSideloadFlags`（2.1.193）、`disableCommandPluginSources`（2.1.229）、`parentSettingsBehavior`），以及只能由托管设置指定的其他键 | 已应用。 | 不读取。最接近的是 Codex 自有的 requirements 和管理配置。 | **推迟到 jjcn。** | **部分目标。** 使用 jjcn 设置加载器，为受支持的键实现本地托管设置及其优先级。 |
| 通过命令行给出的规则和设置（`--allowedTools`、`--disallowedTools`、`--tools`、`--settings`、`--setting-sources`） | 已应用；较新版本（2.1.333）在某些列表以多个值形式给出时会拒绝启动，因此一个列表需要放在一个值中（`--allowedTools "Read,Edit,Write"`）。 | 无此类选项。最接近的是用于 Codex 自有设置的 `-c key=value` 和 `--profile`。 | **推迟到 jjcn。** | **完整目标。** 按文档所述的优先级加载 Claude CLI 设置并选择设置来源。 |
| 针对某次调用的“不再询问” | 将一条允许规则写入 `.claude/settings.local.json`。 | Codex 自有的“在会话内批准”；不会向 Claude Code 的文件写入任何内容。 | **推迟到 jjcn。** | **完整目标。** 将批准提示中已批准的 Claude 模式持久化。 |
| `permissions.blockWritesOutsideWorkingDirectories`、`permissions.blockReadsOutsideWorkingDirectories` | 较新版本中，无论哪种模式，`Write`、`Edit` 和 `NotebookEdit` 都会拒绝工作目录之外的路径（2.1.314）；读取这些路径的命令会请求批准，在 bypass 和自动模式下也是如此（2.1.257、2.1.327）。 | 不读取。最接近的是用于写入的 `workspace-write` 沙箱。 | **推迟到 jjcn。** | **部分目标。** 通过权限层和沙箱层，对受支持的工具应用目录限制。 |
| `--restricted` 和 `CLAUDE_CODE_RESTRICTED=1` | 较新版本（2.1.248）中，执行命令或代码的工具以及 `WebFetch` 会被禁用，文件工具仅限在工作目录内使用，用户和项目的设置文件会被忽略。 | 无此类选项。最接近的是 `read-only` 沙箱和 `jjcn exec --ignore-user-config`。 | **推迟到 jjcn。** | **部分目标。** 为受支持的 jjcn 能力和配置来源提供受限模式。 |
| 针对 `/cd` 的 `Cd` 规则（`Cd`、`Cd(<path-pattern>)`，较新版本） | 仅指定 `Cd` 的拒绝规则会关闭 `/cd`，`Cd(<path>)` 拒绝规则会拦截其匹配的目标，无论目标以何种写法或符号链接形式出现；只要存在任意 `Cd` 允许规则，`/cd` 就会拒绝未被任何允许规则匹配的目标。模式支持 `//`、`~/` 和 `/` 锚点，并匹配完整目录路径：`*` 匹配单个路径段，`**` 可跨路径段。Claude 无法调用 `Cd`。 | 不应用。Codex 的 `/cd` 会移动会话，不受这些规则约束。 | **推迟到 jjcn。** | **完整目标。** 根据 `Cd` 允许规则和拒绝规则检查 `/cd` 的目标。 |

### 子代理

| 功能 | Claude Code | Codex 现状及最接近的能力 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 除 `name`、`description`、`model`、`effort`、`maxTurns`、`skills`、`mcpServers`、`tools`、`disallowedTools`、`permissionMode`、`autoCompactWindow`、`memory`、`hooks` 和 `initialPrompt` 之外的 frontmatter：`background`、`isolation`、`color`，以及较新版本中的 `omitClaudeMd`（2.1.271） | 使用。 | 未包含。最接近的是 Codex 角色自身的配置文件。 | **推迟到 jjcn。** `omitClaudeMd` 需要子会话在不使用 Claude Code 文件的情况下获取指令，而某个提供方会让每个会话同时获得用户的指令和 Codex 自身的指令。 | **部分目标。** 在 agent 生命周期中实现后台 agent 和隔离。保留各提供方特有的上下文限制。 |
| `tools` 下的托管工具，以及代码模式和工具搜索新增的工具 | 不适用。 | 不过滤。 | **推迟到 jjcn。** | **部分目标。** 在提供方将代码模式和搜索呈现的工具作为可选函数暴露时，对它们应用过滤。 |
| agent 团队（`TeamCreate`、队友、`team_name`），以及队友的显示位置（`teammateMode`：`in-process`、`auto`、`tmux`、`iterm2`；`--teammate-mode`） | 实验性功能；较新版本（2.1.178）会为每个会话提供一个团队，不再使用 `TeamCreate` 和 `TeamDelete`，并通过 `Agent` 工具的 `name` 启动队友。 | 未提供。最接近的是 Codex 自有的多 agent 工具。 | **推迟到 jjcn。** | **部分目标。** 支持本地队友、按名称路由和团队生命周期。账号级协调需要服务支持。 |
| fork 子代理的开关（`CLAUDE_CODE_FORK_SUBAGENT`） | 较新版本（2.1.117、2.1.121）中，子代理从父对话的副本开始；`0` 会将其关闭（2.1.328）。 | 不读取，无论该变量取何值，`Agent` 都会提供 `subagent_type: "fork"`（见“与 Claude Code 的差异”）。 | **推迟到 jjcn。** | **完整目标。** 按已配置的 Claude fork 行为为 agent 复制上下文。 |
| `@agent-<name>` 和 `@"<name> (agent)"` 形式的提及 | 提示词会指定 Claude 要使用的子代理；插件提供的子代理则通过其带作用域的名称指定（`@agent-my-plugin:code-reviewer`）；名称后紧跟的句点不属于名称的一部分（2.1.339）。 | 没有这种形式，文本会按原样传给模型。 | **推迟到 jjcn。** | **完整目标。** 将提示词中的 agent 提及解析为指定的子代理。 |

### MCP 服务器

| 功能 | Claude Code | Codex 现状，以及最接近的现有功能 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `sse` 和 `ws` 服务器 | 会启动（`sse` 已弃用） | Codex 只支持 stdio 和 streamable HTTP。对于 `sse` 服务器，Codex 会在其 `url` 上通过 streamable HTTP 尝试连接，并在日志中给出警告，因此如果它也能在该地址响应 streamable HTTP，就能正常工作；只支持旧式 SSE 传输的服务器会启动失败；`ws` 服务器会启动失败 | **留待 jjcn 处理。** | **部分目标。** 在本地服务器仍有需要时加入旧版 SSE。单独评估 WebSocket 传输。 |
| 插件的 MCP 捆绑包（`.mcpb`） | 会使用 | 不会加载；插件本身仍会被使用 | **留待 jjcn 处理。** | **完整目标。** 通过插件包和配置生命周期处理这些捆绑包。 |
| `managed-mcp.json`、`allowedMcpServers`、`deniedMcpServers`、`managedMcpServers`（较新版本，2.1.259） | 决定允许哪些服务器运行 | 不会读取 | **留待 jjcn 处理。** | **部分目标。** 加载受管 MCP 配置，并在支持的传输方式上应用策略。 |
| `--mcp-config`、`--strict-mcp-config` | 为单次运行提供服务器 | 没有此类选项。最接近的是 `-c mcp_servers.<name>...` | **留待 jjcn 处理。** | **完整目标。** 采用 Claude CLI 的来源顺序，并实施严格隔离。 |
| 服务器的提示词以 `/mcp__<server>__<prompt>` 提供，资源以 `@<server>:<uri>` 提供 | 会提供 | 取决于 Codex 自带 MCP 客户端提供的内容；不会添加这些形式 | **留待 jjcn 处理。** | **完整目标。** 通过 Claude 的命令接口和提及接口提供服务器提示词与资源引用。 |
| 后台 MCP 调用：任务、超过 2 分钟的调用、`CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS`、`CLAUDE_CODE_DISABLE_MCP_TASK_BACKGROUND`，以及较新版本中的 `CLAUDE_CODE_DISABLE_MCP_TASKS`（2.1.347） | 较新版本会将长时间调用（2.1.212）或服务器的任务（2.1.319）移到后台，并在结束时将结果告知模型；任务也会在 fork 和子代理中运行（2.1.347），设置 `CLAUDE_CODE_DISABLE_MCP_TASKS=1` 可以关闭这些任务；后台调用的结果如果超过 50,000 个字符，会保存到文件中，除非工具的 `anthropic/maxResultSizeChars` 提高了这一限制（2.1.346） | 会等待调用完成，最长不超过 `tool_timeout_sec` | **留待 jjcn 处理。** | **完整目标。** 处理基于任务的 MCP 调用和自动转入后台的 MCP 调用，支持完成和取消。 |
| 较新协议版本的 URL elicitation，以及 `bareElicitationCapability` | 较新版本（2.1.281、2.1.287）：服务器可以要求进行浏览器流程，调用会等待该流程完成 | Codex 自带的 MCP 客户端会按自己的方式应答 elicitation；不会读取该键 | **留待 jjcn 处理。** | **部分目标。** 在有可用客户端的会话中支持 URL elicitation 和能力协商。 |
| `/mcp reconnect all`、为获取更广的 OAuth 范围重新登录、`claude mcp login` 和 `logout`、`claude mcp add-json <name> -` | 较新版本（2.1.186 至 2.1.327） | Claude Code 的服务器不支持这些操作。最接近的是用于 Codex 自有服务器的 `jjcn mcp login`、`logout` 和 `add` | **留待 jjcn 处理。** | **部分目标。** 通过 jjcn 的注册表和 CLI，为兼容的 MCP 服务器提供重连、登录、登出和授权范围续期支持。 |
| 来自 MCP 服务器的技能（MCP Skills 扩展）、`disableDirectMcpSkills`，以及规则 `Skill(mcp__<server>__*)` 和 `Skill(<server>:<skill>)` | 较新版本（2.1.331，测试版）：服务器会与工具一起列出技能，每台服务器最多 100 个；每个技能都会以 `<server>:<skill>` 的形式提供给模型，并出现在 `/` 菜单中（对于插件所属的服务器，形式为 `plugin_<plugin>_<server>:<skill>`），其其他文件会作为 MCP 资源读取。在默认模式和 `acceptEdits` 模式下，加载技能时会询问用户；输入其命令时则不会询问；`deny` 和 `ask` 规则适用。除名称和描述外的 frontmatter、`!` 命令、`@` 引用以及 `${CLAUDE_PROJECT_DIR}` 都会被忽略。该功能仅在 Anthropic 的 API 上提供，或从 2.1.347 起在云提供商上提供，并且仅限 Opus 4.8 和 Sonnet 5 及之后的 Claude 模型，在 `claude -p` 中不可用。`disableDirectMcpSkills`（受管）会将其关闭 | 不会读取：只会提供以本机文件形式存在的技能，以及 Codex 自有的远程类型（见“不以本机文件形式存在的技能”） | **留待 jjcn 处理。** | **部分目标。** 通过 Codex 的 MCP 客户端和 `Skill` 工具，沿用 Claude Code 的命名和 `Skill` 规则，列出并加载 MCP 服务器的技能，并支持 `disableDirectMcpSkills`。Anthropic 的扫描和对版本的审批不在范围内。 |

### 自动记忆

| 功能 | Claude Code | Codex 现状，以及最接近的现有功能 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 在一轮结束时后台提取记忆 | 部分构建中提供，受开关控制 | 未实现：记忆只会在模型于一轮中写入时被写入。最接近的是 Codex 自有的记忆功能，其文件存放在其他位置 | **留待 jjcn 处理。** | **部分目标。** 在符合条件的轮次结束后，使用受支持的模型，并按常规写入策略提取本地项目记忆。 |
| 团队记忆、助手模式的每日日志，以及部分构建添加到指令中的过往对话记录搜索 | 部分构建中提供 | 未提供 | **留待 jjcn 处理。** | **部分目标。** 覆盖本地团队记忆、每日日志和对话记录查询。托管的团队存储不在范围内。 |

### 插件

| 功能 | Claude Code | Codex 现状，以及最接近的现有功能 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 已安装或已启用的插件发生变化 | 重新加载插件后才会显示；较新版本会自动将新安装的插件加载到已打开的会话中（2.1.337 适用于通过在另一个终端运行 `claude plugin install` 或通过 `SessionStart` 钩子安装的插件，2.1.339 适用于所有安装） | 在下一次会话开始时显示 | **留待 jjcn 处理。** | **完整目标。** 通过插件生命周期在会话期间重新加载已安装和已启用的插件。 |
| 从未设置过值的 `userConfig` 选项 | 在 `/plugin` 中，安装、启用或配置插件时会询问该选项的值；用户未提供值时使用清单中的 `default`，未标记为 `required` 且留空的选项会按空值处理（2.1.119） | 无法询问用户。会使用清单中的 `default`，未标记为 `required` 的选项会按空值读取（完成于 2026-11-21）。如果钩子的命令指定了某个必需选项却没有提供值，该钩子会被跳过并给出警告；如果 MCP 服务器的字符串中提到了该选项，则会保持原样，并在日志中给出警告。请在 Claude Code 中设置该选项 | **留待 jjcn 处理。** | **完整目标。** 提供配置提示，并将所选值存储在插件配置层中。 |
| macOS 上的 `sensitive` `userConfig` 值 | 从钥匙串读取 | 不会读取：敏感选项在那里没有值。在其他系统上，这些值从 `~/.claude/.credentials.json` 读取 | **留待 jjcn 处理。** | **部分目标。** 在受支持的平台上使用平台凭据存储，并保留平台安全的回退方案。 |
| 受管 `enabledPlugins`（其中的 `false` 会阻止用户启用某个插件）、来自 `--add-dir` 和 `--plugin-dir` 的插件、Claude Code 的内置插件 | 会应用；较新版本（2.1.333）会在 `/plugin` 的内置标签页中列出内置插件，组织设置可以在该标签页中锁定某个插件的开启或关闭状态，并将终端进度条、标签页标题的忙碌标记、随附的 spinner 提示语和文字，以及示例提示词做成可关闭的内置插件 | 不会读取：即使受管设置阻止了某个插件，该插件仍会被使用 | **留待 jjcn 处理。** | **部分目标。** 应用受管插件的优先级和目录来源。为捆绑插件复用等效的本地默认值。 |
| 插件的 `settings.json` | 会保留其中的 `agent` 键，使会话以该代理的身份运行；较新版本（2.1.323）已弃用它，并会给出警告 | 不会加载：会话不能以子代理的身份运行（见“子代理”） | **留待 jjcn 处理。** | **完整目标。** 通过 jjcn 的设置层，按文档规定的优先级加载插件设置。 |
| 管理插件的 `dependencies`（较新版本）：从已添加的市场安装缺失的依赖（2.1.116），随插件一起启用这些依赖并拒绝禁用其他插件所需的依赖（2.1.143），使用 `claude plugin prune` 移除孤立依赖（2.1.121），选择满足所有给定版本范围的依赖版本，以及在安装列出 `optionalDependencies` 的插件时一并安装这些可选依赖（2.1.331） | 由 `/plugin` 和 `claude plugin` 完成 | 未实现：jjcn 不安装 Claude Code 插件，只使用 Claude Code 已安装的插件。它在加载这些插件时检查的内容（依赖缺失、被禁用或超出其版本范围）见“差异” | **留待 jjcn 处理。** | **完整目标。** 在安装和激活期间解析并校验插件依赖。 |
| 市场策略（`strictKnownMarketplaces`、`blockedMarketplaces`；较新版本中的所有者通配符 `"owner/*"`，2.1.223，以及名称 `additionalMarketplaces` 和 `allowedMarketplaces`，2.1.232） | 来自不允许市场的插件不会加载 | 不会读取 | **留待 jjcn 处理。** | **部分目标。** 对 jjcn 支持的市场来源执行策略。 |
| Mods（较新版本，2.1.287 至 2.1.339）：插件的 JavaScript 或 TypeScript 模块，以及内置 mod，例如图表 mod easel | 通过 `$` 接口在 Claude Code 内部运行的代码：它会介入提示词、轮次、工具调用（`tool.check`）、代理和请求，调用模型（`$.model.complete` 和 `$.model.stream`，从 2.1.339 起支持 messages、tools 和 `from`），注册工具和命令（也可从 `session.start` 内部注册，2.1.335），持有长期运行的子进程（`$.process.open`，2.1.336），发送自己的 OpenTelemetry 记录（2.1.333），并绘制窗格和条带；受管设置可能只允许受管 mod（`allowManagedModsOnly`） | 不会加载，也不会给出提示；插件其余部分仍会被使用。介入提示词和工具调用的部分可以映射到本 fork 的钩子；该接口没有对应实现 | **留待 jjcn 处理。** | **部分目标。** 在明确的执行边界下评估本地 JavaScript 或 TypeScript mod。覆盖受支持的 mod API 和兼容的内置 mod。 |
| 较新版本的市场来源：`archive`（通过 HTTPS 获取的 zip，2.1.224）、`command`（2.1.229）、`headersHelper`（2.1.238）、GitLab（2.1.232）、`skipLfs`（2.1.153）；`defaultEnabled: false`（2.1.154）；`.claude/skills` 文件夹中的插件（2.1.157）；通过 `--plugin-dir` 传入的插件文件夹（2.1.265） | 从这些来源安装和加载插件 | 不会读取：只使用 Claude Code 已安装的插件 | **留待 jjcn 处理。** | **部分目标。** 增加对以下内容的支持：受支持的 HTTPS 归档来源和 Git 来源、市场默认值和插件目录发现。单独审查以命令为后端的来源。 |
| 插件的监控、工作流和主题（较新版本） | 会使用 | 不会加载 | **留待 jjcn 处理。** | **部分目标。** 通过对应的本地子系统加载插件的监控、工作流和主题。 |
| `extraKnownMarketplaces` | 按名称注册市场，并带有 `source` 和 `autoUpdate`；项目条目只有在文件夹受信任后才会注册；受管条目从 2026-11-30 起会自动更新，除非设置了 `"autoUpdate": false`（2.1.331） | 不会读取。最接近的是 `config.toml` 中的 `marketplaces.<NAME>` | **留待 jjcn 处理。** | **完整目标。** 注册这些市场，并优先于同名的 `marketplaces` 条目；项目条目仅在受信任的项目中注册。 |

### 本 fork 读取的文件之外

以下 Claude Code 特性不属于本程序读取的配置。

| 特性 | Claude Code | Codex 现状及其最接近的功能 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| 输出样式（`outputStyle`、`~/.claude/output-styles/`） | 替换系统提示词的部分内容；较新版本新增内置样式 `Concise`（2.1.237） | 不读取。最接近的是 `config.toml` 中的 `personality`、`developer_instructions` 和 `model_instructions_file`，以及用于[替换指令章节](prompt-sections.md)的文件 | **推迟至 jjcn。** | **完整目标。** 加载内置和用户定义的输出样式，并将其应用于会话提示词。 |
| `alwaysThinkingEnabled`、`MAX_THINKING_TOKENS`、`CLAUDE_CODE_DISABLE_ULTRATHINK`（较新版本，2.1.316） | 设置模型的思考量 | 不读取。最接近的是 `model_reasoning_effort`，它由 `effortLevel` 设置（参见“与 Claude Code 的差异”） | **推迟至 jjcn。** Codex 的模型使用推理强度，而不是思考开关。关闭思考意味着采用模型的最低强度，而配置在读取时并不知道这一强度是多少；模型不具备的推理强度会被拒绝或替换。`CLAUDE_CODE_DISABLE_ULTRATHINK` 无需额外处理，因为本 fork 从不为 `ultrathink` 提高推理强度。 | **部分目标。** 应用提供方所暴露的兼容推理强度控制和模型专属上限。 |
| `~/.claude/keybindings.json`、`editorMode`，以及较新版本中的 `keybindingFlavor`（2.1.238）、vim 的可视模式（2.1.118）和操作 `selection:clear`（2.1.234）与 `effortSlider:*`（2.1.284） | 按键绑定和 vim 模式 | 不读取。最接近的是 `[tui.keymap]`，以及 Codex 的 `/keymap` 和 `/vim` | **推迟至 jjcn。** | **部分目标。** 导入兼容的按键绑定和编辑器模式，然后按 TUI 支持的范围实现缺失的本地编辑操作。 |
| 会话：`~/.claude/projects/` 下的会话记录、`--continue`、`--resume`、`--fork-session`、`cleanupPeriodDays`，以及较新版本中的 `claude purge`（2.1.126 中为 `claude project purge`，2.1.288 中更名）和 `CLAUDE_CODE_PROJECT_DIR_NAME`（2.1.234） | 保留、恢复和清理 | Codex 会继续和恢复自己的会话，`/import` 可以导入近期的 Claude Code 对话。当启动器设置 `CLAUDE_CONFIG_DIR` 时，`CLAUDE_CODE_PROJECT_DIR_NAME` 已经会选择共享的自动记忆目录 | **推迟至 jjcn。** | **部分目标。** 读取并导入采用受支持事件类型的本地会话记录，然后为这些会话提供恢复、分叉和保留功能。 |
| 作为命令的 `/rewind`，以及跨越 `/clear` 的检查点 | 较新版本还可以回到 `/clear` 之前（2.1.191） | 没有 `/rewind` 命令，连续按两次 Esc 可以回退（参见“与 Claude Code 的差异”）。无法回到 `/clear` 之前 | **推迟至 jjcn。** | **部分目标。** 目标为 /rewind 命令，以及受支持的检查点跨 clear 恢复。 |
| `/compact <instructions>`、自动压缩及其开关 `autoCompactEnabled`，以及较新版本中的空闲压缩（`idleCompaction`、`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`，2.1.299）和 `/autocompact`（2.1.288） | 支持带重点的按需压缩，也会自动压缩；`/config` 会显示并修改 `/autocompact` 设置的窗口（2.1.334） | Codex 自己的 `/compact` 和 `model_auto_compact_token_limit` | **推迟至 jjcn。** | **部分目标。** 通过可用的提供方路径支持自定义压缩指令和本地空闲压缩设置。`autoCompactEnabled: false` 会关闭自动压缩，其优先级高于 `model_auto_compact_token_limit`。 |
| 没有 Codex 对应项的内置命令（`/security-review`、`/context`、`/cost`、`/add-dir`、`/doctor` 等；较新版本中的 `/code-review`、`/cd`、`/reload-skills`、`/subtask`、`/checkup`、`/skill-doctor`、`/doctor prompt-audit`、`/team-onboarding`、`/powerup`、`/scroll-speed`、`/focus`、`/usage`、`/list-agents`） | 已有 | Codex 自己的命令（`/review`、`/status`、`/diff` 等），其中包括 `/cd` 和 `/usage`；缺失的命令可以写成技能 | **推迟至 jjcn。** | **部分目标。** 在 jjcn 具备底层能力的地方添加等价的本地命令，包括 /reload-skills 和诊断命令。 |
| Worktrees（`--worktree`、`.worktreeinclude`、`worktree.*`：`worktree.symlinkDirectories`、`worktree.sparsePaths`，以及较新版本中的 `worktree.baseRef`（2.1.133）） | 在独立 worktree 中运行的会话 | `--worktree` 会在新的受管理 Git worktree 中运行会话，并且提供 `/worktree`；不读取 `.worktreeinclude` 和 `worktree.*` 设置 | **推迟至 jjcn。** | **完整目标。** 通过 jjcn 的 worktree 生命周期支持 worktree 的 CLI 选择、baseRef、纳入的文件、符号链接目录和稀疏检出。 |
| `claude -p` 及其选项（`--output-format`、`--input-format`、`--json-schema`、`--max-turns`、`--system-prompt`、`--append-system-prompt`；较新版本中的 `--exclude-dynamic-system-prompt-sections`（2.1.98）、`--forward-subagent-text`（2.1.212）、`--append-subagent-system-prompt-file`（2.1.261）、`--system-prompt-snapshot`（2.1.267）、`CLAUDE_CODE_DISABLE_UNCHECKED_ACTIONS_ERROR`（2.1.337）） | 无人参与的运行，可使用这些控制项；当自动模式无法检查某项操作时，较新版本会以 `is_error: true` 和退出状态 1 结束运行，除非设置了 `CLAUDE_CODE_DISABLE_UNCHECKED_ACTIONS_ERROR=1`（2.1.337） | `jjcn exec`，带有 `--json`（Codex 自身格式的事件）和 `--output-schema`；其他选项没有对应项 | **推迟至 jjcn。** | **部分目标。** 基于 jjcn 自己的 CLI 提供兼容的 print 模式命令，以及受支持的 JSON、流式和输入标志。 |
| `/loop`，以及 `CLAUDE_CODE_LOOP_KEEPALIVE`（较新版本，2.1.319） | 已有 | 没有 `/loop`，也不读取该变量。最接近的是 `CronCreate`（参见“与 Claude Code 的差异”） | **推迟至 jjcn。** | **部分目标。** 目标为 /loop 和持久化的本地计划任务，并为受支持的传输方式在文档中说明限制。 |
| 通道 | 向会话推送事件 | 无 | **推迟至 jjcn。** | **部分目标。** 单独评估本地通道投递与基于账号的通道。 |
| `respectGitignore`、`fileSuggestion`、`defaultShell`、`plansDirectory`、`CLAUDE_CODE_DISABLE_FILE_MENTIONS`（较新版本，2.1.299） | 调整文件补全、shell 以及计划文件的存放位置 | 不读取 | **推迟至 jjcn。** | **部分目标。** 在 CLI 中支持兼容的文件建议、shell 选择和路径自定义。 |
| 工作流：`Workflow` 工具、`/workflows`、`.claude/workflows`、`disableWorkflows`、`enableWorkflows`、`workflowKeywordTriggerEnabled`、`workflowSizeGuideline`、`ultracode` 关键字、`CLAUDE_CODE_WORKFLOW_MAX_CONCURRENT_AGENTS` | 在较新版本（2.1.154 到 2.1.333；参考源码中的早期形式仍受构建标志控制）中，Claude 编写的脚本可在后台运行数十到数百个子代理，并且 Claude 可以停止其中一个，同时其余子代理继续运行（2.1.333） | 无。最接近的是 Codex 的多代理工具和 `jjcn exec` | **推迟至 jjcn。** | **部分目标。** 运行本地工作流脚本，为受支持的环境提供有界子代理调度器和工作流命令。 |
| 后台会话和代理视图：`claude --bg`、`/bg`、`claude agents`、`claude attach`、`claude logs`、`/stop`、`worktree.bgIsolation`、`disableAgentView`，以及 `~/.claude.json` 中的 `defaultToAgentsView` 和 `leftArrowOpensAgents` | 在较新版本（2.1.139 到 2.1.290；参考源码中的早期形式仍受构建标志控制）中，会话以分离方式运行，可在同一个视图中列出、回复并接入 | 没有 `--bg`、`attach` 或 `logs`。最接近的是后台服务器（`jjcn --daemon`），其会话由 `jjcn agents` 和 `/agents` 列出，另有 `jjcn resume`、`/fork`、`/ps` 和 `/stop` | **推迟至 jjcn。** | **部分目标。** 通过 jjcn 自己的守护进程和会话界面实现分离的本地会话，以及接入、日志和停止功能。`disableAgentView` 会关闭这些功能；另外两项会打开 jjcn 的代理视图。 |
| 立即发送（`ctrl+enter`） | 在较新版本（2.1.275）中，排队中的消息会立即发出，并打断当前轮次；正在运行的工具会移到后台，而不是停止 | 未提供。最接近的是 Codex 的队列，可按 Esc 中断 | **推迟至 jjcn。** | **完整目标。** 立即发送排队中的消息，同时保留文档所述的后台工具行为。 |
| `--safe-mode`、`CLAUDE_CODE_SAFE_MODE` | 在较新版本（2.1.169）中，启动时关闭 `CLAUDE.md`、插件、技能、钩子和 MCP 服务器 | 没有这样的选项，也没有等价功能。Claude Code 的配置始终会被读取 | **推迟至 jjcn。** 五个来源各自都需要一个开关。 | **完整目标。** 在安全模式启动期间禁用文档所述的配置和扩展来源。 |
| OpenTelemetry（`CLAUDE_CODE_ENABLE_TELEMETRY`、`OTEL_*` 变量、`otelHeadersHelper`），以及较新版本新增的内容（`OTEL_LOG_RAW_API_BODIES`、`OTEL_LOG_ASSISTANT_RESPONSES`、`OTEL_METRICS_INCLUDE_REPOSITORY`、`OTEL_RESOURCE_INCLUDE_HOST`、`TRACEPARENT`、`OTEL_LOG_SYSTEM_PROMPTS`（2.1.346）、新事件和属性、HTTP 导出重试、IPv6 端点和 `user:password@` 端点（2.1.347）；2.1.98 到 2.1.347） | 导出 Claude Code 的指标、事件和追踪数据 | 不读取，`TRACEPARENT` 除外。最接近的是 `config.toml` 中的 `[otel]`，它使用 Codex 自己的事件；辅助程序方面最接近的是 `otel.headers_helper` 和 `otel.headers_helper_refresh_interval_ms` | **推迟至 jjcn。** | **部分目标。** 为受支持的遥测事件提供兼容的指标和追踪配置。请求头辅助程序优先于 `otel.headers_helper`。 |
| 模型请求的重试与流式传输：`CLAUDE_CODE_MAX_RETRIES`、`CLAUDE_CODE_RETRY_WATCHDOG` 及其变量、`CLAUDE_CODE_OVERLOADED_RETRY_BASE_DELAY_MS` 和 `MAX_DELAY_MS`、`CLAUDE_CODE_NONSTREAMING_TIMEOUT_RETRIES`、`CLAUDE_ENABLE_STREAM_WATCHDOG`、`CLAUDE_CODE_GZIP_REQUEST_BODIES`、`CLAUDE_CODE_DISABLE_RESPONSE_COMPRESSION`、`CLAUDE_CODE_RETRY_WATCHDOG_MAX_SUBAGENT_MODEL_LIMIT_WAIT_MS` | 在较新版本（2.1.186 到 2.1.336）中，无人值守的重试会等待过载和用量限制结束，并支持退避；在会切断压缩响应的代理环境中，使用未压缩的模型响应（2.1.331）；在某些用量限制下结束子代理的等待（2.1.336） | 不读取。最接近的是 `config.toml` 中某个模型提供方的 `request_max_retries`、`stream_max_retries` 和 `stream_idle_timeout_ms` | **推迟至 jjcn。** | **部分目标。** 将兼容的重试和流式控制映射到支持它们的提供方。 |
| 较新版本中用于调整 Claude Code 自身运行的变量：`AI_AGENT`（用于子进程，2.1.120）、`CLAUDE_CODE_PERFORCE_MODE`（2.1.98）、`CLAUDE_CODE_SUBPROCESS_ENV_SCRUB`（2.1.98）、`CLAUDE_CODE_SCRIPT_CAPS`（2.1.98）、`CLAUDE_CODE_SIMPLE_SYSTEM_PROMPT`（2.1.330）、`CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS`（2.1.328；从 2.1.333 起，其值为 `0` 时还会让 SDK 会话的后台命令、监视器和唤醒在宿主退出后继续运行）、`CLAUDE_CODE_DISABLE_AGENT_PROGRESS_SUMMARIES` 和 `CLAUDE_CODE_RESUME_HINT_COMMAND`（2.1.323） | 读取 | 不读取 | **推迟至 jjcn。** | **部分目标。** 随着对应的本地功能实现，逐一支持这些变量。将服务和模型专属变量限制在受支持的提供方内。 |
| `maxEffortLevel`、`modelSettings` | 较新版本中，会话可用的推理强度设有上限，取所有文件中的最低值（2.1.267）；`/effort` 和 `/model` 选择器还会为每个模型保存强度级别，其优先级高于 `effortLevel`（2.1.251） | 不读取。最接近的是 `model_reasoning_effort` 和 `plan_mode_reasoning_effort` | **推迟至 jjcn。** | **部分目标。** 将每种推理强度都限制在该上限内，并将保存的级别应用于 `[hooks.models]` 将其名称映射到的模型；两者的优先级都高于 `model_reasoning_effort`。 |
| `fastMode`、`fastModePerSessionOptIn` | 某些模型提供的更快输出模式；除非通过按会话选择启用，让每个会话主动请求，否则会为新会话保留该模式 | 不读取。最接近的是 `config.toml` 中的 `service_tier` | **不在范围内。** 继续使用模型提供方的服务层级。 | **部分目标。** 将其映射到提供方的更快层级，优先级高于 `service_tier`。 |
| `awsAuthRefresh`、`awsCredentialExport` | 为 Bedrock 刷新 AWS 凭证或以 JSON 打印凭证的命令；`awsCredentialExport` 会在 10 分钟后放弃（2.1.332） | 不读取。最接近的是 `[model_providers.amazon-bedrock.aws]` 的 `credential_export` 和 `auth_refresh` | **推迟至 jjcn。** | **完整目标。** 为 Bedrock 提供方运行这些命令，优先级高于其 `aws` 设置。 |
| `showThinkingSummaries` | 展开思考内容时显示完整的思考摘要；关闭时显示为占位内容 | 不读取。最接近的是 `hide_agent_reasoning` 和 `model_reasoning_summary` | **推迟至 jjcn。** | **完整目标。** 根据它显示或隐藏推理摘要，优先级高于 `hide_agent_reasoning`。 |
| `fileCheckpointingEnabled` | `false`：不保留 Claude 编辑的文件，因此 `/rewind` 无法恢复它们 | 不读取。最接近的是 `ccn-config.toml` 中的 `harness.file_checkpoints` | **推迟至 jjcn。** | **完整目标。** 读取该设置，优先级高于 `harness.file_checkpoints`。 |
| `respondToBashCommands` | `false`：`!` 命令的输出会加入对话，但不产生回复；默认情况下 Claude 会回复 | 不读取。与设置为 `false` 时一样，输出会加入对话，模型不回复 | **推迟至 jjcn。** | **完整目标。** 除非该设置为 `false`，否则在 `!` 命令后开始一轮。 |
| `showClearContextOnPlanAccept` | `true`：在计划审批中新增第一个选项“是，清除上下文并……”，该选项仅以计划为起点 | 不读取。Codex 的计划提示始终将“是，清除上下文并实现”作为第二个选项 | **推迟至 jjcn。** | **完整目标。** 仅在该设置开启时提供该选项，并将其放在第一位。 |
| `promptSuggestionEnabled` | 输入框中显示灰色的预测内容；在 Anthropic 的 API 上需要开启遥测，在其他环境中需要设置 `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1` | 无 | **推迟至 jjcn。** | **部分目标。** 使用会话所用的模型建议下一条提示词，并由该设置控制开关。 |
| `processWrapper` | 在较新版本（2.1.210）中，启动器命令会放在 Claude Code 启动的后台进程前面；`CLAUDE_CODE_PROCESS_WRAPPER` 优先 | 不读取。后台进程会在不加包装的情况下启动。 | **推迟至 jjcn。** | **完整目标。** 通过该启动器启动 jjcn 自己的后台进程。 |
| 深度链接（`claude-cli://`）、`disableDeepLinkRegistration` | Claude Code 会注册协议处理程序，用它打开会话并预填提示词；该设置会阻止注册 | 无。没有注册任何处理程序。 | **推迟至 jjcn。** | **部分目标。** 注册一个用于打开 jjcn 会话的处理程序，除非该设置为 `"disable"`。 |
| `companyAnnouncements` | 启动时显示列表中的一条公告，首次启动时显示第一条 | 不读取 | **推迟至 jjcn。** | **完整目标。** 在启动时显示这些公告。 |
| `theme` | 界面的配色：`auto`、`dark`、`light`，它们对应的色盲优化形式和 ANSI 形式，或自定义主题 | 不读取。最接近的是 `tui.theme`，它只设置语法高亮 | **推迟至 jjcn。** | **部分目标。** 将内置主题映射到 jjcn 的配色，优先级高于 `tui.theme`。 |
| `syntaxHighlightingDisabled` | `true`：diff、代码块和文件预览以纯文本显示 | 不读取；高亮没有开关 | **推迟至 jjcn。** | **完整目标。** 根据它关闭高亮。 |
| `prefersReducedMotion` | 减少或关闭旋转指示器、微光和闪烁效果 | 不读取。最接近的是 `tui.animations` 和 `tui.effects.<NAME>` | **推迟至 jjcn。** | **完整目标。** 读取该设置，优先级高于 `tui.animations`。 |
| 旋转指示器文本：`spinnerTipsEnabled`、`spinnerTipsOverride`、`spinnerVerbs` | 提示和动词会在旋转指示器行中轮换显示；用户自己的提示和动词会被添加，或替换内置的提示和动词（提示对象、`tipsFile`、`label` 和 `excludeDefault`，来自用户设置和托管设置，2.1.247）；从 2.1.333 起，随附的提示和词语是内置插件，当这些插件关闭时，用户自己的提示和词语仍会显示 | 不读取。最接近的是用于欢迎屏幕提示的 `tui.show_tooltips`；动词没有对应设置 | **推迟至 jjcn。** | **完整目标。** 根据这些设置在 jjcn 的旋转指示器中显示提示和动词，优先级高于 `tui.show_tooltips`。 |
| `terminalTitleFromRename` | `false`：会话命名后，终端标签页保留生成的标题 | 不读取。最接近的是 `tui.terminal_title`，其 `thread-name` 项显示名称 | **推迟至 jjcn。** | **完整目标。** 根据它保留或替换标题，优先级高于 `tui.terminal_title`。 |
| `terminalProgressBarEnabled` | 在支持该功能的终端（ConEmu、Ghostty 1.2.0、iTerm2 3.6.6）中显示进度指示器，并在后台代理或工作流运行期间保持显示；从 2.1.333 起，它跟随标签页的忙碌状态，并且是内置插件 | 无 | **推迟至 jjcn。** | **完整目标。** 向这类终端报告进度，并由该设置控制开关。 |
| `verbose`、`viewMode` | 完整显示每次工具调用的输入和输出；或指定启动时使用的视图，取值为 `"default"`、`"verbose"` 或 `"focus"`，它优先于另一项设置，也优先于 `/focus` | 不读取。最接近的是用于查看完整记录的 Ctrl+T、`tui.collapse_turn_details` 和 `tui.raw_output_mode` | **推迟至 jjcn。** | **部分目标。** 以它们指定的视图启动，优先级高于 `tui.collapse_turn_details`；`--verbose` 的优先级高于两者。 |
| `showTurnDuration` | `false`：隐藏回复后显示本轮耗时的行 | 不读取。`Worked for ...` 行始终显示。 | **推迟至 jjcn。** | **完整目标。** 根据它隐藏该行。 |
| `awaySummaryEnabled` | 用户离开几分钟后返回时显示的一行摘要；`CLAUDE_CODE_ENABLE_AWAY_SUMMARY` 优先 | 不读取。最接近的是 `tui.auto_recap` | **推迟至 jjcn。** | **完整目标。** 读取该设置，优先级高于 `tui.auto_recap`。 |
| `preferredNotifChannel` | Claude Code 的通知方式：`auto`、`terminal_bell`、`iterm2`、`iterm2_with_bell`、`kitty`、`ghostty`、`notifications_disabled` | 不读取。最接近的是 `tui.notifications` 和 `tui.notification_method` | **推迟至 jjcn。** | **部分目标。** 映射 jjcn 能够发送的通知渠道，优先级高于 `tui.notification_method`；`notifications_disabled` 会关闭通知。 |
| `~/.claude.json` 中的 `copyFullResponse` | `/copy` 会复制完整回复，而不显示选择器 | 不读取。`/copy` 会打开选择器。 | **推迟至 jjcn。** | **完整目标。** 根据它跳过选择器。 |
| `~/.claude.json` 中的 `copyOnSelect` | 在全屏渲染和代理视图中，鼠标选择结束时会复制所选内容 | 不读取。最接近的是 `tui.copy_on_select` | **推迟至 jjcn。** | **完整目标。** 读取该设置，优先级高于 `tui.copy_on_select`。 |
| `~/.claude.json` 中的 `externalEditorContext` | 在较新版本中，Ctrl+G 会打开编辑器，并将上一条回复作为 `#` 注释行带入，保存时再将其移除 | 不读取。Ctrl+G 只打开消息本身。 | **推迟至 jjcn。** | **完整目标。** 将上一条回复作为注释放入编辑器，再移除这些注释。 |
| `~/.claude.json` 中的 `prStatusFooterEnabled` | 页脚中显示当前分支未关闭 pull request 的徽章，其下划线表示评审状态 | 不读取。最接近的是 `tui.status_line` 的状态栏项 `pull-request-number` | **推迟至 jjcn。** | **部分目标。** 根据它显示 pull request 及其状态，优先级高于 `tui.status_line`。 |

### 对 Codex 核心的改动

这些功能与 Codex 的模型、沙箱、审批路径、项目信任或由提供方运行的工具相冲突，而 jjcn 计划改变这些方面。第三列和第四列分别说明阻碍所在，以及 Codex 取而代之的做法。

| 功能 | Claude Code | 阻碍所在 | Codex 的替代做法 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- | --- |
| Claude 模型：`prompt` 或 `agent` 钩子的 `model`，子代理或技能的 `model`，`Agent` 工具的 `model`（`sonnet`、`opus`、`haiku`），`inherit`，以及 `model`、`availableModels`、`fallbackModel` 和 `modelOverrides` 设置，`modelPicker`（`/model` 选项列表）、`opusplan`、`[1m]`、`CLAUDE_CODE_SUBAGENT_MODEL`；较新版本还包含 `CLAUDE_CODE_SUBAGENT_MODEL_FORCE`、`CLAUDE_CODE_WORKFLOW_SUBAGENT_MODEL`、`deniedModels`、`availableModelsMatch`、`enforceAvailableModels`，以及 `ANTHROPIC_*` 变量 | 运行指定的模型 | Codex 运行的是其自身提供方的模型，而非 Claude 的模型 | 钩子的 `model` 由 `ccn-config.toml` 中的 `[hooks.models]` 映射，否则忽略。子代理的 `model` 按同样方式映射，否则略去（`inherit` 也一样），从而让该子代理在父代理所用的模型上运行；`Agent` 工具的 `model` 优先处理，按同样方式映射，否则当作 Codex 已知的模型名。技能的 `model` 会被略去，但 `context: fork` 技能除外，此时它像子代理的 `model` 一样由 `[hooks.models]` 映射；这些设置不会被读取 | **保持当前覆盖范围。** 继续为受支持的钩子和代理映射指定模型 | **部分目标。** 将模型别名和覆盖设置扩展到受支持的提供方和代理作用域。Claude 模型的执行取决于提供方是否已配置。对同一名称，如果两处都映射，`modelOverrides` 优先于 `[hooks.models]`；`/model` 会提供选择器中的条目，其模型为提供方所知或由 `[hooks.models]` 映射 |
| 权限模式：`defaultMode`、`--permission-mode`，以及钩子输入中的 `permission_mode`（`default`、`acceptEdits`、`plan`、`auto`、`dontAsk`、`bypassPermissions`）；`disableBypassPermissionsMode`；`disableAutoMode`（也包括 `permissions.disableAutoMode`）；`skipAutoPermissionPrompt` 和 `skipDangerousModePermissionPrompt` 所跳过的提示；子代理的 `permissionMode`；较新版本在未设置模式时会以自动模式启动交互式会话（2.1.283），并新增 `CLAUDE_CODE_AUTO_MODE_SERVER`（2.1.281）和 `CLAUDE_CODE_DISABLE_DANGEROUS_RM_TIMEOUT`（2.1.281）；此外，`acceptEdits` 会在每次 `mv` 前询问（2.1.340） | 由一个模式决定询问什么 | Claude Code 只有一个设置，Codex 却有审批策略和沙箱模式两个设置，而 Claude Code 的任何模式都不等同于这两者的某种组合 | 不应用 `defaultMode`。子代理的 `permissionMode: dontAsk`（插件的子代理除外）会以审批策略 `never` 启动代理，使原本会询问的操作被拒绝；其余模式沿用父代理的策略：`default` 与 Claude Code 相同，`bypassPermissions` 仅在父代理也绕过审批时才成立，因此沿用，`acceptEdits`、`plan` 和 `auto` 则因缺少对应项而沿用（已于 2026-11-21 完成）。钩子收到的模式为 `default`，若 Codex 从不询问则为 `bypassPermissions`。这三个开关不会被读取。与绕过审批前的提示最接近的是 `notice.hide_full_access_warning` | **保持当前覆盖范围。** 继续保留现有的审批和沙箱模式，以及受支持的子代理映射 | **部分目标。** 在 jjcn 的审批和沙箱实现之上，实现与 Claude 兼容的模式选择和切换。Full Access 仍会就 `ask` 规则或钩子所针对的内容发起询问，与 `bypassPermissions` 相同；但它不会询问受保护的文件，而 `bypassPermissions` 会询问（已于 2026-12-01 完成）。跳过开关优先于 `notice.hide_full_access_warning` |
| `additionalDirectories`、`--add-dir`、`/add-dir` | 模型可在这些目录中读取而无需询问；编辑则遵循权限模式 | Codex 读取时本来就不询问，而它允许编辑写入的唯一途径是沙箱的可写根目录，但项目设置随后可能自行将这个根目录开放 | 不应用。请自行将目录添加到 `config.toml` 中的 `[sandbox_workspace_write] writable_roots` | **保持当前覆盖范围。** 会读取 Codex 自身的 `--add-dir` 所添加目录中的指令文件、技能和子代理（见“完全兼容”）；设置中的 `additionalDirectories` 不会开放任何内容 | **完整目标。** 在指令发现、读取策略和允许的写入中纳入 Claude 的 add-dir 根目录 |
| Claude Code 自身那些不属于规则的检查：只读命令列表、对命令的路径检查、分类器及其 `autoMode` 设置（`allow`、`soft_deny`、`environment`、`hard_deny`，较新版本），以及 `useAutoModeDuringPlan`（它允许分类器在计划模式下审查命令）；较新版本增加的检查（针对根目录、主目录或工作文件夹的 `rm`；从 2.1.347 起，在 macOS、Linux 和 WSL 上，针对主目录、整个磁盘或顶层系统文件夹的 `rm` 会被直接拒绝，即使位于脚本中也一样；部分 `cp`、`mv` 和 `docker` 命令，以及超长参数；自动模式会阻止其检查标记出的 MCP 服务器的浏览器和模拟器操作，即使规则允许这些操作（2.1.340），并在其检查无法运行时发起询问而不是拒绝（2.1.337、2.1.339））；对解析器无法拆解的命令发起询问；无论规则如何规定，对 `.git`、`.claude`、shell 配置文件等发起询问；在默认模式和接受编辑模式下，对从本地插件市场文件夹加载的插件的编辑发起询问（2.1.339） | 决定询问什么 | 这一决定属于 Codex 的审批路径，该路径对命令和路径有自己的判断；同一次调用如果有两个判断者，彼此会相互冲突 | 没有规则决定的地方由 Codex 决定，就像它处理自己的工具那样。与分类器最接近的是 `approvals_reviewer = "auto_review"` | **留待 jjcn 处理。** 保留 Codex 的审批和命令检查 | **部分目标。** 为受支持的 shell 和文件系统操作添加匹配的本地解析与策略行为。Claude Code 的分类器设置优先于 `approvals_reviewer` 和 `auto_review.*` |
| 文件夹一经信任即会使用的项目钩子、指令文件、子代理、记忆和设置 | 对文件夹只有一份信任，询问一次后保存在 `~/.claude.json` 的 `projects["<path>"].hasTrustDialogAccepted` 中；较新版本还会在演示模式和后台会话中询问，并在使用另一个尚未受信任的仓库（例如子模块）的工作树之前询问（2.1.341） | Codex 为项目保留一个信任级别，并在此之外为项目的每个钩子单独保留信任，因此克隆下来的仓库无法自行运行命令 | 在标记为不受信任的项目中，项目的指令文件、子代理和记忆会被排除在外。项目的 `env`、对 `.mcp.json` 服务器的批准、`allow` 规则、启用的插件，以及对记忆目录的命名，都需要项目处于受信任状态。项目的钩子（以及仅由项目启用的插件中的钩子）需要等待钩子获得信任（通过 `/hooks` 或 `--dangerously-bypass-hook-trust`）。用户自己的钩子无需该信任即可运行 | **保持当前覆盖范围。** 继续实行项目信任和单个钩子审批 | **部分目标。** 统一受信任的配置来源，同时保留对可执行钩子的显式授权 |
| 使用 Codex 常规搜索的 `WebSearch`：其名称、`allowed_domains` 和 `blocked_domains`，以及匹配它的钩子 | 由 Claude Code 运行的工具 | 托管的 `web_search` 工具由模型提供方在模型响应内部运行，模型以自身格式调用它，而不是把它作为 Codex 能够重命名、传入其他参数或在调用前挂接钩子的函数 | 模型继续使用 Codex 的 `web_search`。`WebSearch` 仅在 Codex 的独立搜索（`web.run`）下提供；对于每次搜索，都可以通过 `config.toml` 中的 `[tools.web_search] filters.allowed_domains` 设置允许的域名 | **保持当前覆盖范围。** 独立搜索使用 Claude 适配器 | **部分目标。** 为提供可控工具的后端暴露一致的搜索参数和事件 |
| `ExitPlanMode`，以及匹配它的钩子 | 一次工具调用会结束计划模式，并请求批准计划 | Codex 的计划模式以最终答案中的计划结束，而不是以工具调用结束 | 只有 `Stop` 能看到计划 | **留待 jjcn 处理。** 保留 Codex 的计划完成流程 | **完整目标。** 添加 ExitPlanMode，并附带计划审批请求和对应的钩子事件 |
| 作为独立操作的 `Glob`、`Grep` 和 `WebFetch` | 不是命令的工具调用 | 这一层自身无法访问文件系统或网络，只有命令才能经过 Codex 的沙箱、网络代理和命令规则 | 它们各自算作本轮中的一条命令（`rg`、`curl`），会显示为一条命令，在会对命令发起询问的审批策略下也会被询问，并要求运行命令的机器上装有相应程序 | **保持当前覆盖范围。** 使用委托的命令实现 | **部分目标。** 在执行器支持等效策略与事件报告的地方，实现原生文件搜索和抓取 |
| 插件的输出样式和渠道，以及配置 Claude Code 界面的文件（`statusLine`、`outputStyle`、spinner 设置等） | 会被使用 | 它们配置的是 Claude Code 自身的程序，而该程序并未运行 | 声明或设置这些内容的插件会被整体禁用，除非它列在 `[claude.plugins] enable` 中（见“使用哪些插件”） | **留待 jjcn 处理。** 保留 Codex 的插件和显示模型 | **部分目标。** 通过 jjcn 的原生集成加载受支持的输出样式、状态行和本地渠道 |
| 插件的保存状态（`CLAUDE_PLUGIN_DATA`），以及在 Codex 中管理这些插件（较新版本新增 `claude plugin init`、`configure`、`details`、`eval`、`test`、`tag`、`prune`、`restore-set-aside`、`install --marketplace`、`--config` 和 `--json`，以及 `validate` 对插件文件所指定命令和服务器的列表（2.1.333）、从 git 地址执行 `/plugin install`（2.1.337），以及会立即在用户作用域安装的 `/plugin install <name>@<marketplace>`（2.1.339）） | 一个数据目录；`/plugin` | 这些插件仍保留为 Claude Code 中的安装，Codex 会从它们的安装路径加载，不会安装它们，也不会为它们向 Claude Code 的目录写入任何内容 | `CLAUDE_PLUGIN_DATA` 是 Codex 自己的目录（`$CODEX_HOME/plugins/data/...`），因此状态不共享；安装、启用和禁用都在 Claude Code 中进行 | **留待 jjcn 处理。** 通过现有路径读取已安装的 Claude 插件 | **部分目标。** 在兼容的本地注册表和显式状态目录之上实现 Claude 插件管理 |
| `sandbox.*` 设置（`enabled`、`excludedCommands`、`allowUnsandboxedCommands`、`autoAllowBashIfSandboxed`、`filesystem.*`、`network.*`；较新版本还包含 `filesystem.disabled`，带 `credentials.preset` 的 `credentials`（2.1.341），`ripgrep`、`allowAppleEvents`、`allowNestedUserNamespaces`、`network.strictAllowlist`、`network.tlsTerminate`、`allowNewRepositories`（macOS，2.1.346），受管理的 `bwrapPath` 和 `socatPath`（Linux），以及 `allowManagedExcludedCommandsOnly`（2.1.345）），以及为沙箱提供输入的权限规则 | 一个在开启前保持关闭的沙箱，由这些设置以及 `Edit`、`Read` 和 `WebFetch` 规则构建；沙箱中的命令只有在启用 `autoAllowBashIfSandboxed` 时才无需批准，该选项自 2.1.324 起默认关闭；在自动模式下，即使启用该选项也仍需要批准（2.1.345）；较新版本会向沙箱中的命令隐藏已保存的 SSH、云服务及类似登录信息，除非 `filesystem.allowRead` 或 `credentials.preset: "none"` 将其开放（2.1.341），并在 Linux 上启动系统自带的 `bwrap` 和 `socat`（2.1.346） | Codex 的沙箱始终存在，并且只由 Codex 的配置决定；项目可写入的文件不得扩大沙箱范围 | 不读取。在 `config.toml` 中设置 `sandbox_mode`、`[sandbox_workspace_write]` 和受管理的网络代理 | **留待 jjcn 处理。** 保留 Codex 的沙箱配置 | **部分目标。** 将可移植的文件系统和网络策略映射到 jjcn 的沙箱。平台特定选项需要相匹配的后端 |
| 较新版本的界面设置：`tui`、`autoScrollEnabled`、`maxProseWidth`、`timeFormat`、`timeZone`、`spellcheck`、`vimInsertModeRemaps`、`emojiCompletionEnabled`、`wheelScrollAccelerationEnabled`、`footerLinksRegexes`、`prUrlTemplate`、`subagentStatusLine`、`axScreenReader`、`~/.claude/themes/` 中的主题、`CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN`、`CLAUDE_CODE_HIDE_CWD`、`CLAUDE_CODE_DISABLE_TERMINAL_TITLE`，以及状态行的新输入 | 配置 Claude Code 的终端界面 | 它们配置的是 Claude Code 自身的程序，而该程序并未运行 | 不读取。最接近的是 `config.toml` 的 `[tui]`（`alternate_screen`、`status_line`、`[tui.keymap]`） | **留待 jjcn 处理。** 保留 Codex 的 TUI 设置 | **部分目标。** 在 jjcn TUI 具备底层能力的地方，支持选定的本地设置、主题和状态行输入 |

## 不计划实现

本程序不会做的事情。

### 与 Codex 核心绑定

这些差异与 Codex 的模型、沙箱、审批路径、项目信任，以及由服务商运行的工具相关。

| 功能 | Claude Code | 阻碍因素 | Codex 的替代做法 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- | --- |
| 凭据与服务商：`apiKeyHelper`、`gcpAuthRefresh`、`forceLoginMethod`、`forceLoginGatewayUrl`、`forceLoginOrgUUID`、`ANTHROPIC_WORKSPACE_ID`、`CLAUDE_CODE_GATEWAY_HINT_HEADERS`、Bedrock、Vertex 和网关变量；受管理的 `allowedProviders`（2.1.285）、`gatewayInternalNetworks`（2.1.268）、`enforceAnthropicSignIn`（2.1.329）；较新版本中还有 `allowedAdminConsoleOrgUUIDs`（2.1.336）、`customHeadersHelper`（2.1.341）和 `inferenceIdpOidc`（2.1.347） | 指定 Claude Code 如何访问 Anthropic 的模型 | 它们属于 Codex 不会对接的服务商 | 不读取。Codex 使用自己的 `model_providers` 和登录机制。最接近的对应项如下：登录相关键对应 `forced_login_method` 和 `forced_chatgpt_workspace_id`，请求头辅助功能则对应服务商的 `http_headers`、`env_http_headers` 和 `auth` 命令 | **不在范围内。** 使用 Codex 的服务商与凭据设置。 | **不在范围内。** 使用 harness 支持的服务商与凭据存储。 |
| 在 Anthropic 侧运行的工具与连接器：定时云任务（`RemoteTrigger`）、Artifacts、claude.ai 的 MCP 连接器、Remote Control 和网页版 Claude Code；较新版本还包括 `Artifact` 和 `SendFeedback` 工具、`claude ultrareview`、Claude 应用网关，以及从 claude.ai 同步的技能与插件（`syncClaudeAiSkills`、`syncClaudeAiPlugins`）；它们的设置包括 `enableArtifact`（旧形式 `disableArtifact`）、`allowAllClaudeAiMcps`、`disableClaudeAiConnectors`、`disableRemoteControl`、`remoteControlAtStartup`、手机推送 `agentPushNotifEnabled` 和 `inputNeededNotifEnabled`、`remote.defaultEnvironmentId`、会话链接 `attribution.sessionUrl`、`feedbackDrafts`，以及用于服务端托管设置的 `forceRemoteSettingsRefresh`；此外还有 CLI 中的计算机使用功能（macOS 14 或更高版本；Pro、Max 或 Ultra 套餐，Team 和 Enterprise 套餐从 2.1.336 起支持） | 通过 claude.ai 登录后使用 | 它们需要 Anthropic 的服务和账号 | 无 | **不在范围内。** 请使用可用的服务商与集成。 | **不在范围内。** Anthropic 的账号和云服务依赖各自的后端。 |
| Anthropic 的提示缓存与价格：`promptCacheTtl`、`subagentPromptCacheTtl`、代理的 `experimental.cacheTtl`、`modelPricing`，以及 `/cost` 和状态栏中的缓存数据 | 较新版本（2.1.243 至 2.1.334；`modelPricing` 接受 5 分钟和 1 小时的缓存写入价格，Haiku 5.5 的长提示价格从 2.1.334 起支持） | 它们涉及 Anthropic 的提示缓存及其价格 | Codex 自身的缓存与用量显示 | **不在范围内。** 使用模型服务商的缓存与用量信息。 | **不在范围内。** 使用当前服务商的缓存控制与定价。 |
| 需要 claude.ai 套餐或在 Anthropic 服务器上运行的功能：顾问（`advisorModel`）、安全分类器标记请求后切换模型（`switchModelsOnFlag`）、预计算压缩（`precomputeCompactionEnabled`）、等待 claude.ai 用量限制结束（`autoContinueAtUsageLimit`，2.1.234）、语音听写（`voice`，旧名 `voiceEnabled`）、Claude in Chrome（`claudeInChromeDefaultEnabled` 位于 `~/.claude.json`，`allowClaudeInChromeWithManagedMcp`，2.1.282）、按 claude.ai Project 划分的用量报告（`attributionProject`、`attributionProjectPolicy`，2.1.305）、会话质量调查（`feedbackSurveyRate`），以及 WebFetch 域名检查（`skipWebFetchPreflight`） | 配合 Anthropic 的 API、claude.ai 套餐或 Claude in Chrome 扩展使用 | 它们需要 Anthropic 的服务、模型或 claude.ai 登录 | 无。`WebFetch` 从不向 Anthropic 发送主机地址，与 `skipWebFetchPreflight: true` 时的行为一致。最接近的对应项如下：预计算压缩用 `features.async_compaction`，语音用 `/voice`，浏览器用 `features.browser_use` | **不在范围内。** | **不在范围内。** Anthropic 的账号和云服务依赖各自的后端。 |

### 不在范围内

以下功能不在本程序范围内。第三列给出本程序中最接近的对应项。

| 功能 | Claude Code | Codex 目前的做法及最接近的对应项 | ccn 状态 | jjcn |
| --- | --- | --- | --- | --- |
| `WebFetch`：预先批准的文档主机 | 无需询问即可抓取 | 从不自行允许请求。最接近的对应项是 `WebFetch(domain:...)` 允许规则，或托管网络代理允许的主机 | **不在范围内。** 继续沿用现有的网络权限策略。 | **不在范围内。** 对文档主机继续沿用现有的网络权限策略。 |
| 除本文档列出的设置键之外的其他设置键 | 生效 | 不读取。最接近的对应项是 `config.toml` 中用途相同的键，前提是 Codex 提供了这样的键 | **不在范围内。** 具体设置键将在各自的行中单独考虑。 | **不在范围内。** 受支持的单项设置将在范围明确后逐项跟踪。 |
| 桌面应用的设置：`disableDesktopLocalSessions`、`sshConfigs`、`sshHostAllowlist`、`sshHostCommands`、`worktree.location`、`desktopMcpServersListScope`、`disableRemotePreviewScripts`、`browserExternalPageTools`、`disableBrowserExternalNavigation`、`disableMobileSimulatorTools`、`desktopSessionCleanupPeriodDays`（2.1.248） | 由 Claude Desktop 读取；CLI 会忽略它们 | 不读取 | **不在范围内。** | **不在范围内。** jjcn 没有桌面应用。 |
| `~/.claude.json` 中的 IDE 集成：`autoConnectIde`、`autoInstallIdeExtension`、`diffTool` | 从外部终端连接正在运行的 VS Code 或 JetBrains IDE，用 `/ide` 安装 Claude Code 扩展，并在 IDE 中显示差异 | 不读取。最接近的对应项是 `/ide` 和 `file_opener` | **不在范围内。** | **不在范围内。** 它们驱动的是 Claude Code 自己的 IDE 扩展。 |
| Windows：`disableWindowsBashCommandSplit`（2.1.319）、`wslInheritsWindowsSettings` | 较长的 `Bash` 命令如何传给 Git Bash；WSL 如何读取 Windows 的托管设置 | 不读取 | **不在范围内。** | **不在范围内。** jjcn 不在 Windows 上运行。 |
| 更新：`autoUpdatesChannel`、`minimumVersion` | Claude Code 自身更新所用的发布通道（`latest`、`stable`），以及更新可安装的最低版本 | 不读取。最接近的对应项是 `check_for_update_on_startup` | **不在范围内。** | **不在范围内。** 它们选择的是 Claude Code 的发布版本，而不是 jjcn 的。 |
