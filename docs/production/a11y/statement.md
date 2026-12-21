# Accessibility statement

|                       |                                                                                     |
| --------------------- | ----------------------------------------------------------------------------------- |
| **Document version**  | 1.0                                                                                 |
| **Date**              | 21 December 2026                                                                    |
| **Applies to**        | the Alacer toolkit, workspace version 0.17.0 (branch `m281-508`, commit `14bce262`) |
| **Milestone**         | M281 (ADR-0229)                                                                     |
| **Conformance basis** | [WCAG 2.2 AA mapping](wcag.md) (M280, ADR-0208; findings re-checked at M284)         |
| **Author template**   | [statement-template.md](statement-template.md) for applications built on Alacer      |
| **Feedback**          | <https://github.com/elcoosp/alacer/issues> (placeholder; see [Feedback](#feedback-and-contact)) |

> **This is an engineering statement, not a certification.** It records what
> was assessed, how, and what was not. It is not a VPAT, not a legal
> declaration of conformity, and not a substitute for an audit by an
> accessibility professional. No live assistive technology has been run at
> the date above.

## What this statement covers

Alacer is a Rust GUI framework: a widget toolkit, a layout and paint
pipeline, an accessibility tree, and an AccessKit adapter. It is not a
finished application. This statement covers:

- the toolkit's registered widget set (43 elements, the same set the
  [WCAG 2.2 AA mapping](wcag.md) measures);
- the accessibility tree and action tier the toolkit exposes to assistive
  technology (AT);
- the project's own documentation in this repository.

It does **not** cover:

- applications built with Alacer. Their authors own their roles, names,
  states, keyboard paths, palette, copy, and platform packaging; the
  [template](statement-template.md) is for them;
- content an application paints into `Canvas` or supplies as `Image`
  pixels: the toolkit cannot judge app-owned paint;
- screen readers, operating-system accessibility APIs, or browser
  user agents themselves;
- the physical hardware or the operating systems Alacer runs on.

## Standards and the clauses that apply

The WCAG matrix is the common basis, but the two procurement standards
reach it differently. One applies WCAG to software directly; the other
mostly applies it to documentation and leaves the software interface to
its own accessibility-services chapter.

### WCAG 2.2 AA

Nine success criteria are mapped in [wcag.md](wcag.md), each with a
per-widget verdict. Criteria with no toolkit meaning (1.2.x time-based
media, 1.3.x relationships beyond the accessibility tree, 1.4.1-1.4.9
presentation, 2.2.x timing, 3.x predictability) are out of scope of that
matrix for the reasons it gives; the tree tiers they partly touch are
covered by their own milestones.

### EN 301 549 v3.2.1 (Europe)

Alacer is **software**, so clause **11 (Software)** applies, together with
clause **12 (Documentation and support services)** for this document and
the guide.

| Clause | Applies? | Reason |
| --- | --- | --- |
| 11 Software | **yes** | the toolkit is software with a user interface; 11.1-11.4 carry the WCAG 2.1 AA requirements, 11.5 the interoperability with assistive technology, 11.6 the documented accessibility usage, 11.7 user preferences and 11.8 authoring tools |
| 12 Documentation and support services | **yes** | the project ships documentation; 12.1 covers product documentation, 12.2 support services |
| 9 Web | no | Alacer is not web content; the book is documentation, not the product's only interface |
| 10 Non-web documents | no | Alacer is not a document format or a document viewer |
| 13 ICT providing relay or emergency service access | no | the toolkit provides neither |
| 14 Hardware | no | the toolkit is software only |

Two honesty notes on the version. EN 301 549 v3.2.1 is built on **WCAG
2.1 AA**, while this project targets WCAG 2.2 AA. The two WCAG 2.2
criteria in the matrix (2.4.11 Focus Not Obscured, 2.5.8 Target Size) have
no direct clause in v3.2.1; the rows below name the nearest related clause
and mark the mapping as voluntary. Clause 11.7 (user preferences) is not
yet implemented, and 11.8 (authoring tools) does not apply: Alacer is not
an authoring tool for content.

### Revised Section 508 (United States, 36 CFR 1194)

Alacer is software, so **Chapter 5 (Software)** applies: 502
(interoperability with AT) and 503 (applications). **Chapter 6** applies
to the documentation. Chapter 3 (functional performance criteria) is the
backstop when a technical requirement does not address a disability.

| Clause | Applies? | Reason |
| --- | --- | --- |
| 501.1 Scope, 502 Interoperability with AT, 503 Applications | **yes** | the toolkit is software with a user interface |
| 502.3 Accessibility services (502.3.1-502.3.14) | **yes** | the object information, actions, focus and event routes the AT consumes |
| 503.2 User preferences | **yes, open** | the platform preference hooks are not yet implemented |
| 503.4 User controls for captions and audio description | no | the toolkit ships no time-based media player |
| 602 Support documentation (602.2, 602.3, 602.4) | **yes** | 602.3 requires WCAG 2.0 AA for electronic documentation; this statement and the book are the documentation under assessment |
| Chapter 3 functional performance criteria (302.1-302.9) | **yes, as backstop** | cited per row where Chapter 5 has no direct requirement |
| Chapters 2 (hardware), 4 (authoring tools), 7 (ICT support) | no | no hardware, no authoring tool, no ICT support service is supplied |

The important difference: Section 508 Chapter 5 does **not** adopt WCAG for
the software user interface. It requires accessibility services (502.3) and
leaves the visual criteria to the functional-performance backstop and to
documentation (602.3). EN 301 549 clause 11 does adopt WCAG for software.
That is why the WCAG matrix is mapped, per criterion, to both.

## Conformance status

**Overall: partially conforms.** The toolkit is fully assessed only where
the evidence is headless. It does not fully conform to WCAG 2.2 AA, and it
has not been assessed with a live screen reader.

The status vocabulary is fixed:

| Status | Meaning |
| --- | --- |
| `Supports` | the assessed widget set meets the criterion, with the evidence named |
| `Partially supports` | some widgets or canon pairs meet it and some do not; the failures are listed |
| `Does not support` | no assessed widget meets it |
| `Not applicable` | the criterion has no meaning for the assessed scope |
| `Not assessed` | the toolkit cannot judge it headlessly and no manual or live-AT audit has been done |

`Not assessed` is not a soft pass. Every criterion that needs a screen
reader or a human is `Not assessed` or is marked as such in its basis.

<!-- conformance:start -->
| WCAG | Status | EN 301 549 v3.2.1 | Revised Section 508 | Basis |
| --- | --- | --- | --- | --- |
| 1.4.3 | Partially supports | 11.1.4.3 Contrast (Minimum) | 502.3.8 Text; 602.3 (documentation) | 16 widget rows pass; `text_muted` on surface is 4.40:1 (below 4.5:1), accepted with a proposed fix; disabled text is exempt as inactive |
| 1.4.11 | Partially supports | 11.1.4.11 Non-text Contrast | 502.3.1 Object Information; 302.2 With Limited Vision | 4 widget rows pass; 7 fail on the `border` token (1.37-1.48:1) and the menu surface (1.08:1) |
| 2.4.7 | Supports | 11.2.4.7 Focus Visible | 502.3.12 Focus Cursor; 502.3.13 Modification of Focus Cursor | all 10 focusable controls paint an indicator at 3.85:1 or better after M284; live AT not assessed |
| 2.4.11 | Supports | no direct clause (v3.2.1 is WCAG 2.1); nearest 11.2.4.7 Focus Visible | 502.3.12 Focus Cursor | every focus candidate passes the headless check after M284 |
| 2.5.8 | Supports | no direct clause (v3.2.1 is WCAG 2.1); nearest 11.2.5.1 Pointer Gestures | 302.7 With Limited Manipulation | all 10 mountable controls measure at least 24x24 after M284 |
| 1.4.10 | Supports | 11.1.4.10 Reflow | 302.2 With Limited Vision | 35 widget rows pass; data tables use the criterion's own exception and scroll containers scroll by design |
| 1.4.12 | Not assessed | 11.1.4.12 Text Spacing | 302.2 With Limited Vision | 16 rows unverified: a native toolkit has no user text-spacing override channel; a manual audit is pending |
| 2.1.1 | Partially supports | 11.2.1.1 Keyboard (11.2.1.1.1 open functionality) | 502.3.11 Actions on Objects; 302.7 With Limited Manipulation | 10 widget rows pass; `List` has no keyboard scroll handler (pointer, wheel and the a11y scroll action only) |
| 4.1.2 | Supports | 11.4.1.2 Name, Role, Value (11.4.1.2.1 open functionality); 11.5.2 Accessibility Services | 502.3.1 Object Information; 502.3.6 Label Relationships; 502.3.7 Hierarchical Relationships; 502.3.14 Event Notification | 41 widget rows pass and 2 are decoration; the tree and AccessKit sink carry role, name, state and actions; how a live AT presents them is not assessed |
<!-- conformance:end -->

The per-widget verdicts behind each row are in [wcag.md](wcag.md), which
also pins the four accepted contrast failures by name.

## Known limitations

These are the honest failures and open gaps at the date of this statement.
Each names the record or the milestone that tracks it.

- **Non-text contrast (1.4.11).** The decorative `border` token is used for
  meaningful boundaries (checkbox, radio, switch, slider, spin button, text
  input) at 1.37-1.48:1, and the menu popup surface is 1.08:1. A
  `border_strong` role and a popup outline are proposed in [wcag.md](wcag.md)
  and ADR-0208; M284 (ADR-0217) left them accepted because they move the
  visual canon, and the shipped remedy is the high-contrast palette variant
  (M285).
- **Muted text contrast (1.4.3).** `text_muted` on surface is 4.40:1. The
  proposed value is 95,110,132. Disabled labels at 3.21:1 are exempt as
  inactive components.
- **Keyboard scrolling (2.1.1).** `List` scrolls by pointer wheel and by the
  accessibility scroll action, but has no keyboard scroll handler.
- **Text spacing (1.4.12).** Not assessed. A native toolkit has no user
  stylesheet; the audit needs injected letter, word and line spacing and a
  human layout review.
- **Live assistive technology.** VoiceOver, NVDA and Orca sessions are
  planned in M282/M283 and have not been recorded. The headless AT loop
  (`alacer_testing::at_loop`) is the regression proxy, not a substitute for
  a live session.
- **App-owned paint.** `Canvas` and `Image` content is judged by the
  application, not the toolkit.
- **Platform adapters.** The AccessKit mapping is unit-tested per platform
  vocabulary; real platform screen-reader behaviour on macOS, Windows and
  Linux is unverified.
- **Documentation read by AT.** The book and this statement are assessed for
  links and structure; their presentation in a screen reader is not
  assessed.
- **User preferences (EN 11.7 / 508 503.2).** Not yet implemented.

## Assessment method

What was done:

- **Contrast.** Every canon foreground/background pair is measured from
  `ThemeTokens::COMFORTABLE.color` with the WCAG relative-luminance
  formula in `alacer_testing::wcag`; the G25 suite pins required pairs and
  the accepted-failure set.
- **Target size.** Every mountable control is laid out through the real
  headless pipeline and measured; the painted hit region is probed through
  the pointer funnel.
- **Focus visible.** Each focusable control is rendered unfocused and
  focused through the pipeline's own `request_focus` door, and the best
  same-pixel contrast and changed-pixel count are measured.
- **Name, role, value and actions.** Asserted through the accessibility
  tree and the AccessKit sink, never through widget internals; the action
  word is pinned to the door's answers.
- **Reflow.** Widgets are mounted at the narrow width and checked for
  two-dimensional overflow.
- **Keyboard.** Code-path review plus the keyboard monkey in
  `MonkeyMode::Keyboard` (M286).

What was **not** done:

- no live screen-reader session (VoiceOver, NVDA, Orca);
- no manual text-spacing or zoom audit;
- no third-party accessibility audit or certification;
- no assessment of app-owned canvas/image content, of applications built on
  Alacer, or of real platform AT adapters end to end;
- no user study, and no cognitive-disability or speech-input assessment.

The evidence is reproducible: `cargo test -p alacer-testing --test
m280_exit_criteria` (G25), `--test m284_exit_criteria`,
`--test m289_exit_criteria`, and `--test m281_exit_criteria` (this
statement's own structure and coverage).

## Feedback and contact

Report an accessibility barrier, a wrong claim in this statement, or a
missing clause at the project issue tracker:

<https://github.com/elcoosp/alacer/issues>

This link is a **placeholder**: the repository's public issue tracker is
the intended route, and the address must be confirmed before this statement
is published. Please include the widget or page, the AT and its version,
the operating system, and what you expected to happen. We aim to acknowledge
accessibility reports within five working days.

## Date, version and review

- Statement version 1.0, dated 21 December 2026.
- It describes the toolkit at workspace version 0.17.0, commit
  `14bce262`, branch `m281-508`.
- It will be revised when M282/M283 record live AT sessions, when the
  contrast and keyboard findings are fixed, and when the user-preference
  hooks land. Until then the conformance status above is the current one.

## Related documents

- [WCAG 2.2 AA mapping](wcag.md) (M280, ADR-0208; M284, ADR-0217)
- [The accessibility guide for app authors](../a11y-guide.md) (M289) and
  its release checklist
- [Accessibility statement template for app authors](statement-template.md)
- [The book chapter](../../book/src/accessibility/statement.md)
- [Scope ADR](../../adr/ADR-0229-m281-scope.md)
