# 替换模型指令中的章节

<p align="right">
    <a href="../prompt-sections.md">English</a> | <strong>中文</strong>
</p>

你可以修改模型指令中的某一节，同时保留其余部分；即使模型的指令发生更新，也仍然可以这样做。

```sh
jjcn debug prompt-sections                  # the sections, by id
mkdir -p ~/.codex/prompt-sections
jjcn debug prompt-sections <ID> > ~/.codex/prompt-sections/<ID>.md
```

编辑该文件，然后启动新会话。再次运行第一条命令，即可查看哪些章节已被替换。

- 一个章节由一个标题及其下方的全部内容构成，子章节也包括在内。文件会替换整个章节，标题也不例外。
- 空文件会删除该章节。
- 第一个标题之前的文本，其 id 为 `intro`。
- 不同模型的章节各不相同。如果某个文件的 id 在当前模型中找不到对应章节，该文件不会生效；要查看另一个模型，加上 `--model <MODEL>` 即可。

恢复后的会话会沿用启动时所用的指令，其[提示缓存](prompt-cache.md)也能因此保留下来。在压缩或切换模型之后，它可能会按会话恢复时的状态加载这些文件。

这些文件适用于所有项目。如果 `config.toml` 中的 `model_instructions_file` 或 `instructions` 将指令整体替换，这些文件就不会生效。
