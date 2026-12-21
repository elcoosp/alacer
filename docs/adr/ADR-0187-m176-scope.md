# ADR-0187: M176 scope — the seeded event monkey and its four invariants

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M176 — random pointer/key/IME/a11y/settings storms with invariant checks (mask conservation, focus validity, a11y consistency); corpus seeded
- **Builds on:** ADR-0173 (the geometry guards the storm's malformed numbers ride), ADR-0161 (the action word the a11y-ask invariant checks), ADR-0172 (the harness's panic contract)
- **Companion suite:** `crates/alacer-testing/tests/m176_exit_criteria.rs`
- **Companion module:** `crates/alacer-testing/src/monkey.rs`

## Decision

The robustness exit names an event monkey beside the fuzz targets and the
soak, and the roadmap row gives it four jobs: storm the input tiers, check
named invariants after every event, seed the corpus, and run fast. The
fuzz targets each own one decoder and one oracle; the monkey owns the
*whole input surface at once*, on a real mounted app, through the real
pipeline (A4) — not a mock loop and not a widget in isolation.

**The event vocabulary.** One storm event is one of five kinds, drawn by
weight:

| Kind | Weight | What it draws |
| --- | ---: | --- |
| pointer | 40% | `Move`, `Down` (random button, click count 1–3), `Up`, `Wheel` (both axes), `Leave`; positions range 20 px outside the viewport on every side |
| key | 25% | 15-key vocabulary (`Char`, `Enter`, `Backspace`, `Delete`, `Tab`, `Space`, `Escape`, arrows, `Home`, `End`), pressed or released, random modifier bits, text on a character press |
| IME | 15% | `Preedit` with a cursor offset deliberately sometimes past the preedit (the widget must clamp), or `Commit`; the text palette mixes ASCII, a combining sequence, CJK, an astral emoji and the empty cancel |
| a11y | 15% | a live node from the current tree and one of the ten ask kinds, with a well-formed payload |
| settings | 5% | a flip of all six OS facts the seam carries (dark, reduced motion, high contrast, accent, reduced transparency, text scale) |

**The app** is a canon of controls whose doors answer the whole ask
vocabulary (`Button`, `Checkbox`, `Switch`, `Slider`, two `TextInput`s, one
multiline, a `List` with panels, a `Label`) mounted in a 480 × 640
viewport. It is the shape every tier's door needs to be reachable, small
enough that a 500-event storm is seconds in a debug build.

**The PRNG is local.** `xorshift64*` (the Marsaglia shift triple with the
multiply scramble) is ~10 lines and no dependency; the seed folds through a
constant so no seed is the algorithm's zero fixed point. Every decision
comes from it, so a seed replays its storm exactly. The fingerprint in the
report deliberately excludes arena node ids (minted from a process-global
counter) and hashes the a11y tree's role/name/value/word/child count/
enabled state in order, the focused widget's role and name, and the live
arena size instead.

**The four invariants**, audited after every event and after every frame of
the settle that follows it:

1. **Mask conservation.** Immediately before a frame, read every non-empty
   mask in the tree. After the frame, the frame's own dirty heatmap must
   carry at least those exact bits for every such node (the drain takes
   `Change::ALL`, so the queued mask is exactly what the passes received);
   the heatmap must not be truncated. After the tree settles, every live
   node's mask is empty: the drains consumed what the writes requested and
   nothing is left behind. The heatmap is a superset because reactive
   edges can queue masks between the read and the drain, and those are
   consumed by the same frame.
2. **Focus validity.** The focused node, when there is one, is live and
   `focusable()`; every candidate in `focusables()` is live and focusable.
   A dead or unfocusable focus is the classic stale-pointer bug after a
   subtree removal.
3. **A11y consistency.** The snapshot is a well-formed tree: unique ids,
   every child known, exactly one parent per non-root, the root parentless,
   and the walk from the root covers every node. Names are present on roles
   that require one; bounds are finite and non-negative; numeric values,
   value ranges (min ≤ max, positive finite step) and selections (normalized,
   inside the value's UTF-16 length, never on a valueless node) are
   well-formed. An ask is answered consistently: a well-formed ask of a kind
   is consumed exactly when the node's word advertises that kind (the
   ADR-0161 iff, checked live on a live node).
4. **Arena liveness.** Every child and parent link names a live node, the
   two directions agree, no child is listed twice, bounds are finite and
   non-negative, the root is uniquely parentless, and the pre-order walk
   reaches `arena.len()` nodes — an unreachable live node is an orphan, not
   a hidden one.

A violation panics with the seed, the event index, the event kind and every
violation found; the seed replays it.

**The corpus and the runtime.** Seeds are `SEED_BASE + index`
(`SEED_BASE = 0x5EED_1760`), so the corpus is a contiguous, named range.
The default is 32 seeds × 500 events (16,000 events, 19,737 frames), about
2.6 s in a debug build on the recorded Apple Silicon host; the suite also
runs 120 events twice to pin determinism. `ALACER_MONKEY_SEEDS` and
`ALACER_MONKEY_EVENTS` deepen it without an edit. The suite asserts the
corpus actually drew every kind and landed at least one setting flip, so a
decayed corpus cannot pass vacuously.

## Findings

The documented corpus runs clean: no panic, no invariant violation, on both
arena backends (the default safe storage and `--features fast-arena`). The
monkey therefore found no bug to fix in this cut. That is a statement about
the corpus, not a proof of absence: the value of the monkey is that it keeps
storming after every future change, and a new violation names its seed.

The one observed (non-failing) signal is the text stack's log,
`ICU4X data error: No segmentation model for complex script:
Chinese/Japanese`, when the IME palette shapes CJK on this host. It is a
missing data model in the host's ICU4X payload, not a panic or a tree
corruption; no invariant fails and the storm continues.

## Consequences

- A new input tier or widget door extends the vocabulary in one place; the
  invariants already cover whatever it does to masks, focus, the a11y tree
  and the arena.
- A future invariant is added beside the four in `violations()`, and every
  seed immediately checks it.
- The corpus is reproducible by seed and cheap to deepen by environment, so
  a nightly can run thousands of seeds while the default gate stays fast.
- **Not done here.** No CI workflow edit (`.github/workflows/ci.yml` is
  shared state this session does not own), no benchmark case (the row names
  none), no ratchet or status update (the milestone rules reserve those for
  integration). The monkey drives the headless pipeline: GPU backends,
  live AT and real platform event loops are outside it, as they are for the
  rest of the m-suite.
