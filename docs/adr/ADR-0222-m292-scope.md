# ADR-0222: M292 scope — per-widget API docs: example, a11y pattern and keyboard map

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M292
- **Inputs:** ADR-0193 (M188: the `Widget` extension contract is frozen), ADR-0208 (M280: the WCAG 2.2 AA mapping), the M191 doctest-coverage ratchet (`docs/production/doctest-coverage.json`), `crates/alacer-core/src/widget.rs` (the frozen method table)
- **Companion suite:** `crates/alacer-testing/tests/m292_exit_criteria.rs`

## Context

By M292 every widget in `alacer-widgets` had a doc comment, but the
comments were prose about the widget's tier history: what it was for and
which milestone added which field. A reader of docs.rs could not see a
widget run, could not tell what the accessibility tree would announce for
it, and could not tell which keys it answers. The knowledge existed, but
scattered across `impl Widget` bodies (`role`, `label`, `value`,
`a11y_actions`, `on_key_event`), the roadmap's a11y rows, and the
architecture spec.

The M191 ratchet recorded the gap exactly: `alacer-widgets` had zero of
its 531 public items carrying a `rust` doc example, while `alacer-core`
held seven. The ratchet is a floor, and the floor for the widget canon was
zero.

## Decision

**One template per widget type.** Every `pub struct` in
`alacer-widgets` that the default registry mounts carries three sections
in its own doc comment, after the existing prose:

- an **example**: a ```rust fence that constructs the widget and, when
  the widget answers input, drives one interaction through the real
  hooks (`on_key_event` with an `EventCtx`, no harness needed inside the
  crate's own doctest). No example is `no_run`: the crate's dependencies
  are enough to execute every one of them, so `cargo test -p
  alacer-widgets --doc` runs all 36.
- **Accessibility**: the role, the accessible name source, the values and
  states the tree exposes, and the asks it advertises (or the explicit
  statement that it advertises none).
- **Keyboard**: the keys the widget's `on_key_event` actually handles, or
  "None: it is not focusable." The map is read from the implementation,
  never guessed; a widget with no key handler says so.

**The coverage move.** The ratchet's `alacer-widgets` floor moves 0 → 36
with `scripts/check_doctest_coverage.py --update` (it refuses to lower an
existing floor). The measured count is one example per documented widget
type: the registry's 43 element names resolve to 36 distinct types (the
eight landmark words share `Landmark`, the three flex words share
`column.rs`). The `total` fields beside the untouched floors re-measure
the current source, as every `--update` does; no other crate's floor
moved.

**The exit suite scans the source.** `m292_exit_criteria` maps every
registry element to its type and file, asserts the registry still
contains the element, extracts the contiguous `///` block above each
`pub struct`, and requires the ```rust fence, "Accessibility" and
"Keyboard" in it. It then reads the ratchet file and requires the
`alacer-widgets` floor to be at least the number of distinct documented
types. A widget added to the registry without the three sections fails
the suite; a floor lowered below the documented count fails it too.

## Consequences

- docs.rs now shows, per widget, a compiling example, the a11y contract
  and the keyboard map; the doctests execute in CI, so an example cannot
  rot silently.
- The keyboard maps are the implementation's own statements: a key
  handler that grows a key must grow its doc, or the doc is wrong and the
  review catches it against `on_key_event`.
- The ratchet holds 36 for `alacer-widgets`; new widget types must bring
  their example to keep the floor honest.
- **Not done here.** No behavior change: every example exercises the
  existing hooks. No live-AT verification (the a11y sections state the
  sink's contract, not a screen-reader session). No mdBook page (M290's
  book split) and no WCAG contrast matrix (M280) are changed.
