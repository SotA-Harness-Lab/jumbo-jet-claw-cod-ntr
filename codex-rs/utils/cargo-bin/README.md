# codex-utils-cargo-bin

Helpers that let tests find the binaries Cargo built for them and the fixtures
in the source tree.

| Helper | Returns |
| --- | --- |
| `cargo_bin(name)` | The absolute path in `CARGO_BIN_EXE_<name>`; without that variable, what `assert_cmd` finds. |
| `find_resource!(path)` | `path` under the calling crate's `CARGO_MANIFEST_DIR`. |
| `resolve_cargo_runfile(path)` | `path` under this crate's `CARGO_MANIFEST_DIR`. |
| `repo_root()` | The repository's root, from `repo_root.marker`. |

`cargo_bin` returns an error when the path it resolved does not exist.
