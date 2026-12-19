# Replacing sections of the model's instructions

<p align="right">
    <strong>English</strong> | <a href="./zh_CN/prompt-sections.md">中文</a>
</p>

Change one part of the instructions a model gets and keep the rest, also when the model's
instructions are updated.

```sh
jjcn debug prompt-sections                  # the sections, by id
mkdir -p ~/.codex/prompt-sections
jjcn debug prompt-sections <ID> > ~/.codex/prompt-sections/<ID>.md
```

Edit the file, then start a new session. Run the first command again to see which sections are
replaced.

- A section is a heading and everything below it, subsections included. The file replaces all of
  it, the heading too.
- An empty file removes the section.
- The text before the first heading has the id `intro`.
- Models have different sections. A file whose id the current model lacks has no effect; add
  `--model <MODEL>` to look at another model.

A resumed session keeps the instructions it started with, which keeps its
[prompt cache](./prompt-cache.md). After a compaction or a change of model it may take up the
files as they are when it was resumed.

The files apply to every project. They have no effect where `model_instructions_file` or
`instructions` in `config.toml` replaces the instructions whole.
