# ADR-0194: M240 scope — RTL layout mirroring through the Taffy bridge

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M240 (release train R7)
- **Builds on:** ADR-0003 (persistent Taffy), ADR-0008 (incremental layout),
  ADR-0093 (the horizontal scroll axis), ADR-0094 (the horizontal handle),
  ADR-0189 (bidi resolution as data)
- **Companion suite:** `crates/alacer-testing/tests/m240_exit_criteria.rs`
- **Companion snapshot:** `crates/alacer-testing/blessed/m240_rtl_row.png`

## Decision

Layout had one inline direction: left to right. Taffy already knows
`Direction::Rtl`, and the box model already speaks in start/end terms at
the API surface, but nothing carried a direction into the style conversion
or into the scroll tier. M240 makes the direction an explicit, inheritable
layout input and mirrors the three places where "start" is a physical side:
flex ordering, logical box edges, and horizontal scroll origins.

**The direction contract.**

- `alacer_core::style::Direction` is `Ltr | Rtl`, `Ltr` the default.
- `Style::direction` is `Option<Direction>`: `None` inherits the nearest
  declared ancestor, and the root starts `Ltr`. A node declaring a value
  bounds the inheritance for its subtree.
- `Arena::layout_direction(node)` folds the root path and answers the
  effective direction at any node; the layout host keeps the same fold in
  its direction cache so it can tell when a change must re-map descendants.
- The effective direction maps onto Taffy's own `Style::direction`, so a
  row lays its children from the start edge, `FLEX_START`/`FLEX_END`
  alignment mirrors, and inline overflow starts on the correct side.
- Published bounds stay in one physical, left-origin coordinate space:
  mirroring changes where Taffy puts a box, never how a box is written.

**The logical/physical side table.** A style carries a physical base for
padding, margin and border, plus optional logical start/end declarations.
The physical base fills all four edges; a logical declaration overrides
exactly the edge the direction selects. Physical values therefore stay
physical in both directions.

| Declaration | LTR resolves to | RTL resolves to |
| --- | --- | --- |
| `padding` / `margin` / `border` (physical base) | all four edges | all four edges |
| `*_start` | left | right |
| `*_end` | right | left |

`Style::padding_edges`, `margin_edges` and `border_edges` are the one
resolution, and `alacer-layout`'s `to_taffy` maps the result onto Taffy's
`padding`, `margin` and `border` rects. Undeclared logical sides leave the
physical base untouched.

**The scroll origin rule.** A horizontal scroll offset is measured from the
inline start edge: `0` is the start, and a growing offset moves toward the
end. The offset's stored value is unchanged; only its physical effect
mirrors.

- Compose applies `last - offset` as a translation, and in RTL negates its
  x half: content moves right as the offset grows (the mirror of LTR's
  leftward move).
- Bring-into-view prices the aimed node in start-relative coordinates
  (`viewport_width - right`, `viewport_width - left` in RTL) before asking
  for a minimal offset, so "scroll to the start" puts the first child at
  the right edge.
- Hit-testing reads the same translated bounds paint draws, so the two
  agree by construction rather than by a second mirroring rule.

**Direction changes.** A style change carrying `Change::LAYOUT` compares the
node's effective direction with the cache. On a change the host re-maps the
node and every descendant that inherits it (a descendant declaring its own
direction bounds the walk) and marks them dirty; structural frames re-fold
the live tree for the same reason, since a reparent can change a subtree's
direction without any style mask on the moved nodes.

## Consequences

- An RTL subtree lays out, pads and scrolls as the mirror of its LTR twin;
  an LTR tree is unchanged, pinned by rendering both frames and comparing
  pixels in the exit suite.
- The direction is per subtree, so a mixed application can keep a global
  LTR shell and flip only the RTL content region.
- Vertical layout, vertical scroll and text shaping are untouched: bidi
  runs are `alacer-text`'s (ADR-0189), and no vertical writing mode is
  introduced here.
- The box model keeps one physical base plus logical start/end overrides;
  it does not grow per-edge physical properties. A future physical-per-edge
  API resolves through the same `Edges` value.
- **Not done here.** No mirroring of widget-internal paint (icons, arrows,
  text alignment), no direction-aware scrollbar placement, no vertical
  writing modes, and no ratchet update in this branch's scope.
