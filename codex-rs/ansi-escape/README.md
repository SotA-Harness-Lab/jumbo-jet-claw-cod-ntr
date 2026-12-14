# codex-ansi-escape

Turns text with ANSI escape codes into ratatui text, with
<https://crates.io/crates/ansi-to-tui>:

```rust
pub fn ansi_escape_line(s: &str) -> Line<'static>
pub fn ansi_escape(s: &str) -> Text<'static>
```

- `ansi_escape` logs the error and panics when the text cannot be parsed, so
  callers handle no `Result`.
- `ansi_escape_line` replaces each tab with four spaces and returns the first
  line, with a logged warning when there are more.
