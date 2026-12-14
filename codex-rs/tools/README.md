# codex-tools

`codex-tools` holds the models and helpers for building, adapting, and
executing model-visible tools that do not depend on `codex-core`:

- tool models such as `ToolSpec`, `ToolDefinition`, `LoadableToolSpec`,
  `ResponsesApiNamespace`, and `ResponsesApiNamespaceTool`
- discovery models used while assembling tool sets, including the
  discoverable-tool models and the request-plugin-install helpers
- adapters: schema sanitization, MCP and dynamic-tool conversion into Responses
  API shapes, code-mode augmentation, and image-detail normalization
- executable-tool contracts such as `ToolExecutor`, `ToolCall`, and
  `ToolOutput`

## What belongs here

Tool machinery that several crates share and that needs no runtime state from
`codex-core`. These stay out:

- orchestration, `Session`, `TurnContext`, the approval flow, and runtime
  execution, which stay in `codex-core`
- executable tools written by extensions, which belong in
  `codex-extension-api`
- unrelated helper code

## Crate conventions

- `src/lib.rs` is exports-only.
- Business logic lives in named module files such as `foo.rs`.
- Unit tests for `foo.rs` live in a sibling `foo_tests.rs`, wired from
  `foo.rs` with:

```rust
#[cfg(test)]
#[path = "foo_tests.rs"]
mod tests;
```
