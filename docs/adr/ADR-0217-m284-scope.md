# ADR-0217: M284 scope — focus-visible and hit targets: the ring every control paints, the 24 px every target clears

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M284
- **Cashes the deferral of:** ADR-0208 §Decision ("the audit found real failures, and none were silently fixed": the 3 focus rows and the 3 target-size rows)
- **Inputs:** ADR-0208 (M280: the WCAG matrix and G25), ADR-0192 (M187: the theme tokens), ADR-0079 (the theme seam)
- **Companion suite:** `crates/alacer-testing/tests/m284_exit_criteria.rs`
- **Companion doc:** `docs/production/a11y/wcag.md`

## Context

M280 mapped WCAG 2.2 AA per widget and left three focus-visible failures
and three target-size failures recorded, not fixed: `Button`, `Tab` and
`MenuItem` painted no focus indicator, and `Link` (38×22), `Tab` (36×22)
and the `SpinButton` steppers (18×10 each) were under 24×24. Each was a
real gap, not a measurement artifact: `Tab` recorded `set_focused` but its
paint never read the flag, and `Button`/`MenuItem` only armed keyboard
activation. The target failures had no WCAG exception to lean on (a
standalone link is not inline text, tabs sit edge to edge, and the two
steppers are discrete targets whose 24 px circles would overlap).

The two findings share one cause: the widgets' paint and their hit geometry
were allowed to drift from the contract the a11y tree already announced.
M284 closes them at the widget seam, where the pixels and the pointer math
both live.

## Decision

**Every focusable control paints an indicator its own fill cannot hide.**
The eight controls that already painted one keep their shape (an accent
outline or underline). The three that painted nothing gain an inset ring:
`paint_focus_ring` draws a 2 px outline one pixel inside the bounds, so
every ring pixel sits on the control's fill rather than straddling the
page. The ring color is chosen for that fill — the on-accent role on the
accent-filled button, the accent role on the panel-backed menu entry and
the surface-backed tab. `Button` and `MenuItem` gain the `focused` flag
their paint now reads; `Tab`'s stored flag is finally read.

**The indicator is measured, not assumed.** The suite renders each
focusable control twice through the real pipeline (unfocused, then focused
through `request_focus`) and takes the best same-pixel contrast between the
frames — the WCAG 2.4.13 focus-appearance measure. Every control clears
3:1; the lowest is 3.85:1 (checkbox, radio, switch) and the new rings are
4.78–5.17:1. A control that painted fewer than 16 changed pixels fails too:
one hairline is not an indicator.

**The hit target is the painted target.** `Link` and `Tab` grow from 22 to
24 px tall by raising the text floor in their intrinsic size
(`max(20) + 4`), not by adding invisible padding. The `SpinButton` field
band grows to 50 px so each stacked stepper is 24×24; `stepper_at` and the
paint share the same constants, and the suite probes all four corners of
each painted stepper through the pointer funnel, so a larger invisible hit
region would be caught. Every interactive widget's laid-out region now
clears 24×24.

**No exception is recorded.** All six failures were fixed rather than
exempted, so the exception list is empty; the suite asserts it.

**One snapshot is re-blessed.** `spin_button.png` (the M128 frame) is the
only blessed frame whose widget changed: the taller field band moves the
steppers and the value word. It was blessed with `ALACER_BLESS=1` for that
scenario only. No other blessed frame contains a focused button, tab, link
or menu entry, and the unfocused button paint is unchanged.

## Consequences

- The WCAG matrix's 2.4.7 and 2.5.8 columns are all-pass for the ten
  focusable elements; the summary drops from 14 failures to 8.
- A new focusable widget must paint a >= 3:1 indicator and clear 24×24, or
  the m284 suite is red; a target-size exception has to be argued here
  first (the suite pins the list to this ADR's).
- **Not done here.** The seven `border`-contrast failures stay accepted:
  they are visual-canon changes (the four proposed token edits re-bless
  the corpus), outside this focus/target slice; the shipped remedy is the
  high-contrast palette variant. `List`'s keyboard scroll is still open.
- **UNVERIFIED with a live AT** (no screen reader was run for this cut):
  the indicator and geometry are verified headlessly through the real
  pipeline and raster, not with VoiceOver/NVDA/Orca (M282/M283).
