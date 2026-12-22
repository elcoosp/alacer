# ADR-0256: M206 scope — fractional scaling snaps to the pixel grid

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M206
- **Depends on:** ADR-0225 (M205: `ScaleFactor`, logical/physical split), ADR-0173 (M169 geometry guards)
- **Companion suite:** `crates/alacer-testing/tests/m206_exit_criteria.rs`

## Context

M205 gave the boundary one currency: the scene and its damage are logical,
and the platform multiplies them by the window's `ScaleFactor` on the way to
the physical present target. The multiplication was exact. At `1.0` and at an
integer factor that is the right answer; at a fractional factor it is not.

A fractional factor maps a whole logical edge onto a non-integer physical
coordinate. Two rects that share that logical edge still map to the same
exact coordinate, but each is rasterized independently: the anti-aliased
coverage of the pair can leave a seam (both sides under-cover the boundary
column) or double-blend it, and a glyph origin lands on a half pixel, so its
coverage smears across two columns. The damage had the mirror problem: a
logical region scaled exactly can end mid-pixel, and the renderer's outward
snap then decided the boundary per backend instead of the damage model
stating it.

The roadmap row names the fix: *integer wrap-rounding at fractional scales;
damage snapped*, with the equivalence fuzz at fractional scales as the exit
gate.

## Decision

### The rounding rule

One rule, in `alacer-core::geom` (ADR-0225's currency, extended):

- **A rect edge rounds independently.** For a logical rect, each of the four
  physical edges is `round(logical_edge × scale)`, and the extent is
  *derived*: `width = round(max_x) − round(min_x)`, `height = round(max_y) −
  round(min_y)` (`ScaleFactor::rect_to_physical_snapped`).
- **The rule is the adjacency invariant.** Two rects sharing a logical edge
  run the same edge through the same arithmetic, so both round it to the same
  physical coordinate: no gap, no overlap. Rounding the origin and the extent
  *separately* does not have this property — each rounded on its own, a pair
  can leave a one-pixel seam or double-cover a column.
- **Glyph origins snap; font sizes scale exactly.** A glyph origin is
  `round(position × scale)` per axis (`point_to_physical_snapped`); its size
  is `size × scale`, because the text seam re-rasterizes at the larger size
  (crisp, not a stretched bitmap). Corner radii, stroke widths and image
  source windows keep scaling exactly: they are metrics, not grid
  coordinates.

### The damage rule

- **Damage expands outward.** A logical damage region maps to the exact
  physical rect, then floors its left/top edge and ceils its right/bottom
  (`expand_region_to_pixels`), before the usual merge and viewport clamp
  (`Damage::scaled`). A region therefore covers every pixel the scaled change
  can touch, never less; over-paint is safe, under-paint is the bug the
  damage model refuses.
- **The merge stays the merge.** Expansion happens per region before
  `DamageBuilder`, so the three-region budget and the cover-ratio hatch are
  unchanged. The full-frame fallback stays full.

### Scope of the snap

Snapping applies to scenes at a **fractional** factor
(`ScaleFactor::is_fractional`). `1.0` returns the scene unchanged (the
pre-M205 byte-identical baseline), and an integer factor keeps the exact
M205 multiplication. Damage expansion applies to every non-identity factor
(it is conservative at integer factors too and changes no integer-aligned
region).

## Equivalence results

The exit suite proves, at **1.0, 1.25, 4/3, 1.5, 1.75, 2.0 and 2.5**, that a
snapped partial present is pixel-equal (zero differing pixels) to a full
present of the same frame:

| Scale | Fixed corpus (widgets, mixed primitives, 2 generated scenes) | 16 seeded generated scenes |
| --- | --- | --- |
| 1.0 | equal | equal |
| 1.25 | equal | equal |
| 4/3 | equal | equal |
| 1.5 | equal | equal |
| 1.75 | equal | equal |
| 2.0 | equal | equal |
| 2.5 | equal | equal |

The stale-frame test additionally proves the damage is a *superset* of the
changed pixels at each scale: it renders an old and a new scene, finds every
pixel whose bytes differ, and asserts each one is inside a scaled damage
region before the partial repaint converges on the new full render. No
divergence was found; the suite pins the rule rather than fixing a defect.

## Consequences

- Adjacent rects share one physical boundary at every scale, and glyphs land
  on the pixel grid at fractional DPI, so the present has no seam and no
  half-pixel text.
- Damage is integer-aligned and conservative by construction; both backends'
  outward scissor snap now agrees with what the damage model already stated.
- The `1.0` path is untouched (`is_one`), and integer factors keep the M205
  geometry, so the existing snapshot corpus stays valid (the 1.25 M205 frame
  remains within its platform tolerance).
- **Not done here.** No Wayland fractional-scale protocol (M207); no
  per-monitor-v2 Windows declaration (M234); no GPU-side damage measurement
  (M212) or multi-window/at-scale damage fuzz (M254). The harness's scale is
  still a present-side simulation, not a second windowing backend.
