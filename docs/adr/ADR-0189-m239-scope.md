# ADR-0189: M239 scope — bidi resolution and RTL-aware editing

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M239 (release train R7)
- **Builds on:** ADR-0017 (the UTF-16 selection canon), ADR-0018 (the pointer
  hit-test), ADR-0019 (the UAX #29 word contract), ADR-4 (the text stack)
- **Companion suite:** `crates/alacer-testing/tests/m239_exit_criteria.rs`
- **Companion snapshot:** `crates/alacer-testing/blessed/m239_mixed_paragraph.png`

## Decision

The editing contract is UTF-16 offsets (§10.3): the caret, the anchor and
every selection edge are code-unit positions. That was correct while the
text seam only ever served single-direction runs. It stops being enough the
moment a paragraph mixes scripts: a logical offset no longer names a visual
place, and the three consumers that had been reading "prefix width" as "x"
— the caret bar, the selection quad, and the pointer hit-test — all paint a
lie in an RTL run.

Parley already resolves bidi for its own shaping, but its answer is glyphs,
not the levels-and-reorder data the editing contract needs to map offsets.
M239 adopts `unicode-bidi` (the Servo implementation of [UAX #9], A2: never
fork, upstream first) in `alacer-text` and exposes the resolution as a
queryable value.

**The seam** (`alacer_text::bidi`, public and documented):

- `BidiParagraph::resolve(text, BaseDirection)` runs UAX #9 over UTF-16 code
  units (the adopted core's own UTF-16 entry point) and applies L1 per
  paragraph. `BaseDirection::Auto` is P2/P3, `Ltr`/`Rtl` force the level.
- `levels()` / `level_at()` expose the resolved level of every code unit;
  `runs()` and `visual_runs()` are the maximal level runs in logical and in
  visual order.
- `reorder(text)` is the display-order string (RTL runs reversed at scalar
  granularity, paragraph order preserved).

**The mapping contract.** Offsets are UTF-16 units and only scalar-value
boundaries are mapped — a surrogate pair is never sliced. A *caret stop* is
one of the positions between characters, ordered left to right.

- `visual_x(boundary)` answers the caret's visual insertion point in code
  units: the trailing edge of the character before the caret, or the leading
  edge of the first character at offset 0.
- At a bidi boundary two logical offsets share one insertion point (the left
  and right affinity of the same x). `logical_to_visual` therefore answers
  the caret's *stop ordinal* in `0..=boundaries`, sorted by `(x, logical)`,
  and `visual_to_logical` inverts it. The pair is a bijection over
  scalar-value boundaries by construction.

**The integration.** Two defaulted methods join the `TextSeam` trait
(ADR-9: widgets never learn bidi): `caret_x` and `selection_spans`. Their
defaults are the left-to-right prefix width and one span, so a stub or a
plain engine is unchanged; `alacer-text` overrides them with the bidi
mapping and overrides `hit_test` with the pointer inverse over every
boundary's `caret_x`. `TextInput` paints the caret at `caret_x`, paints one
highlight quad per `selection_spans` entry, and keeps all editing state
logical: arrows, word hops, deletions and the journal never see a visual
index. Word motions keep their UAX #29 logical rule (§10.3, ADR-0019) across
direction changes.

The exit suite pins fixed Hebrew/Arabic/Latin examples, proptest properties
(bijection, round-trip, visual monotonicity, content preservation), the
seam's caret/hit-test closure and selection spans, editing across a bidi
run through the real pipeline, and a mixed-paragraph snapshot.

## Consequences

- A click, a caret move and a selection highlight now agree in mixed text:
  they all measure through one mapping, so a caret at a bidi boundary lands
  on the edge of the run that owns it.
- The mapping is a value, not a side effect of shaping: an engine that
  resolves bidi differently still answers the same documented contract, and
  the property tests run without a font.
- **RTL limits.** No mirroring or combining-mark reordering (UAX #9 L3/L4
  are the shaping engine's, M243); no base-direction setting on the widget
  (auto only); the reorder is paragraph-major; `visual_x` answers the
  trailing-edge affinity, so the two carets at one bidi boundary share an x
  and are distinguished only by their stop ordinal. Layout mirroring is
  M240, font fallback M241, and complex-script shaping M243.
- Korean/CJK stays out of this row: it is font fallback's (M241).
