# WCAG 2.2 AA mapping

- **Milestone:** M280 (ADR-0208)
- **Gate:** G25 — contrast and target size (`cargo test -p alacer-testing --test m280_exit_criteria`)
- **Code:** `alacer_testing::wcag` (contrast math, pair table, widget matrix, target-size audit)
- **Widget set:** the 43 elements `alacer_widgets::default_registry` registers
- **Status:** the mapping is complete; the remaining failures the audit found are recorded below with their tracking milestone. M284 (ADR-0217) closed the focus-visible and target-size findings; the border-contrast and keyboard ones remain. Nothing is marked `pass` by default.

## What this document maps

WCAG 2.2 is written for web content; this document maps the Level AA
success criteria that have a meaning for a desktop GUI toolkit and records,
per widget, whether the toolkit meets it. Nine criteria are mapped:

| ID | Criterion | What it asks of a widget |
| --- | --- | --- |
| 1.4.3 | Contrast (Minimum) | text and images of text reach 4.5:1 against their background |
| 1.4.11 | Non-text Contrast | component boundaries, states and meaningful graphics reach 3:1 |
| 2.4.7 | Focus Visible | a keyboard-focused widget shows a visible focus indicator |
| 2.4.11 | Focus Not Obscured (Minimum) | the focused widget is not entirely hidden by other content |
| 2.5.8 | Target Size (Minimum) | pointer targets are at least 24×24 logical pixels |
| 1.4.10 | Reflow | content re-wraps at 320 px without two-dimensional scrolling |
| 1.4.12 | Text Spacing | content survives user text-spacing overrides |
| 2.1.1 | Keyboard | all functionality is operable through a keyboard interface |
| 4.1.2 | Name, Role, Value | name, role and state are exposed to assistive technology |

Criteria with no toolkit meaning (1.2.x time-based media, 1.3.x
relationships beyond the a11y tree, 1.4.1–1.4.9 presentation, 2.2.x timing,
3.x predictability) are out of scope of this matrix; the a11y tree tiers
they partly touch are covered by their own milestones.

## Verdict vocabulary

| Code | Verdict | Meaning |
| --- | --- | --- |
| `P` | `Pass` | met, with the evidence named in this document |
| `F` | `Fail(reason)` | not met; the reason says what fails and the findings section names the tracking milestone |
| `N` | `NotApplicable(reason)` | the criterion has no meaning for this widget; the reason says why |
| `U` | `Unverified(reason)` | the toolkit cannot judge it headlessly; the reason names the missing evidence (a live AT or a manual audit) |

`U` is the honest fourth verdict, not a soft pass: every criterion that
needs a screen reader or a human is `U`, never `P`.

## Summary

Counts over the 43 matrix rows:

| Criterion | Pass | Fail | N/A | Unverified |
| --- | --- | --- | --- | --- |
| 1.4.3 Contrast (Minimum) | 16 | 0 | 27 | 0 |
| 1.4.11 Non-text Contrast | 4 | 7 | 32 | 0 |
| 2.4.7 Focus Visible | 10 | 0 | 33 | 0 |
| 2.4.11 Focus Not Obscured | 10 | 0 | 33 | 0 |
| 2.5.8 Target Size (Minimum) | 10 | 0 | 33 | 0 |
| 1.4.10 Reflow | 35 | 0 | 8 | 0 |
| 1.4.12 Text Spacing | 0 | 0 | 27 | 16 |
| 2.1.1 Keyboard | 10 | 1 | 32 | 0 |
| 4.1.2 Name, Role, Value | 41 | 0 | 2 | 0 |

The 8 remaining failures are two root causes, both recorded in the
findings section: the `border` token's low contrast (7), plus the list's
missing keyboard scroll (1). M284 closed the other two root causes in
place: every focusable widget now paints a focus indicator (3 fixed) and
every interactive target is at least 24×24 (3 fixed).

## Contrast audit

Every foreground/background pair the canon paints, measured from
`ThemeTokens::COMFORTABLE.color` by `alacer_testing::wcag`:

| Pair | Kind | Ratio | AA minimum | Status |
| --- | --- | --- | --- | --- |
| text on surface | text | 16.51:1 | 4.5:1 | pass |
| text on panel | text | 17.85:1 | 4.5:1 | pass |
| muted text on panel | text | 4.76:1 | 4.5:1 | pass |
| muted text on surface | text | 4.40:1 | 4.5:1 | **fail** (accepted, proposed fix) |
| on-accent text on accent | text | 5.17:1 | 4.5:1 | pass |
| on-accent text on accent-pressed | text | 6.70:1 | 4.5:1 | pass |
| accent text on surface | text | 4.78:1 | 4.5:1 | pass |
| text on selection | text | 11.65:1 | 4.5:1 | pass |
| disabled label on disabled fill | text | 3.21:1 | 4.5:1 | exempt (inactive component) |
| accent fill on surface | non-text | 4.78:1 | 3:1 | pass |
| accent outline on panel | non-text | 5.17:1 | 3:1 | pass |
| light indicator on accent | non-text | 5.17:1 | 3:1 | pass |
| border outline on surface | non-text | 1.37:1 | 3:1 | **fail** (accepted, proposed fix) |
| border outline on panel | non-text | 1.48:1 | 3:1 | **fail** (accepted, proposed fix) |
| menu surface on window surface | non-text | 1.08:1 | 3:1 | **fail** (accepted, proposed fix) |

The G25 gate fails if any `Required` pair drops below its minimum, and
pins the four accepted failures by name so a fifth cannot appear silently.

### Proposed contrast fixes (not applied)

Every failure is a change to the visual canon: the values are
snapshot-blessed, so applying them re-blesses the corpus. They are proposed
here and in ADR-0208, and M284 owns the decision.

| Change | Before | After (proposed) | Before ratio | After ratio |
| --- | --- | --- | --- | --- |
| `text_muted` | `100,116,139` | `95,110,132` | 4.40:1 on surface | 4.79:1 on surface (5.19:1 on panel) |
| new `border_strong` role for interactive outlines | none (`border` `203,213,225`) | `113,128,148` | 1.37:1 on surface, 1.48:1 on panel | 3.72:1 on surface, 4.02:1 on panel |
| menu popup outline | none | `border_strong`, 1 px | 1.08:1 (surface on surface) | 3.72:1 |

`border` stays the decorative hairline token; only boundaries that carry
meaning (an input's outline, an unchecked box, an off switch, a menu) move
to `border_strong`. `text_muted` is used for enabled text too (placeholders,
table headers), so its 0.10 miss is a genuine AA failure, not a disabled
exemption.

M284 (ADR-0217) keeps these four as accepted: they are visual-canon changes,
not the focus/target slice this milestone owns, and the remedy that shipped
without moving the canon is the high-contrast palette variant (M285). The
G25 pin above is unchanged.

## Focus indicator audit (2.4.7)

M284 measures each focusable control by rendering it twice through the
headless harness — unfocused, then focused through the pipeline's real
`request_focus` door — and taking the best same-pixel contrast between the
two frames. That is the WCAG 2.4.13 focus-appearance measure: the indicator
against the pixels it replaced. The `m284_exit_criteria` suite re-runs the
measurement and fails any widget below 3:1 or with fewer than 16 changed
pixels.

| Element | Indicator | Ratio |
| --- | --- | --- |
| `button` | inset 2 px ring, on-accent on accent | 5.17:1 |
| `text_input` | 2 px accent field outline + caret | 5.17:1 |
| `checkbox` | 2 px accent box outline | 3.85:1 |
| `slider` | 2 px thumb outline | 4.89:1 |
| `radio` | 2 px accent ring outline | 3.85:1 |
| `link` | 2 px accent underline | 4.78:1 |
| `tab` | inset 2 px accent ring | 4.78:1 |
| `spin_button` | 2 px stepper outlines | 5.29:1 |
| `switch` | 2 px accent track outline | 3.85:1 |
| `menu_item` | inset 2 px accent ring | 5.17:1 |

No focus-indicator exception remains. The three controls M280 found painting
nothing (`button`, `tab`, `menu_item`) now paint an inset ring: inset one
pixel so every ring pixel sits on the control's own fill, and colored for
that fill (the on-accent role on the accent-filled button, the accent role
on the panel- and surface-backed entry and tab).

## Widget matrix

One row per registry element; columns are the nine criteria in the order
of the table above. The rows are generated from `alacer_testing::wcag::MATRIX`
and the G25 suite checks that the doc and the code name the same elements.

<!-- matrix:start -->
| element | 1.4.3 Contrast (Minimum) | 1.4.11 Non-text Contrast | 2.4.7 Focus Visible | 2.4.11 Focus Not Obscured (Minimum) | 2.5.8 Target Size (Minimum) | 1.4.10 Reflow | 1.4.12 Text Spacing | 2.1.1 Keyboard | 4.1.2 Name, Role, Value |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `label` | P | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | N: no user-operable functionality | P |
| `button` | P | P | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `accordion` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | P | P |
| `disclosure` | P | P | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `spinner` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `toast_host` | P | P | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `auto_complete` | P | P | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `combo_box` | P | P | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `column` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `row` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `spacer` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | N: decoration: no name or value to expose |
| `panel` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | N: decoration: no name or value to expose |
| `list` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: scroll container: the whole area is the target | N: scroll container: content scrolls vertically by design | N: no text block of its own | F: no keyboard scroll handler: scrolling is pointer, wheel and a11y action only | P |
| `checkbox` | P | F: the unchecked box outline is border on surface, 1.37:1 | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `text_input` | P | F: the field outline is border on panel, 1.48:1 | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `table` | N: paints no text of its own | N: decoration: no name or value to expose | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | N: two-dimensional data table: 1.4.10's exception | N: no text block of its own | N: no user-operable functionality | P |
| `table_row` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | N: two-dimensional data table: 1.4.10's exception | N: no text block of its own | N: no user-operable functionality | P |
| `table_cell` | P | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | N: two-dimensional data table: 1.4.10's exception | U: no user text-spacing override channel in a native toolkit; needs a manual audit | N: no user-operable functionality | P |
| `column_header` | P | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | N: two-dimensional data table: 1.4.10's exception | U: no user text-spacing override channel in a native toolkit; needs a manual audit | N: no user-operable functionality | P |
| `slider` | P | F: the track rail is border on surface, 1.37:1 | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `progress` | P | N: the track is decorative: the reading is printed and announced | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | N: no user-operable functionality | P |
| `meter` | P | N: the rail is decorative: the reading is printed and announced | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | N: no user-operable functionality | P |
| `canvas` | N: app-owned paint: the toolkit cannot judge the content | N: app-owned paint: the toolkit cannot judge the content | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | N: app-owned size | N: no text block of its own | N: no user-operable functionality | P |
| `radio` | P | F: the ring outline is border on surface, 1.37:1 | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `radio_group` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `link` | P | P | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `heading` | P | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | N: no user-operable functionality | P |
| `tab` | P | P | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `tab_list` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `spin_button` | P | F: the field outline is border on surface, 1.37:1 | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `toolbar` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `switch` | P | F: the track outline is border on surface, 1.37:1; the off track is panel on surface, 1.08:1 | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `tab_panel` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `dialog` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `tree` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | N: scroll container: content scrolls vertically by design | N: no text block of its own | N: no user-operable functionality | P |
| `tree_item` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | N: scroll container: content scrolls vertically by design | N: no text block of its own | N: no user-operable functionality | P |
| `tooltip` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `menu_bar` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `menu` | N: paints no text of its own | F: the popup surface is panel on surface, 1.08:1 with no outline | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `menu_item` | P | P | P | P | P | P | U: no user text-spacing override channel in a native toolkit; needs a manual audit | P | P |
| `image` | N: app-owned paint: the toolkit cannot judge the content | N: app-owned paint: the toolkit cannot judge the content | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `banner` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `navigation` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `main` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `content_info` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `complementary` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `form` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `region` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
| `search` | N: paints no text of its own | N: paints no non-text indicator or boundary | N: not a focus candidate | N: not a focus candidate: nothing to keep unobscured | N: not a pointer target | P | N: no text block of its own | N: no user-operable functionality | P |
<!-- matrix:end -->

### Reading the failures

- **`border` contrast (1.4.11, 7 rows).** Checkbox, radio, switch,
  slider, spin button, text input and menu paint a boundary or state with
  `border` at 1.37–1.48:1, or a popup surface at 1.08:1. The proposed
  `border_strong` role and popup outline are above; M284 leaves them
  accepted (ADR-0217), the high-contrast variant being the shipped remedy.
- **Keyboard (2.1.1, 1 row).** `List` scrolls by pointer wheel and by the
  accessibility scroll action, but has no keyboard scroll handler. Tracked
  to the scroll-keyboard work.

The focus-indicator and target-size findings M280 recorded here are closed:
see the focus audit above and the target audit below.

## Target size audit (2.5.8)

Measured by mounting each control through the headless harness (intrinsic
height as a column child, intrinsic width as a row child):

| Element | Part | Measured | Verdict |
| --- | --- | --- | --- |
| button | field | 60×40 | pass |
| text_input | field | 180×40 | pass |
| checkbox | field | 78×26 | pass |
| slider | field | 180×40 | pass |
| radio | field | 53×26 | pass |
| link | field | 38×24 | pass |
| tab | field | 36×24 | pass |
| spin_button | field | 180×74 | pass |
| spin_button | stepper | 24×24 | pass |
| switch | field | 77×28 | pass |
| menu_item | field | 64×36 | pass |

The gate re-measures the ten mountable controls and fails when a documented
verdict drifts. No exception remains: the three undersized targets M280
found were enlarged, not exempted. The spin button's steppers are also
probed through the pointer funnel at all four corners of their painted
24×24 rectangles (`m284_exit_criteria`), so the hit region is proven to be
the painted region, not a larger invisible one.

## Evidence, and what is unverified

Verified headlessly in this milestone:

- the contrast ratios (computed from the tokens, pinned by the G25 suite);
- the target sizes (measured through the layout pipeline);
- the absence or presence of focus indicators (the paint source and the
  focused-flag reads);
- the 4.1.2 exposure (the a11y tree carries role, name and state for every
  element; the AccessKit sink maps them).

Needs a human or a live AT (recorded as `U`, never `P`):

- **1.4.12 Text Spacing (16 rows).** A native toolkit has no user
  stylesheet or text-spacing override channel; the criterion needs a manual
  audit with an injected letter/word/line spacing and a layout review.
- **2.4.7 / 2.1.1 with real assistive technology.** The matrix judges the
  code paths and the harness, not VoiceOver/NVDA/Orca; those sessions are
  M282/M283.
- **4.1.2 with a live AT.** The tree and the sink are verified; how a
  screen reader presents them is not.

## G25 CI gate

The gate runs the exit suite; the workflow YAML is in ADR-0208 (the
milestone does not edit `.github/workflows/ci.yml`):

```yaml
  a11y-contrast:
    name: G25 a11y contrast & target size
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo test -p alacer-testing --test m280_exit_criteria
```

M284's suite (ADR-0217) rides the same gate:
`cargo test -p alacer-testing --test m284_exit_criteria`.
