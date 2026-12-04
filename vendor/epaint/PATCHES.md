# Local bidirectional text layout and one glyph per character

Status: **local feature patch for G1b (right-to-left and Indic UI languages)**. egui 0.36 shapes
text with harfrust but lays every run out left to right and guesses each run's
direction. Mixed Arabic, Latin and digits came out in the wrong order, and wrapped
right-to-left paragraphs put their last words on the first row. This patch adds the
Unicode Bidirectional Algorithm (UAX #9) to the text layout. It is not an upstream fix.

## Provenance

- Crate: `epaint` 0.36.2, copied from the local crates.io registry source.
- Upstream commit: `49682f8baa058bf49e011035cfbd6e825f88a5ef` (`crates/epaint`), as
  recorded in the retained `.cargo_vcs_info.json`.
- Original crates.io archive checksum from the workspace lockfile:
  `a0ec0308dc23130fc1a7d4623a8534c2ed069c6dc84e258ee4f3de99615aa1a3`.
- License files, Cargo metadata and all unrelated source files are retained unchanged.
  The global Cargo registry source is not modified.

## Local changes

- `Cargo.toml`: depends on `unicode-bidi` 0.3.18 (already in the lockfile through
  cosmic-text; MIT/Apache-2.0).
- `src/text/bidi.rs` (new): bidi analysis of a layout job's text (`BidiText`), with
  private-use characters (icon fonts) classified as neutral so icons follow the
  direction of their label; per-glyph data (`GlyphBidi`: level, cluster membership,
  offset from the cluster's pen position); row reordering (`reorder_row`, rules L1 and
  L2) that moves whole shaping clusters to their visual positions.
- `src/text/mod.rs`: includes the module.
- `src/text/text_layout_types.rs`: `Glyph` gets the crate-private `bidi` field
  (skipped by serde). `Row::char_at` and `Row::x_offset` handle rows whose glyphs are
  not sorted by x: a right-to-left character starts at its right edge, and hit testing
  picks the glyph under the pointer.
- `src/text/text_layout.rs`:
  - `layout` analyzes the text once. Text without right-to-left characters (classes
    R, AL, AN or right-to-left embeddings/overrides/isolates) skips everything below, so
    left-to-right layout is unchanged.
  - Runs are split by bidi level as well as by font face and shaped with an explicit
    direction (the script is still guessed). harfrust returns right-to-left runs in
    visual order; their clusters are laid out in logical order, each cluster keeping its
    internal glyph order and offsets.
  - Line breaking still works on logical order with logical widths. Afterwards every
    row is reordered; the overflow character of elided text takes the paragraph level.
  - Horizontal alignment uses the row's glyph extent instead of first/last glyph and
    does not justify bidi rows. Backgrounds, underlines and strikethroughs walk the
    glyphs in visual order.

- One glyph per character (all scripts): upstream turns a cluster that the font shapes
  into more glyphs than characters into extra glyph slots, which shifts every later
  cursor position. Nirmala UI does this for Devanagari (for example "शि" inside
  "निर्देशित") and for split Bengali and Tamil vowel signs. `one_glyph_per_character`
  keeps one `Glyph` per character and attaches the surplus glyphs (up to two per
  slot; `Glyph::attached`, crate-private) to the last glyph of their cluster. They
  are tessellated right after their host, so a selection's recolored vertex range
  includes them. Every slot also gets its own character instead of the cluster's
  first one.

Glyphs stay in logical order inside a row, so `glyphs.len() == char count` and all
cursor and selection code keeps its indices.

## Limits

- Paragraph direction comes from the first strong character (rule P2/P3). The UI's
  translation layer adds a RIGHT-TO-LEFT MARK where a right-to-left message starts with
  a Latin word.
- Arrow keys in a text field move in logical order. egui paints a selection as one
  rectangle per row from the start cursor's x to the end cursor's x: correct inside one
  right-to-left row, but on the first and last row of a multi-row right-to-left
  selection it covers the wrong side, and in a row that mixes directions it spans the
  visual range between both ends.
- A right-to-left run that falls back to several fonts lays those font runs out in
  logical order.
- Glyph positions of reordered clusters are snapped to whole pixels; sub-pixel
  rasterization keeps the offset of the logical position.
- A cluster with more than two surplus glyphs per character keeps the rest as glyph
  slots of their own (upstream behavior); no such case is known in the shipped UI
  text.

## Tests

The crate's own tests are not part of the workspace. The behavior is covered through
egui with real UI fonts in `crates/ct-app/src/fonts/tests/bidi.rs`.

## Updating egui

When moving to a newer egui, check whether upstream added bidi support. Otherwise copy
the new `epaint` source and re-apply the changes listed above.
