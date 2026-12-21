# Accessibility statement

An accessibility statement says, in public, what your app supports, what it
does not, how it was assessed, and how to report a barrier. It is a factual
record, not a badge: a statement that claims full conformance without live
testing is worse than one that names its gaps.

## For the framework

Alacer's own statement is
[`docs/production/a11y/statement.md`](../../../production/a11y/statement.md).
It maps the nine WCAG 2.2 AA criteria in the
[WCAG mapping](../../../production/a11y/wcag.md) to EN 301 549 v3.2.1
clause 11 (software) and clause 12 (documentation), and to the Revised
Section 508 Chapter 5 (software) and Chapter 6 (documentation). It records
the current conformance status, the known limitations, the assessment
method, and the fact that live assistive technology has not yet been run.

The short version of the framework status: contrast and keyboard findings
remain (non-text contrast on the `border` token, muted text at 4.40:1, no
keyboard scroll on `List`), text spacing is not assessed, and live
VoiceOver/NVDA/Orca sessions are pending.

## For your app

Use
[`docs/production/a11y/statement-template.md`](../../../production/a11y/statement-template.md).
It has one section per field: product name, version, date, standards and
target, conformance status, platform and AT tested, scope, known issues,
features, assessment method, contact, and review date. Fill every field;
`Not assessed` is an allowed status, an empty field is not.

Before you publish it, run the release checklist in the
[accessibility guide for app authors](../../../production/a11y-guide.md)
§5. Each checklist item names the API or test that proves it, so your
statement's claims can point at evidence rather than intentions.

## The habit

- Re-check the statement every release that changes the UI, the palette,
  or the AT support.
- Never list an AT you did not run.
- Keep `Not assessed` for what you could not judge; a soft pass is a lie
  that a screen-reader user pays for.
- Make the contact route real and monitored. It is the field users act on.
