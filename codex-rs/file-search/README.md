# codex-file-search

Fuzzy search for file names under a directory. It walks the directory with <https://crates.io/crates/ignore> (as `ripgrep` does, honoring `.gitignore`) and matches `<PATTERN>` with <https://crates.io/crates/nucleo>.

```sh
cargo run -p codex-file-search -- <PATTERN>
```

| Option | Meaning |
| --- | --- |
| `-C`, `--cwd <DIR>` | Directory to search (default: the current one). |
| `-l`, `--limit <N>` | Maximum number of results (default 64). |
| `-e`, `--exclude <PATTERN>` | Exclude pattern; repeat for several. |
| `--threads <N>` | Worker threads (default 2). |
| `--json` | Print each result as a JSON object on its own line. |
| `--compute-indices` | Include the matched character indices: in the JSON, or as bold characters on a terminal. |
