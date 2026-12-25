# UI Tree renderer review

## Fixture format

Each [fixture][fixtures] is a Markdown file, found by the Rust test and named
by its filename (lowercase letters and digits, joined by hyphens).

| Section | Content |
| --- | --- |
| `# Input` | Fenced JSON: the tree all variants share. |
| `# Render(width,height) @ <blake3>` | Fenced text: the expected terminal output. Add `name` before `@` for a further variant. |
| `## Input` under a render | Optional fenced JSON that replaces the shared input for that variant. |
| `## Styles` under a render | Optional fenced JSON: styled spans as `at: [column, row]` and the exact `text` there, with optional `fg`, `bg`, `modifiers` and `href`. |

- In the expected output, leading spaces and blank lines between rows count.
  Trailing spaces and blank rows at the bottom may be left out, except inside a
  styled span, whose `text` sets its width.
- The digest covers the generated preview's dimensions and decoded RGB pixels.
- For a new variant, write a digest of 64 zeroes and an empty text fence, then
  regenerate.

## Regenerate

After changing an input, a viewport or the renderer, write the expected text,
styles and digests from the actual terminal cells. It needs `uv`:

```sh
UI_TREE_REGENERATE=1 just test -p codex-tui --lib ui_tree::visual_fixture_tests::render_fixtures
```

Review the diff, then run the same test without the variable. Only `1`
regenerates; unset or `0` compares, and any other value fails before rendering.
Regeneration writes nothing unless glyph widths, viewport translation and
containment check out.

Both modes paint with a fixed dark truecolor palette, and check for every
variant that measuring then rendering, resizing away and back, and rendering at
a nonzero viewport origin give the same cells.

## Review report

From the repository root, run the fixtures and write an HTML report (needs
`uv`, `just` and Git):

```sh
python3 codex-rs/tui/tools/ui_tree/ui_tree_review.py <REPORT_HTML>
```

The report embeds the preview PNGs and lists changed variants first. The
command fails on a cell or digest mismatch, and on a missing, duplicate or
unexpected capture; a failed test still reports the other variants.

## React comparison

Every variant is also compared with a pinned React render. The fixture test
exports the painted cells and runs `tools/ui_tree/fixture_layout.py` on them
with Python 3 (standard library only, no browser).

| File in the fixture directory | Pins |
| --- | --- |
| `web-parity.json` | Browser profile, viewport, tree, measured glyphs and preview identity of each variant. |
| `fixture-layout/cell-assertions.json` | The rules executed for each case and path. |
| `fixture-layout/cell-exceptions.json` | Both sides of each known difference, and the limits of the evidence. |

Regeneration never rewrites these three files. A new, changed or resolved
difference, a lost or gained check, a mismatched input or a missing capture
fails the comparison and needs review.

The comparison covers visible text in screen order, line membership and starts,
comparable cell positions, whitespace, emphasis and link destinations. It
cannot tell which child painted a cell; uncertain clipping and glyph advances
that are not whole cells are reported as limits.

## Font

The rasterizer uses the [GNU Unifont 16.0.04 bitmaps][source]. The
[font directory][font] holds the upstream README and the SIL Open Font License
1.1 with its copyright notice.

[fixtures]: ../../tests/fixtures/ui_tree
[font]: ../../tools/ui_tree/vendor/unifont
[source]: https://unifoundry.com/pub/unifont/unifont-16.0.04/font-builds/unifont-16.0.04.hex.gz

### Row allocation evidence

The test build records each row child's start and width during final placement.
The same layout paints the captured cells. The verifier matches children by
authored path and compares the start relative to the parent content box and
the width against Chromium. A fractional browser coordinate permits either
adjacent cell. An integral coordinate must match exactly.

An allocation does not establish which child painted a glyph. The separate
ownership limitation still applies. When preparation drops or combines
children, the trace skips ambiguous paths. Removing a previously measured
slot loses its two assertions and fails verification.
