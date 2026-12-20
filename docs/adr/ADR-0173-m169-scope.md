# ADR-0173: M169 scope — geometry guards: every public geometry door refuses or sanitizes the non-finite

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M169 — non-finite/negative guards at every public geometry door (geom/scroll/value/layout); proptest that NaN/inf never corrupts the tree
- **Builds on:** ADR-0166 (M161, the workspace's proptest style), ADR-0160 (the text-scale door's refusal, the numeric-discipline precedent)
- **Companion suite:** `crates/alacer-testing/tests/m169_exit_criteria.rs`
- **Companion example:** none (the row names none)

## Decision

Floating-point geometry is the framework's one currency, and `f32` carries
three values that are not numbers: NaN, `+inf`, `-inf`. Every comparison a
layout, hit test, damage merge, or scroll clamp performs against them is
false, so a single non-finite value does not fail loudly — it silently
selects the wrong branch and is then *stored*. The M169 recon found that the
tree already had the right instinct in two places (`hit_at` answers
`HitMiss::Malformed` for a NaN point; `LayoutEngine::set_text_scale` refuses a
non-finite multiplier) but no uniform rule, and several doors that would
happily write a NaN or an infinity into the arena.

The policy vocabulary is three words, chosen by what the door can honestly
say:

- **REFUSE** — the door has an error, miss, or absence channel (`Result`,
  `Option`, a named miss enum, an `Option` field). A malformed ask answers
  that channel; nothing is stored.
- **CLAMP** — the door returns a value and has no error channel. NaN becomes
  the honest default (`0`, `auto`, or the absence), an infinity saturates to
  the finite extreme, a negative extent clamps to `0`, and every finite
  non-negative value passes through **exactly** unchanged.
- **ESCALATE** — the consumer is damage, where over-painting is safe and
  under-painting is a stale-pixel bug. A non-finite rect cannot be placed, so
  the frame falls back to the full-frame repaint instead of dropping it.

### The door table

| Door (crate)                                                         | Policy                          | Reason                                                                                                  |
| -------------------------------------------------------------------- | ------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `PassPipeline::tick(viewport)` (core)                                | REFUSE → `LayoutError`          | A frame size that names no finite, non-negative area has no honest layout; a `Result` door says so.       |
| `LayoutEngine::sync_and_layout(viewport)` (core seam, layout impl)   | REFUSE → `LayoutError`          | The same rule when the engine is driven directly, without the pipeline above it.                         |
| `Arena::update_bounds(node, Rect)` (core)                            | REFUSE (keeps last bounds)       | The layout engine owns geometry; a NaN or negative box corrupts every reader. Refusal, not laundering.   |
| `DamageBuilder::add(Rect)` / `extend` (core)                         | ESCALATE (poisons the frame)     | Damage must over-paint, never under-paint; an unplaceable region becomes the full-frame fallback.        |
| `DamageBuilder::finish(Size)` (core)                                 | ESCALATE → `Damage::FULL`        | A malformed viewport is no clamp target, and a poisoned builder has nothing honest to merge.             |
| `Damage::regions(Size)` (core)                                       | CLAMP the viewport              | The accessor must hand back finite rects only; a garbage viewport clamps to zero, naming no region.       |
| `geom::snap_region_to_pixels(&Rect, w, h)` (core)                    | REFUSE → `None`                 | A region naming no finite area names no pixels; `None` is the same absence an empty region answers.       |
| `geom::sanitize_coord/extent/size/point/vector/rect` (core)          | CLAMP (the policy itself)       | The shared answer for every value-returning door; total, deterministic, identity on honest input.         |
| `scene::inflate(rect, margin)` (core)                                | CLAMP                            | A paint-extent helper feeding damage; a non-finite margin is no margin, the result always finite.         |
| `scene::primitive_extent` / `primitives_extent` (core)               | CLAMP                            | A primitive whose numbers overflow to an infinity saturates before the damage merge sees it.             |
| `Style` numeric fields, via `to_taffy` (core type, layout mapping)   | CLAMP                            | Sizes NaN → `auto`, negative → `auto`; bounds negative → `0`; padding/gap/factors → `0`/saturate.          |
| `MeasureSpec::Fixed` / `TextSpec::font_size` (core)                  | CLAMP (`MeasureSpec::sanitized`) | The measure seam returns a `Size`; a spec naming no size measures no size.                               |
| `Widget::scroll_offset()` (core, compose + bring-into-view pricing)  | CLAMP (signed)                  | A NaN delta would translate every descendant bound into NaN; offsets stay signed, only non-finite → `0`.  |
| `Widget::value_range()` (core, a11y tree door)                       | CLAMP (`ValueRange::sanitized`)  | Walls non-finite → `0`; a step that names no positive number → the honest absence (`None`).               |
| `Widget::scroll_position()` (core, a11y tree door)                   | CLAMP                           | Offsets non-finite → `0`, spans clamp to non-negative; the AT never reads a NaN position.                 |
| `Widget::numeric_value()` (core, a11y tree door)                     | REFUSE → `None`                 | A number that names no number announces nothing (`aria-valuenow` absent, never NaN).                     |
| `PassPipeline::hit_region(Rect)` (core)                              | REFUSE → empty walk             | An explicit version of the rule the door's documentation already stated.                                 |
| `PassPipeline::hit_at(Point)` (core)                                 | REFUSE → `HitMiss::Malformed`    | Pre-existing (the scroll tier's rule); the suite pins it, the table records it.                           |
| `PassPipeline::cursor_at(Point)` (core)                              | REFUSE → `CursorStyle::Default`  | A point naming no coordinate hovers nothing; the default cursor, no trail fact.                          |
| pointer event `position` (core route)                                 | REFUSE → `Ignored`              | The containment walk never runs on NaN comparisons, matching `hit_at`.                                    |
| `num::f32_to_u8/u32/i32/usize` (core cast seam)                       | CLAMP (already total)           | NaN → `0`, infinity saturates to the target bound, finite in-range is ordinary rounding. Documented + pinned. |
| measure-closure output (layout)                                       | CLAMP                            | A measurer's non-finite or negative answer is no area; a non-finite wrap width is unbounded.             |
| published bounds / location cache (layout)                            | CLAMP                            | Extreme-but-finite styles can overflow Taffy's arithmetic; publish saturates so the arena stays finite.    |
| `definite_available` / cached boxes (layout)                          | CLAMP                            | The compute root's cached size is sanitized before it becomes available space.                            |
| `LayoutEngine::set_text_scale(scale)` (core seam, layout impl)        | REFUSE → `false`                | Pre-existing (ADR-0160); the numeric discipline this ADR generalizes.                                     |

### Real bugs the properties found

Two were reachable through public doors and observed before the guards:

1. **An infinite viewport corrupted the tree.** Ticking a mounted tree with
   `Size::new(f32::INFINITY, 300.0)` published `Rect(inf × 300)` as the root's
   bounds (and `inf × 5` for a child) into the arena. Every downstream
   `contains`, `intersects`, and area computation then read a non-finite box.
   `tick` now refuses the viewport (and the layout seam refuses it again), so
   the tree is untouched.
2. **Non-finite damage was mis-handled in both directions.** Adding a rect at
   an infinite origin was *silently dropped* (`regions == []`): the frame
   under-painted and left stale pixels. Adding a rect with a NaN origin
   produced a bogus full-width region. Finishing with a NaN viewport returned
   `Damage` that was neither full nor empty. The builder now escalates any
   non-finite rect (or viewport) to the full-frame fallback, and `regions`
   only ever emits finite rects.

Neither is weakened in the suite: both are asserted as the *fixed*
behaviour (refusal, full-frame escalation), with the pre-fix observations
recorded here.

## Consequences

- One rule now spans the geometry tier: a number that names no finite area is
  refused where the door can say no, clamped where it returns a value, and
  escalated to a full repaint where the consumer is damage. A finite,
  non-negative input is never changed.
- `Arena::update_bounds` refusing means a buggy engine leaves stale (finite)
  bounds rather than a corrupt box: the tree stays honest, the bug stays
  visible to the engine's own tests.
- The m169 suite feeds arbitrary bit patterns (NaN, both infinities, `-0.0`,
  subnormals) through the pure doors and through real pipelines, asserting no
  panic, finite bounds, non-negative sizes, consistent parentage, and the
  identity on honest input. `ALACER_PROPTEST_CASES` deepens it; shrinking is on.
- **Not done here.** Widget-owned arithmetic stays the widgets' business: the
  wheel-delta clamp and the list's scroll span live in `alacer-widgets`
  (their doors already clamp), and this ADR guards only what core and layout
  consume. No error type was widened: the existing `LayoutError`, `HitMiss`,
  and `Option` channels carry every refusal.
- **UNVERIFIED:** the GPU backends consume the same finite damage regions but
  were not run per case here; the headless core/layout suite and the m169
  properties are the evidence this cut carries.
