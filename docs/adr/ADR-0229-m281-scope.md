# ADR-0229: M281 scope — the accessibility statement and the author template

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M281 — EN 301 549 / Section 508 statement plus an app-author template
- **Builds on:** ADR-0208 (M280, the WCAG 2.2 AA matrix) and ADR-0217 (M284, focus and target findings)
- **Companion docs:** `docs/production/a11y/statement.md`, `docs/production/a11y/statement-template.md`, `docs/book/src/accessibility/statement.md`
- **Companion suite:** `crates/alacer-testing/tests/m281_exit_criteria.rs`

## Decision

M280 produced the evidence: a per-widget WCAG 2.2 AA matrix with four
verdicts and a pinned set of accepted contrast failures. M284 re-checked it
and closed the focus-visible and target-size findings. What was missing was
the public claim and the second audience. A procurement reviewer asks
"which EN 301 549 and Section 508 clauses does this product meet?", and an
app author asks "what do I write about *my* app?". M281 answers both with
documents, not code:

- **`statement.md`** is the framework's statement. It maps every criterion
  in M280's matrix to its EN 301 549 v3.2.1 clause and to the Revised
  Section 508 clause, states a conformance status from a fixed vocabulary,
  lists the honest failures, the method, the unassessed legs, the contact
  route, and the date/version.
- **`statement-template.md`** is the author's fill-in form, one section per
  required field with instructions and examples, pointing at the M289
  checklist.
- **The book chapter** links both.

The statement is an **engineering statement, not a certification**. It
says what was assessed and what was not. It is not a VPAT and carries no
legal claim.

**The clause mapping is the substance.** Which EN clauses apply is decided
by the kind of product Alacer is:

- Alacer is software, so EN 301 549 **clause 11** applies (and clause 12
  for documentation). Clauses 9 (web), 10 (non-web documents), 13
  (relay/emergency) and 14 (hardware) do not, each with its reason.
- EN 301 549 v3.2.1 is built on WCAG 2.1 AA, so the two WCAG 2.2 criteria
  (2.4.11, 2.5.8) have no direct clause. Their rows name the nearest
  related clause and say the mapping is voluntary. That is recorded, not
  hidden.
- Section 508 Chapter 5 does not adopt WCAG for the software UI; it
  requires accessibility services (502.3) and leaves visual criteria to
  the Chapter 3 backstop and to documentation (602.3). So the Section 508
  column cites 502.3.x per criterion, plus 302.x where no Chapter 5
  requirement exists. This difference from EN 301 549 is stated in the
  document.

**The status vocabulary** is `Supports`, `Partially supports`, `Does not
support`, `Not applicable`, `Not assessed`. `Not assessed` is not a pass:
1.4.12 is `Not assessed` because a native toolkit has no text-spacing
override channel and no manual audit has been done, and live-AT
presentation is named as unassessed in the basis of every criterion it
touches.

**The known limitations** are the ones the matrix already records: 1.4.11
non-text contrast (the `border` token at 1.37-1.48:1, the menu surface at
1.08:1), 1.4.3 muted text at 4.40:1, 2.1.1 `List` without keyboard scroll,
1.4.12 unassessed, live AT pending, app-owned paint out of scope, platform
adapters unverified end to end, and EN 11.7 / 508 503.2 user preferences
not implemented.

The exit suite checks the document's *shape* rather than its prose: it
parses the nine criteria out of M280's matrix, requires a conformance row
and a vocabulary status for each, requires an EN clause and a Section 508
clause per row, requires every template field, and requires the book
chapter in `SUMMARY.md`. A criterion added to the matrix without a row in
the statement fails the suite.

## Consequences

- A procurement reviewer can follow one criterion from the WCAG matrix to
  its EN and 508 clauses, its status and its evidence.
- An app author has a form that cannot be filled with a vague claim: each
  field has an instruction, an example and an allowed status vocabulary.
- The statement ages honestly: it names its version, date, commit and the
  milestones that will revise it (M282/M283 live AT, the contrast and
  keyboard fixes, the preference hooks).
- A new WCAG matrix row is a coordinated docs change by construction: the
  M281 suite fails until the statement names it.
- **Not done here.** No live AT session; no certification or third-party
  audit; no change to the contrast canon, the keyboard handler or the
  palette (those belong to their own milestones); no Section 508 VPAT
  form; no legal review.
- **UNVERIFIED:** live screen-reader behaviour (VoiceOver, NVDA, Orca),
  the manual text-spacing audit, and real platform AT adapters end to end.
  The statement says so in every place it matters.
