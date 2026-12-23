# ADR-0280: M243 scope — complex scripts proven, color emoji blocked on the RGBA pipeline

- **Status:** Accepted (2026-12-23) - the shaping half; the color half landed in ADR-0281
- **Implements:** `docs/roadmap-production.md` §5, row M243
- **Companion record:** `docs/production/color-emoji.md`
- **Companion suite:** `crates/alacer-testing/tests/m243_exit_criteria.rs`

## Context

The row asks two things: color emoji (COLR/CBDT through swash) and complex
scripts (Arabic shaping, Indic clusters). The second is a verification of
what parley already shapes; the first is a type migration: the glyph bitmap
is single-channel coverage, and a color glyph has no outline at all.

## Decision

- The complex-script half is tested: Arabic contextual glyph ids, the Indic
  cluster's reordering, the ZWJ run, the bidi reorder (M239).
- The color-emoji half is **blocked**, with the exact migration listed: an
  RGBA glyph bitmap, swash's `scale` color variants, the cache key, and the
  paint primitive that carries color pixels. The suite asserts the record
  matches the code (the outline path is still the only ink).
- No emoji is faked as painted: the record says it shapes, is announced, and
  paints no ink today.

## Consequences

- The honest status is visible in the docs and the ratchet (`blocked`).
- The migration is specified enough that the next session can execute it
  without re-diagnosis.
- Complex scripts are pinned, so a shaping regression fails a test.

## Migration recon (2026-12-23)

Read from the adopted stack, so the next session starts with facts:

- swash names the glyph sources explicitly: `Source::Outline` (today),
  `Source::ColorOutline(PaletteIndex)` (COLR layers) and
  `Source::ColorBitmap(StrikeWith)` (CBDT/sbix) - selected on the
  `Scaler` builder, with the color render machinery behind swash's
  `render` feature (the workspace depends on swash with default features:
  the feature decision is part of the migration).
- The software paint path is `stamp_glyph` in
  `crates/alacer-render/src/software.rs`: it multiplies the coverage by the
  text color. A color glyph must bypass that multiplication and stamp its
  own premultiplied RGBA.
- `GlyphBitmap` (`crates/alacer-core/src/scene.rs`) is
  `{left, top, width, height, coverage}`: the RGBA payload is the type change.
- The wgpu present path uploads coverage into a single-channel atlas, so the
  color leg is software-first (the wgpu leg follows the atlas format work,
  and is labelled separately).
