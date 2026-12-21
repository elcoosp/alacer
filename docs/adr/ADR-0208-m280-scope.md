# ADR-0208: M280 scope — WCAG 2.2 AA is mapped per widget, and the contrast gate is the table's

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M280
- **Inputs:** ADR-0192 (M187: the theme token table), ADR-0161 (M156: the action tier), ADR-0079 (the theme seam), `docs/production/api-surface.md`
- **Companion suite:** `crates/alacer-testing/tests/m280_exit_criteria.rs`
- **Companion doc:** `docs/production/a11y/wcag.md`

## Context

Accessibility in Alacer was *constructed* milestone by milestone: every
widget carries a required role and name (ADR-5), the a11y tree exposes the
state tiers (M94–M156), the AccessKit sink maps them, and the headless
AT-loop suite drives the action tier. What nothing recorded was the
conformance story as a whole: which WCAG 2.2 AA criteria a desktop toolkit
actually answers, which widget answers which, and where the answer is
honestly "not yet".

Without that record, "AA conformant" would have been a claim assembled
from many local facts and checked by nobody. M280 is the mapping: one row
per registry element, one verdict per applicable criterion, and a gate that
makes the contrast and target-size verdicts executable rather than prose.

## Decision

**The matrix is data and the gate is a test.** `alacer_testing::wcag`
carries the contrast math, the pair table, the criterion vocabulary, and
`MATRIX`; `docs/production/a11y/wcag.md` is the published mapping. The G25
suite parses `alacer_widgets::registry.rs` and fails when the registry and
the matrix disagree, so a new element cannot land without a row.

**Nine criteria are mapped:** 1.4.3, 1.4.11, 2.4.7, 2.4.11, 2.5.8, 1.4.10,
1.4.12, 2.1.1, 4.1.2. The verdict vocabulary is closed: `Pass`,
`Fail(reason)`, `NotApplicable(reason)`, `Unverified(reason)`. The fourth is
deliberate — a criterion that needs a live AT or a human is never a pass by
default, and 16 text-spacing cells are `Unverified` for exactly that
reason.

**Contrast is computed from the tokens, not from a copy.** The pair table
reads `ThemeTokens::COMFORTABLE.color`, alpha-composites the translucent
selection first, and applies the WCAG relative-luminance formula. Every
`Required` pair meets AA (4.5:1 text, 3:1 non-text); one pair is `Exempt`
(inactive components); four are `AcceptedFailure`, pinned by name so a
fifth cannot appear silently.

**The audit found real failures, and none were silently fixed.** The
failures are:

| Root cause | Rows | Evidence |
| --- | --- | --- |
| `border` is 1.37:1 on surface, 1.48:1 on panel | 7 (1.4.11) | unchecked box, off switch, slider rail, spin-button outline, input outline, radio ring, menu surface 1.08:1 |
| no focus indicator painted | 3 (2.4.7) | `Button`, `Tab` (the flag is stored but unread), `MenuItem` |
| target under 24×24 | 3 (2.5.8) | `Link` 38×22, `Tab` 36×22, `SpinButton` steppers 18×10 |
| no keyboard scroll | 1 (2.1.1) | `List` scrolls by wheel and a11y action only |

The contrast fixes are **proposed, not applied**, because each changes the
snapshot-blessed visual canon:

| Change | Before | After (proposed) | Before → after |
| --- | --- | --- | --- |
| `text_muted` | `100,116,139` | `95,110,132` | 4.40:1 → 4.79:1 on surface |
| new `border_strong` for meaningful outlines | `border` `203,213,225` | `113,128,148` | 1.37/1.48:1 → 3.72/4.02:1 |
| menu popup outline | none | `border_strong` 1 px | 1.08:1 → 3.72:1 |

`border` remains the decorative hairline token. Applying any of these
re-blesses the corpus, so M284 ("focus-visible and hit-target audit ...
focus-ring contrast") owns the decision and the re-bless, not this slice.

**Target size exceptions are recorded, not excused.** The harness measures
each control (column child for height, row child for width); the gate
re-measures them and pins the undersized set to exactly the three above.
No WCAG 2.5.8 exception is claimed for any of them.

**The G25 gate** (the workflow change is not made here; `.github/workflows/ci.yml`
is out of scope for the milestone):

```yaml
  a11y-contrast:
    name: G25 a11y contrast & target size
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo test -p alacer-testing --test m280_exit_criteria
```

## Consequences

- "WCAG 2.2 AA" is now a per-widget record with a closed verdict
  vocabulary, not a claim assembled from local facts.
- A registry element without a matrix row fails the suite; a new contrast
  failure fails the gate; a new undersized target fails the pin.
- The four accepted contrast failures and the three target-size failures
  are visible debt with a named owner (M284), not invisible debt.
- **Not done here.** No palette value was changed and no corpus re-blessed;
  no focus ring was added; no target was enlarged; no keyboard scroll
  handler was added; text spacing is unverified pending a manual audit; and
  live-AT presentation (VoiceOver/NVDA/Orca) remains M282/M283's evidence,
  not this matrix's.
