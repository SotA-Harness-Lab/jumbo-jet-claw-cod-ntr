# codex-mermaid

Renders a bounded subset of Mermaid as Unicode text. It performs no I/O, and
`unicode-width` is its only dependency.

- `render(source, max_width)` returns the diagram as a `String`.
- `render_spans(source, max_width)` returns the same layout as lines of `Span`s
  with the role `Node`, `Edge` or `Text`, for the caller to style. The crate
  never emits ANSI escapes.

Both return a `RenderError` (`Unsupported`, `Limit` or `TooWide`) and never a
partial diagram: keep the source to show instead.

From `codex-rs`, preview a file at a width (default 120):

```sh
cargo run -p codex-mermaid --example render -- <WIDTH> < <FILE>
```

Run the tests with `just test -p codex-mermaid --lib`.

## Supported subsets

| Family                            | Supported syntax                                                                                                                                                                                                                                                                                                                                                                                                                     |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `flowchart`, `graph`              | TD/TB (default), BT, LR, RL; rectangle `[label]`, decision `{label}`, and stadium `([label])` nodes; solid `-->`/`---`/`<-->` and dashed `-.->`/`-.-`/`<-.->` edges; pipe labels and spaced directed infix labels (`-- text -->`, `-. text .->`); `&` fan-out/fan-in, chains, branches, merges, loops; flat named `subgraph title` or `subgraph ID[title]` blocks closed by `end`, including edges between nodes in different groups |
| `sequenceDiagram`                 | Implicit participants, `participant`/`actor`, aliases, `->`, `->>`, `-->`, `-->>`, `-x`, `--x`, self-messages, `Note over A[,B]`, nested `loop`/`alt`/`opt`/`critical`/`break`, one labeled `else` per `alt`                                                                                                                                                                                                                         |
| `stateDiagram-v2`, `stateDiagram` | Flat states, `state "label" as ID`, descriptions, directed transitions with optional labels, initial/final `[*]`, direction declarations                                                                                                                                                                                                                                                                                             |
| `classDiagram`                    | `class ID`, multiline member bodies, `ID : member`, solid/dashed links, association, inheritance, composition, aggregation, dependency, realization, quoted endpoint cardinalities, relationship labels, direction declarations                                                                                                                                                                                                      |
| `erDiagram`                       | Entities, multiline attribute bodies, `type name [PK, FK, UK] ["comment"]`, all four endpoint cardinalities, identifying/non-identifying relationships, relationship labels, direction declarations                                                                                                                                                                                                                                  |

- Identifiers are an ASCII letter followed by letters, digits or underscores.
  ER attribute types and names follow the same grammar.
- Text may be any Unicode, CJK included.
- Full-line `%%` comments and semicolon-separated statements work outside
  flowchart labels, quoted tokens and class bodies.
- In a sequence diagram, quotes are literal text.
- A member or attribute body takes one statement each for the opening brace,
  every member and the closing brace (`class Order {`, the member lines, `}`).
  A semicolon inside a class member is text.
- Flowchart node and edge labels may be double-quoted, which protects
  brackets, pipes and semicolons. They take `<br>`, `<br/>` and `<br />` as line
  breaks, and literal ampersands.
- Flowcharts accept single-node `style` statements such as
  `style A fill:#10a37f,color:#fff`. The renderer ignores `fill`, `stroke` and
  `color` with 3-, 4-, 6- or 8-digit hex values and uses the terminal theme. A
  style counts as a reference to its target node and must be the last statement
  on its line.

Everything else returns `Unsupported`: compound states, nested flowchart
subgraphs, edges to subgraph IDs, subgraph-local directions, other shapes,
sequence activation and parallel fragments, other styling, front matter, directives,
other HTML, entity escapes, combining and zero-width characters, and ligatures
with non-additive widths.

## Notation

| Diagram | Drawn as |
| --- | --- |
| Flowchart | Nodes in the order they are declared or first referenced. A decision is `◇` inside a box, a stadium a box with rounded corners. |
| Edges | Each has its own lane and endpoints; `╪` marks a crossing, and routes never join. |
| Class links | An arrow into the referenced class; `◁`/`△` inheritance and realization, `◆` composition, `◇` aggregation. |
| Cardinalities | In parentheses beside the class or entity; in ER diagrams `1`, `0..1`, `1..many` or `0..many`. |
| ER links | Solid is identifying, dashed non-identifying. |
| Sequence messages | In order. `->>`/`-->>` end in `▶`/`◀`, `->`/`-->` have no arrowhead, `-x`/`--x` end in a cross; `┼` is a lifeline a message passes over. |
| Sequence fragments and notes | Nested frames with branch labels; a note spans the participants it names. |
| States | `● initial` and `◎ final` are nodes of their own. |

Class members and ER keys and comments appear as written. A horizontal layout
keeps a text gutter at every endpoint, so a connected graph gets wide.

## Limits

| What | Limit |
| --- | --- |
| Source | 16 KiB |
| Graph nodes | 16 |
| Graph edges, after `&` groups are expanded | 24 |
| Node references in one `&` group | 24 |
| Members per node | 16 |
| Sequence participants | 8 |
| Sequence events, fragment boundaries included | 64 |
| Nested sequence fragments | 4 levels |
| Label line | 40 display cells |
| Identifier | 40 ASCII bytes |
| Rendered canvas | 65,536 cells, whatever `max_width` is |
