# ADR-0239: M271 scope — disclosure and accordion, and the tab strip's roving

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M271
- **Inputs:** ADR-0206 (the M251 timeline and its reduced-motion policy), ADR-0114 (the expanded tier), ADR-0131 (the tab tier), ADR-0193 (the frozen extension contract), ADR-0083 (the reduced-motion fact), A1 (one invalidation currency), A7 (the idle contract)
- **Companion suite:** `crates/alacer-testing/tests/m271_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/disclosure.rs`

## Context

The tree has carried the expanded word since M110 (ADR-0114) and the
tab's selected word since M127 (ADR-0131), but no widget spoke the
disclosure pattern: an app wiring a details/summary, a FAQ, or a
settings section reached for a button beside a bare column and
re-derived the open state in its own handler. The tab strip had the
member, the strip, and the pane, but no roving rule: every tab was its
own tab stop, so Tab walked all of them instead of landing on the strip
once. And the M251 timeline (ADR-0206) had a reduced-motion policy no
widget honored yet.

## Decision

### The disclosure contract

`Disclosure` is the header control. Its role is `Role::Disclosure`,
mapped to AccessKit's `DisclosureTriangle`; its name is the header text;
its `expanded()` is the M110 word (`Some(false)` or `Some(true)`, never
the absence). It is focusable on its own and answers:

- **Enter / Space** toggle it;
- **Right** opens it, **Left** closes it;
- the pointer's Up toggles it, the Down arms focus;
- the AccessKit default press toggles it.

A door that moved the state requests `PAINT | A11Y` (the region's
geometry adds `LAYOUT`) and fires the toggle handler; a redundant ask is
consumed and moves nothing (the M21 idle frame). The content region is
the app's to mount: the view reads `is_expanded()` and mounts or removes
the children, the presence rule of §6.2. `DisclosurePanel` is the region
widget; it is a named `Role::Region`. The relation word `labelled_by` is
not in the frozen extension contract (M188, ADR-0193), so the tree carries
the labelling as the region's name: the panel's accessible name is the
header's text.

### The accordion contract

`Accordion` is the named group, `Role::Accordion` (AccessKit spells no
accordion role; the word maps onto AccessKit's `Group`, the set the
members sit in). It is the group's one tab stop. Members register with a
shared `AccordionHandle` by index and read the handle for their expanded
word, so there is one state, never a second copy per member.

The policy is explicit and documented: `AccordionPolicy::Multi` (the
default) keeps several open; `AccordionPolicy::Single` closes every other
member when one opens. Inside the group:

- **Up / Down** move the active header, clamped (no wrap);
- **Home / End** jump to the first and last header;
- **Enter / Space** toggle the active header;
- **Right** opens it, **Left** closes it.

The active header is the `aria-activedescendant` shape: the group holds
the focus and the handle names the header the keys stand on. The frozen
tree has no active-descendant node word (M188, ADR-0193), so the handle
is that fact, exactly as the combo box's active option is.

### The tabs roving rule

A `TabList` holding a `TabStripHandle` is one tab stop; without a handle
it is the plain layout it always was. The tabs register by index. While
the strip is focused:

- **Left / Right** move the active page, clamped (no wrap);
- **Home / End** jump to the ends;
- the active page becomes the selection (automatic activation), and
  Enter/Space select it redundantly.

The tabs' `selected()` reads the handle, so the selection is one fact.
This is the composite-widget shape (the active-descendant pattern), not
per-tab roving tabindex: a widget cannot move the focus to a sibling (the
focus doors are the pipeline's), and the frozen tree has no node word for
the active descendant. The strip holding the focus is the honest
structure the vocabulary supports today.

### The reduced-motion policy

Both motions are the M251 timeline (ADR-0206). `Disclosure` owns one for
its expand/collapse geometry; `Tab` owns one for its selected underline.
Their `tick_with_reduced_motion(clock, reduced)` doors take the OS fact
the paint pass resolved (`PaintCtx::reduced_motion`). When it is on, the
motion completes at once at its end value, requests its one mask, and
counts **zero intermediate frames** (`animation_frames` /
`indicator_frames` stay put). The fact is consulted per frame, so flipping
it mid-motion completes on the next tick. The motion is skipped, not
slowed.

## Consequences

- The vocabulary gains `Disclosure`, `Accordion` and the two handles;
  `Role` gains the two words; the a11y sink maps them in one branch each.
- A group's policy and a strip's selection are handle facts, so an app
  reads them without reaching into widgets.
- The content mount/unmount stays the app's wiring (A1): the widget names
  the state, the view decides presence.
- **Not done here.** No `labelled_by` relation word (M188 freezes the
  extension contract; the region carries the header's name instead); no
  per-tab `on_select` handler inside a strip (the handle is the selection
  source); no true per-tab focus roving (a widget cannot move focus to a
  sibling; the strip is the composite tab stop); no content-height
  animation (the geometry tween is exposed as progress, the view applies
  it); no bench (the row names no corpus case).
