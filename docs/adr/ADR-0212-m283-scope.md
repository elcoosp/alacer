# ADR-0212: M283 scope — live-AT findings land as scripted AT-loop regression suites

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M283 (G24)
- **Inputs:** ADR-0161 (M156: the action tier), ADR-0016 (M10: the action route), ADR-0017 (M11: the text tier), roadmap §7 (the `[H]`/`[HW]` protocol)
- **Companion suite:** `crates/alacer-testing/tests/m283_exit_criteria.rs`
- **Companion doc:** `docs/production/at-regression.md`
- **Companion scripts:** `alacer_testing::at_loop::SCRIPTS`

## Context

The a11y tree is constructed tier by tier and its action loop is already
driven headlessly (`at_action_loop`, `headless_at_simulation`): the sink
emits what the AT reads, the focus funnel resolves where the AT stands,
and the action door answers what the AT asks. What those suites do not
provide is a **place for a live finding to land**.

Live AT sessions are `[H]` legs (roadmap §7): a human drives VoiceOver,
NVDA or Orca, records what was read and asked, and files defects. Without
a regression format, each finding is fixed once and then trusted forever;
the same defect returns when a later tier changes a word. The roadmap's
answer is G24: "headless AT-loop suites derived from live findings".

The gap is not a missing capability but a missing **format**: a finding
("the error was never announced", "the menu closed after the first
arrow") is prose, and prose cannot run in CI.

## Decision

**A finding is a script step with an expectation, and the script is
data.** `alacer_testing::at_loop` defines:

- `Locator { role, name, nth }` — a node named the way an AT names it,
  resolved on the snapshot, never a widget handle.
- `Facts` — the tree properties an AT consumes (`value`, `toggled`,
  `selected`, `expanded`, `invalid`, `required`, `read_only`,
  `numeric_value`, `sort_direction`, `position_in_set`, `size_of_set`,
  `level`, `live`, `children`, `enabled`, `table_slot`, `scroll_offset`,
  `advertises`). Every field is optional: `None` is "not checked", never
  a guessed default.
- `Step` — one AT act: `Tab`, `Focus`, `Trap` (a bounded walk inside a
  subtree), `Read`, `Type`, `Key`, `Invoke` (an advertised ask at the
  node's wire id), `Declare` (the app shell's mutate-seam write),
  `Announce` (the handler's speech route).
- `AtScript { name, pattern, steps }` and `run(script)`, which mounts the
  fixture, settles, and drives every step, answering the first mismatch
  as `AtFailure { script, step, message }`.

The runner drives the **real** doors: the pass pipeline and its
AccessKit sink, the focus funnel (`request_focus`, `focus_move_in`), the
action door (`dispatch_a11y_action` at the wire id), the announcement
drain, and the mutate seam. No mock stands in for a seam.

**Five patterns are scripted**, the shapes the live matrices walk:

| Script | Session |
| --- | --- |
| `form` | label → field → value → error → cleared error |
| `menu` | open → items → activate; a disabled item withholds the press |
| `dialog` | open → focus trap wraps inside → close returns to the opener |
| `table` | rows → cells → the sort word the app moves |
| `list` | scroll ask (item/page/step) → the position each lands |

**The gate is the whole table.** The G24 suite runs every script in
`SCRIPTS`, checks the table is well formed (unique names, non-empty
steps, all five patterns), and includes a deliberately wrong script that
must fail at its step, so the runner cannot pass vacuously. A new
finding script is gated the moment it joins the table.

**A live finding lands in four moves** (the workflow in
`docs/production/at-regression.md`): record the session in the §7
evidence format with a finding id; add the step that reproduces it with
the expectation the AT should have had; watch it fail on the old code;
fix the defect and watch it pass. The live leg remains a separate
ratchet entry with its own recorded verdict.

## Consequences

- A live finding is no longer a one-time fix: it is a step the suite
  replays on every CI run, and a failure names the script and the step.
- The format is the finding's contract, not the widget's: scripts assert
  the snapshot, the focus and the action word an AT consumes, so a widget
  refactor that preserves the AT's experience does not churn them.
- The five scripts are skeletons, not a complete matrix: each is where
  the corresponding live session's findings accumulate. New app shapes
  add a `Pattern` and its fixture; new finding kinds extend `Step` and
  `Facts` only when no existing step can say them.
- **Not done here.** No new action kinds, no new a11y properties, no
  change to `at_action_loop` or `headless_at_simulation`. The sort ask is
  app-routed (the header carries the word, the app owns the order), so the
  table script declares the sort through the mutate seam rather than
  inventing a widget door.
- **UNVERIFIED (the `[H]` leg).** No live VoiceOver, NVDA or Orca session
  ran for this cut, and none is claimed: the scripts are the headless
  proxy, the live matrices (M219/M230/M282) stay separate evidence.
