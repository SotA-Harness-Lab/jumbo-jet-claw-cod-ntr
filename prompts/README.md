# Prompts

Every text the program gives a model is a file here: instructions, tool descriptions, the
messages the harness adds to a conversation, and its own requests to models (compaction,
reviews, hook judges).

The code reads a file with `codex_prompt_texts::text!("<path>")` (`codex-rs/prompt-texts`)
when the program is built, so a change here takes effect at the next build. To change a
section of a model's instructions without a build, see
[Replacing sections](../docs/prompt-sections.md).

## Layout

A text is at `<crate>/<module>/<name>.<ext>`, after the crate (its directory under
`codex-rs/`) and module that read it. The texts of the `codex-rs/prompts` crate are under
`templates/`.

`manifest.toml` lists each text with the source file and item that read it and its origin
(`upstream`, `ccn` or `jjcn`). The scripts below keep it; do not edit it by hand.

## Editing

- A file is built in byte for byte, a final line break or trailing space included
  (`.editorconfig` tells editors to leave both alone).
- Look up the code that reads a file in `manifest.toml` before changing a placeholder:

  | The code fills the text with | Placeholder | Literal brace |
  | --- | --- | --- |
  | `format!` | `{name}` or `{}` | `{{`, `}}` |
  | `codex_utils_template` | `{{ name }}` | `{{{{`, `}}}}` |

- A new text goes here, never into the Rust source.

## Scripts

Run them from the repository's root.

| Command | What it does |
| --- | --- |
| `python3 scripts/prompt_texts/check.py` | Lists files no `text!` reads, `text!` and `include_str!` of missing files, stale manifest entries, and long prose literals left in the Rust source. Exits 1 when it lists any. |
| `python3 scripts/prompt_texts/check.py --record-rest` | Records the literals now listed as reviewed and not prompts (`scripts/prompt_texts/reviewed.tsv`). |
| `python3 scripts/prompt_texts/migrate.py <PLAN_FILE>` | Moves literals from the source into this directory and replaces them with `text!`. |
| `python3 scripts/prompt_texts/merge.py` | During a merge of ccn, carries ccn's changes to the texts into these files. |
| `python3 -m unittest discover -s scripts/prompt_texts` | Tests the scripts. |

Each line of `<PLAN_FILE>` is `<SOURCE_FILE>:<LINE>[#<N>]<TAB><TEXT_PATH>`: the string
literal that starts on that line (the `<N>`-th there, from 1) goes to `prompts/<TEXT_PATH>`.

## Merging ccn

ccn keeps these texts in the Rust source, so a merge conflicts where a text moved here.

```sh
python3 scripts/merge-ccn/merge.py
python3 scripts/prompt_texts/merge.py
python3 scripts/prompt_texts/check.py
```

`merge.py` of `prompt_texts` resolves the Rust files whose only conflict was a moved text
and lists what is left to do by hand. It exits 0 when nothing is left.
