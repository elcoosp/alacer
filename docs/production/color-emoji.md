# Color emoji and complex scripts (M243, ADR-0280)

## Complex scripts: done and tested

- **Arabic joining**: the same letter shapes to a different glyph id in its
  joined form than isolated (contextual shaping through parley).
- **Indic clusters**: `क्षि` reorders and decomposes into several glyphs.
- **Emoji ZWJ sequences**: the family sequence stays one shaped run in a
  covering font.
- **Bidi**: M239 resolves levels and reorders; the mixed paragraph snapshot
  is green.

## Color emoji: blocked on the RGBA glyph pipeline

What the stack does today: shaping resolves the emoji font (M241) and the
runs carry real glyph ids, but the rasterizer draws **outlines only**
(`Scaler::scale_outline` in `crates/alacer-text/src/raster.rs`). COLR
(layered color outlines) and CBDT/sbix (embedded bitmaps) glyphs have no
outline, so they paint no ink - the emoji is chosen, shaped and invisible.

The exact migration this needs (recorded, not started):

1. `GlyphBitmap` carries RGBA (or a `Color(Vec<u8>)` variant beside the
   coverage mask) instead of a single-channel coverage buffer.
2. `raster.rs` reads swash's `Scaler::scale` result: `Render::ColorOutline`
   (composite each COLR layer's coverage in its own color) and
   `Render::ColorBitmap` (blit the bitmap's pixels with its placement).
3. The glyph cache keys the color variant (and its size in bytes).
4. The scene's glyph primitive (or a new image primitive) carries the color
   pixels to the paint path - the text stack hands the renderer a colored
   bitmap, not a mask.

Status: **blocked**, `[H]`-free but capacity-bound - it is a cross-crate type
migration (text -> render -> platform), not a missing external resource.
**UNVERIFIED** until it lands.

## What is honest today

An app that needs color emoji should treat it as a known limit: the emoji
shapes, is announced by the AT with its name, and paints no ink. Monochrome
symbols (arrows, checkmarks) render normally.
