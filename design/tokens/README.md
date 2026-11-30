# Design tokens

`tokens.json` is the list of colors, type sizes, widths, spacing, and motion times the clients
share. It is data, one token to a line, so a SwiftUI app can read it and so a change to one
shows in a diff.

The Linux window keeps its values as Rust constants, because they are used in hot code. A test in
`crates/ambient-desktop` (`design_tokens_match_the_window`) reads this file and fails if a
constant and its token differ. Change both, or the test says which one is out.

This is a check, not a generator. `docs/STACK.md` says the tokens will generate Rust, Swift, and
Kotlin. That is not built. Until it is, a new platform reads the JSON directly, and a change here
needs the same change in the Rust constants.

The accents are a light and a dark color for each of eight hues. They keep the lightness and chroma of the blue pair and turn only the hue (see `accent.rs`), so a new accent is a hue and nothing else.

Not here yet: the colors of the marks in a note (code, strike, done, the gold of a highlight),
the sizes of the small controls, and the icon set. Those are in `crates/ambient-desktop`.
