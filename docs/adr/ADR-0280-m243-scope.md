# ADR-0280: M243 scope — complex scripts proven, color emoji blocked on the RGBA pipeline

- **Status:** Accepted (2026-12-23) - the shaping half; the color half blocked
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
