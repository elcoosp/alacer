# Accessibility statement template for app authors

Copy this file into your app's repository, fill every field, delete the
instructions, and publish it where users can find it (a stable web page, an
in-app Help entry, or both). An accessibility statement is a factual claim
about your app: keep it as honest as the [framework's own
statement](statement.md), and re-check it every release.

Before you fill it in, work through the release checklist in the
[accessibility guide](../a11y-guide.md) §5 (M289). Every item there names
the API or test that proves it.

## Product name

*Fill in:* the name your users see.

*Example:* `Notes`

## Product version

*Fill in:* the version the statement describes (a statement without a
version ages into a false claim).

*Example:* `1.4.2`

## Date

*Fill in:* the date of the assessment, `YYYY-MM-DD`.

*Example:* `2026-12-21`

## Standards and conformance target

*Fill in:* which standard(s) you are claiming against and at what level.
Common choices: WCAG 2.2 Level AA; EN 301 549 clause 11 (software) and
clause 12 (documentation) in Europe; Revised Section 508 Chapter 5 and
Chapter 6 for US federal customers. If you do not know which applies, use
WCAG 2.2 AA as the common basis and say so.

*Example:* `WCAG 2.2 Level AA, mapped to EN 301 549 v3.2.1 clause 11 and Revised Section 508 Chapters 5 and 6.`

## Conformance status

*Fill in:* one of these three words for the app overall.

- `Fully conforms`: every relevant criterion is met. Rarely true; be sure.
- `Partially conforms`: some criteria are met, some are not. Name each one.
- `Does not conform`: the app has not yet met the target.

*Example:* `Partially conforms with WCAG 2.2 AA.`

Then list each criterion you assessed with a status from this vocabulary:
`Supports`, `Partially supports`, `Does not support`, `Not applicable`,
`Not assessed`. `Not assessed` is not a pass: say why the evidence is
missing. The framework's [WCAG mapping](wcag.md) is a worked example of the
per-criterion table shape.

*Example:*

| Criterion | Status | Basis |
| --- | --- | --- |
| 1.4.3 Contrast (Minimum) | Partially supports | one muted-text pair is 4.40:1 |
| 2.1.1 Keyboard | Supports | keyboard-only walk passes |
| 4.1.2 Name, Role, Value | Supports | every control is named and roled in the a11y tree |

## Platform and assistive technology

*Fill in:* the operating systems you ship on, and the AT you actually tested
with (name and version). Do not list an AT you did not run; write
`not yet tested` instead.

*Example:* `macOS 15 with VoiceOver 10; Windows 11 with NVDA 2025.1; Linux with Orca 46. Not yet tested: mobile screen readers, speech input.`

## Scope

*Fill in:* what the statement covers and what it does not. Name app-owned
surfaces (a canvas editor, embedded web content, third-party SDK screens) as
out of scope rather than silently omitting them.

*Example:* `Covers the desktop editor and its preferences window. Does not cover the embedded PDF preview (third-party renderer) or the marketing website.`

## Known issues and limitations

*Fill in:* each known barrier, the affected screen or control, the workaround
if any, and the tracking issue. An empty list is a claim that you found
none, not that none exist.

*Example:* `The table header does not announce the sort order in NVDA (issue #42). Workaround: the sort button's label states the current order.`

## Accessibility features

*Fill in:* what does work: keyboard shortcuts, screen-reader support, high
contrast, reduced motion, zoom, text scaling, focus order, live
announcements. Keep it concrete.

*Example:* `Full keyboard navigation; a skip-to-content link; live announcements for save and sync; a high-contrast theme; 200% zoom without horizontal scrolling.`

## Assessment method

*Fill in:* how you know. Name automated tests, manual audits, and live AT
sessions separately, and say which were not done.

*Example:* `Automated: the Alacer a11y tree walker and contrast audit in CI. Manual: keyboard-only walk, 200% zoom. Live AT: one VoiceOver session on the save flow. Not done: user testing with disabled participants.`

## Contact and feedback

*Fill in:* a real, monitored route: an email address or an issue tracker
URL, and a response expectation. This is the field users act on.

*Example:* `Email accessibility@example.com, or open an issue at https://github.com/example/notes/issues. We aim to reply within five working days.`

## Enforcement or complaints (optional)

*Fill in:* where a user can complain if your response is unsatisfactory
(for example a national enforcement body). Include it if your jurisdiction
has one.

*Example:* `If you are not satisfied with our response, you can contact the German enforcement body (Durchsetzungsstelle) for the Accessibility Strengthening Act.`

## Review

*Fill in:* when the statement was last reviewed and when it will be next.
Re-review at every release that changes the UI, the palette, or the AT
support.

*Example:* `Reviewed 2026-12-21; next review with release 1.5.0.`

## A short filled example

```text
Notes 1.4.2 accessibility statement
Date: 2026-12-21
Target: WCAG 2.2 AA; EN 301 549 clause 11/12; Revised Section 508 Chapters 5/6
Status: partially conforms.
  - 1.4.3 Contrast: partially supports (one muted-text pair below 4.5:1)
  - 2.1.1 Keyboard: supports
  - 1.4.12 Text spacing: not assessed (no text-spacing override yet)
Platforms: macOS with VoiceOver, Windows with NVDA. Not yet tested: Orca.
Known issues: table sort order is not announced (issue #42).
Contact: accessibility@example.com, or https://github.com/example/notes/issues.
```

The framework's own statement and the reasoning behind each field are in
[statement.md](statement.md); the author-facing guide is
[`docs/production/a11y-guide.md`](../a11y-guide.md).
