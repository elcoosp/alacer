# Color emoji and complex scripts (M243, ADR-0280/ADR-0281)

## Complex scripts: done and tested

- **Arabic joining**: the same letter shapes to a different glyph id in its
  joined form than isolated (contextual shaping through parley).
- **Indic clusters**: `क्षि` reorders and decomposes into several glyphs.
- **Emoji ZWJ sequences**: the family sequence stays one shaped run in a
  covering font.
- **Bidi**: M239 resolves levels and reorders; the mixed paragraph snapshot
  is green.

## Color emoji: the software leg landed

The glyph pipeline now carries color ink (ADR-0281):

- `GlyphBitmap` carries `GlyphInk`: either 8-bit `Coverage` or straight
  (non-premultiplied) `Color` RGBA8.
- The rasterizer tries `Source::ColorOutline(0)` (COLR layered outlines) and
  `Source::ColorBitmap(StrikeWith::BestFit)` (CBDT/sbix strikes) before the
  ordinary outline, through swash's `Render` builder. swash's `render`
  feature is part of its default feature set, which the workspace takes.
- The software backend stamps a color glyph's own premultiplied pixels and
  does not tint them with the text color; the text color's alpha remains the
  run's opacity.
- The cache stores the whole bitmap under the existing font/glyph/size key:
  the font already decides whether a glyph is color.

A test emoji with a color font on the host proves the real path end to end
(the suite skips only when no emoji font is installed, the same honest skip
the script tests use).

## The wgpu leg: labelled, not wired

The GPU glyph atlas is a single-channel `R8Unorm` coverage plane. It refuses
a color glyph by name, so a color emoji paints nothing there (the same
honest skip as an oversized raster). An RGBA atlas, its packing, and its
shader binding are a separate decision with hardware evidence - **UNVERIFIED**
on the GPU leg until then.

## What is honest today

- The software backend paints color emoji in color.
- The wgpu backend paints no ink for them: they shape, are announced by the
  AT with their name, and stay invisible on the GPU path.
- Monochrome symbols (arrows, checkmarks) render normally on both backends.
