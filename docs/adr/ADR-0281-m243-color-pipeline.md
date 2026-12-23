# ADR-0281: M243 color glyph pipeline — RGBA ink, software stamp, wgpu leg labelled

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M243 (the blocked half)
- **Supersedes in part:** `ADR-0280` (the shaping half stands; the color half is no longer blocked)
- **Companion record:** `docs/production/color-emoji.md`
- **Companion suite:** `crates/alacer-testing/tests/m243_exit_criteria.rs`

## Context

ADR-0280 recorded the gap: shaping resolves emoji fonts and glyph ids, but
`GlyphBitmap` carried only an 8-bit coverage mask and the rasterizer only
called `Scaler::scale_outline`. COLR (layered color outlines) and CBDT/sbix
(embedded color bitmaps) glyphs have no single outline, so they painted no
ink. The recon named the migration: an RGBA payload, swash's color sources,
the cache key, and the paint primitive.

## Decision

- **The ink is typed.** `GlyphBitmap` carries `GlyphInk`, either
  `Coverage(Arc<[u8]>)` (one byte per pixel) or `Color(Arc<[u8]>)` (straight,
  non-premultiplied RGBA8, four bytes per pixel). Straight RGBA is what
  swash's color compositor and its PNG strikes emit; premultiplication is
  the consumer's job at stamp time.
- **Color is tried before the outline.** `GlyphRasterizer::render` offers
  `Source::ColorOutline(0)` then `Source::ColorBitmap(StrikeWith::BestFit)`
  through swash's `Render` builder when the font advertises color tables,
  and falls back to the existing `scale_outline` + zeno path otherwise. A
  font with color tables but a plain glyph for the id still takes the
  outline path.
- **No swash feature change.** The color machinery lives behind swash's
  `render` feature, which is part of its default feature set; the workspace
  takes swash with defaults. The workspace `Cargo.toml` now says so in a
  comment, so a future `default-features = false` cannot silently drop it.
- **The cache key is unchanged.** Font, glyph id and size bits already
  determine whether a glyph is color or coverage; the cache stores the whole
  `GlyphBitmap` (its `Arc`s clone cheaply), never a coverage-only tuple.
- **Placement is normalized.** swash reports the color image's top edge
  upward from the baseline and writes rows top-down, so `GlyphBitmap.top` is
  its negation and there is no row flip (the outline path keeps its own flip,
  which the upright-baseline test pins).
- **The software stamp owns the color.** `stamp_glyph` branches on the ink:
  coverage is still tinted by the text color, while a color glyph
  premultiplies its own pixels and ignores the text color's RGB. The text
  color's alpha is kept as the run's opacity, so a faded run still fades.
- **The wgpu leg is labelled, not faked.** The GPU glyph atlas is a
  single-channel `R8Unorm` coverage plane. It refuses a color glyph by name
  (the same honest skip as an oversized raster), so a color emoji paints
  nothing on that backend. A GPU color atlas (RGBA format, its own packing
  and shader binding) is a separate decision with its own hardware evidence.

## Consequences

- Color emoji paint in color on the software backend, on any host whose
  emoji font exposes COLR or CBDT/sbix strikes.
- The wgpu backend remains monochrome: the gap is visible in the record and
  in the source, never silently faked.
- `GlyphInk` is the one new public type; every producer and consumer of
  `GlyphBitmap` now states which ink it means.
