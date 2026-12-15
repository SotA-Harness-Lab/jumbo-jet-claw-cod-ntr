# argument-comment-lint

Isolated [Dylint](https://github.com/trailofbits/dylint) library for enforcing
Rust argument comments in the exact `/*param*/` shape, in calls to the
workspace's own crates.

Where a call would read like `foo(false)` or `bar(None)`, consider an enum, a
named helper or a newtype first. Use an argument comment when the smaller
change fits better.

It provides two lints:

- `argument_comment_mismatch` (`warn` by default): validates that a present
  `/*param*/` comment matches the resolved callee parameter name.
- `uncommented_anonymous_literal_argument` (`allow` by default): flags
  `None`, `true`, `false` and numeric literals passed without a preceding
  `/*param*/` comment.

String and char literals are exempt. So is a method's only argument when the
method's name matches the parameter's, as in `.enabled(false)` for
`fn enabled(self, enabled: bool)`; a comment written there is still checked.

## Behavior

Given:

```rust
fn create_openai_url(base_url: Option<String>, retry_count: usize) -> String {
    let _ = (base_url, retry_count);
    String::new()
}
```

This is accepted:

```rust
create_openai_url(/*base_url*/ None, /*retry_count*/ 3);
```

This is warned on by `argument_comment_mismatch`:

```rust
create_openai_url(/*api_base*/ None, 3);
```

This is only warned on when `uncommented_anonymous_literal_argument` is enabled:

```rust
create_openai_url(None, 3);
```

## Run the lint

Install the pinned nightly toolchain, `cargo-dylint` and `dylint-link` once:

```bash
rustup toolchain install nightly-2026-08-20 \
  --component llvm-tools-preview \
  --component rustc-dev \
  --component rust-src
rustup run nightly-2026-08-20 cargo install --locked \
  cargo-dylint@6.3.0 dylint-link@6.3.0
```

Then, from the repository's root, lint all of `codex-rs` or one package:

```bash
just argument-comment-lint
just argument-comment-lint -p codex-core
```

This runs `run.py`, which builds the lint from this directory's source. It
passes its arguments to `cargo dylint` and adds these unless the arguments
already set them:

| Added | Unless the arguments have |
| --- | --- |
| `--manifest-path codex-rs/Cargo.toml` | `--manifest-path` |
| `--workspace` | `-p`, `--package`, `--workspace` or `--manifest-path` |
| `--no-deps` | `--no-deps` |
| `--all-targets`, after `--` | `--fix`, or a target selection after `--` such as `-- --lib` or `-- --tests` |
| `--all` | `--lib` or `--lib-path` with a value |

It also adds `-D argument-comment-mismatch` and
`-D uncommented-anonymous-literal-argument` to `DYLINT_RUSTFLAGS`, so both lints
are errors, and sets `CARGO_INCREMENTAL=0` when it is unset.

## Change the lint

Run the lint crate's tests and the wrapper's:

```bash
cd tools/argument-comment-lint
cargo test
python3 -m unittest test_wrapper_common
```
