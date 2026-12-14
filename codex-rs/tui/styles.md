# Headers, primary, and secondary text

- **Headers:** Use `bold`. For markdown with various header levels, leave in the `#` signs.
- **Primary text:** Default.
- **Secondary text:** Use `style::secondary_text_style()` for shared footer descriptions and
  status lines. It picks a readable muted foreground when the terminal palette is known and
  clears inherited dim and bold. Other secondary surfaces may still use `dim`.
- **Keyboard hints:** Use the `key_hint` span helpers: the whole label is bold, with its `+`,
  `/` and chord separators, and the description is secondary text.
  - Build a hint from the binding's display label and the action, such as `esc close` from the
    Escape binding and `close`. Don't type `Esc` or choose a key color in a view or mockup.
  - The `?` shortcut reference shows keys in the accent color, without bold.
  - Separate composer footer actions with `·`.

# Foreground colors

- **Default:** Most of the time, just use the default foreground color. `reset` can help get it back.
- **Active controls and input emphasis:** Use `style::accent_style()` or
  `style::accent_color_on(background)` for text on a painted surface.
- **Semantic statuses:** Use `style::status_style(StatusTone)`; terminal-owned ANSI
  colors remain the fallback for limited palettes.
- **Success and additions:** Use ANSI `green`.
- **Errors, failures and deletions:** Use ANSI `red`.
- **Codex:** Use ANSI `magenta`.

# Avoid

- Avoid unchecked custom foreground colors. Use `style::readable_color_on(color, background)`
  for theme-derived text.
  - Pass the background actually painted behind the text; `None` means the terminal background.
  - The contrast check includes color reduction. When the background is unknown, supported
    theme colors are kept, not guessed.
  - Generic code renderers keep configured syntax foregrounds; diff rendering resolves them
    against its add and delete fills.
- Avoid ANSI `black` and `white` as foreground colors: the terminal's default color does better
  (use `reset` to get it). The exception is text over a manually colored background.
- Avoid ANSI `blue` and `yellow`, which this guide doesn't use. Prefer a foreground color mentioned above.

(`clippy.toml` has rules that catch some of this: `Color::Rgb`, `Color::Indexed`, and
`Stylize::white`, `black` and `yellow`.)

# Menu descriptions

- Prefer concise built-in option descriptions and disabled-option explanations without trailing
  periods.
- When a description needs multiple sentences, keep normal punctuation, including the final period.
  Do not combine sentences at the expense of clarity.
- Preserve externally supplied descriptions as written.
