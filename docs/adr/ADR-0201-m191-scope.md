# ADR-0201: M191 scope — the docs pass: examples, one glossary, a doctest ratchet

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M191 — example-bearing docs on every public item; doctest-coverage ratchet; terminology glossary (flux/mask/pass/journal)
- **Cashes the deferral of:** architecture §1's "Documented" exit line, and the G3 docs gate's example half
- **Companion suite:** `crates/alacer-testing/tests/m191_exit_criteria.rs`
- **Companion checker:** `scripts/check_doctest_coverage.py` (unit suite `scripts/test_check_doctest_coverage.py`)
- **Companion ledger:** `docs/production/doctest-coverage.json`, `docs/production/glossary.md`

## Decision

The public vocabulary was documented in prose and pinned by 1,810 tests, but
not one of its Rust examples was executable: a workspace-wide scan found zero
` ```rust ` fences in any crate's `src`. Prose drifts; a doctest does not. M191
makes the examples a compiled contract and gives the project's private
vocabulary one authoritative short form.

Three deliverables, each a gate:

- **The glossary** (`docs/production/glossary.md`): one line per word, in a
  table whose bold first cell is the term, cross-linked to the architecture
  section that argues it. It defines the milestone's own vocabulary (flux,
  signal, mask, pass, journal, damage, arena, retained tree, view, reconcile,
  sink, seam, canon, tier, corpus pin, bless, snapshot, ratchet, AT, a11y tree,
  refusal species) and every word of the architecture's §21 glossary, so the
  two can never disagree about what a word means.
- **Example-bearing docs on the core vocabulary**: compiling doctests on
  `Change`, `Flux`, `RenderBinding`, `PassPipeline::tick`, `A11yDelta`,
  `A11ySink::apply`, `PaintCtx::push_quad` and `DamageBuilder`. Each is a real
  `cargo test --doc` case, not an `ignore`d illustration: the mask's
  propagation, the flux's signal + memo under one batch, the render slot's
  write/read split, the pipeline refusing a malformed viewport before any pass
  runs, the a11y delta's dirty-only shape, a sink consuming it, the journal's
  origin fold and the damage merge.
- **The doctest-coverage ratchet**
  (`scripts/check_doctest_coverage.py`, `docs/production/doctest-coverage.json`):
  the checker scans each crate's `src` for `pub fn | pub struct | pub enum |
  pub trait` declarations and counts the ones whose immediately preceding doc
  block carries a ` ```rust ` fence. The committed ledger records, per crate,
  the floor, the measured count it was taken from, and the total public items.
  A crate below its floor fails; `--update` re-measures and **refuses to
  lower** an existing floor. The ratchet only turns up.

The exit suite keeps the ledger honest: the glossary defines every fixed term,
the glossary cross-links the architecture, the floor file covers exactly the
twelve workspace crates, and every floor is at or below the measurement it
records (which is at or below the total).

## Consequences

- A doc example is now test code: it fails the build when the API it names
  moves. The eight seeded examples are the pattern to extend, not a quota.
- The floor begins where the measurement is (7 exemplified public items in
  `alacer-core`, 0 elsewhere: 7/1,724 counted items workspace-wide). The
  honest small number is the point of a ratchet: every later example raises a
  floor and none can lower it.
- The count is a *source scan*, deliberately simple: it sees the four
  declaration shapes the row names, not every public item rustdoc knows
  (trait methods, associated items, re-exports). It is a floor generator, not
  a coverage claim; `docs/production/api-surface.md` remains the API census.
- A bare ` ``` ` fence runs as a doctest but does not count: the ledger pins
  the explicit ` ```rust ` spelling the row asks for.
- **Not done here.** No examples on every public item (the row's aspiration;
  the ratchet makes the gap legible and one-way), no per-crate docs.rs
  metadata, no book/tutorials (M290+), and no change to the roadmap ratchet,
  `STATUS.md`, `CLAIMS.md` or CI wiring — M191's gate is the two committed
  ledgers and their suite.
