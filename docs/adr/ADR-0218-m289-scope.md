# ADR-0218: M289 scope — the app author's a11y guide, its checklist, and the proofs that they are not prose

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M289
- **Depends on:** ADR-0208 (M280: the WCAG 2.2 AA matrix and the G25 gate)
- **Inputs:** ADR-5 (the type-level contract), ADR-0193 (M188: the frozen `Widget` method set), ADR-0161 (M156: the action tier), ADR-0124 (M120: the declared live region), ADR-0024 (M18: the announcement seam), ADR-0127 (M123) and ADR-0203 (M250: the language scope), ADR-0087 (M81: the presence rule), ADR-0016 (M10: the action route), ADR-0031 (M25: the focus scope), ADR-0209 (M286: the keyboard-only audit), ADR-0212 (M283: the scripted AT-loop), ADR-0213 (M285: reduced motion, contrast), ADR-0181 (M180: the threading contract)
- **Companion suite:** `crates/alacer-testing/tests/m289_exit_criteria.rs`
- **Companion docs:** `docs/production/a11y-guide.md`, `docs/book/src/accessibility/app-authors.md`

## Context

Through M288 the accessibility story existed as a construction record:
each tier has its ADR, the WCAG mapping has its matrix, the AT-loop has
its scripts, and the keyboard has its monkey. What an **app author** needs
is different: a single account of which facts the tree supplies, which
facts only the app can supply, and which behaviors the framework refuses on
purpose. Without it, "accessible by construction" reads as "nothing left to
do", which is false: a widget with the right role and no name, an action
door with no advertised word, a pointer-only control, or a palette that
fails contrast are all app-side failures the framework cannot prevent.

The guide also has to stay true. A prose checklist rots silently: an API is
renamed and the sentence still reads fine. The manifest's standard answer
is to make the document executable, the shape M280 used for the matrix.

## Decision

**One guide, split by audience, with an executable manifest.**

- `docs/production/a11y-guide.md` is the app author's account: what the
  tree gives for free (roles, names, values, states, actions, live regions,
  language, the snapshot/sink, threading), what the app must do, what the
  framework refuses, the nine WCAG criteria one by one with the author's
  half of each, and the checklist. Every section links the owning ADR or
  architecture section.
- `docs/book/src/accessibility/app-authors.md` is the book chapter (in
  `SUMMARY.md`), a short orientation that links the guide.
- The checklist is a fixed set of `- [ ]` items, and **each item ends with
  a `Proof:` naming an API or test**. The M289 suite parses the items,
  requires a proof on every one, and resolves each proof against the source
  (symbols grepped in the embedded source files, paths checked on disk). An
  item added without a proof, or a proof whose symbol is renamed away, fails
  the suite.
- **Matrix coverage is checked too.** The suite parses the nine criterion
  ids out of M280's table in `a11y/wcag.md`, compares them with
  `alacer_testing::wcag::Criterion::ALL`, and requires each one to have a
  guide section (or a row in the guide's documented not-applicable table).
- **The book is checked.** The suite requires the chapter in `SUMMARY.md`
  and the chapter file on disk; `scripts/check_book_links.py` checks its
  links and compiles its Rust fence.

The guide states verdicts as M280 recorded them: the seven `border`
contrast failures, the three missing focus indicators, the three undersized
targets and the list's missing keyboard scroll are named as open findings
tracked to M284 (or the scroll work), never as fixed.

## Consequences

- An app author has one place to read the contract and one list to run
  before shipping; each list item points at the thing that proves it.
- The guide cannot drift silently from the code for the symbols it cites:
  the suite is the drift alarm. It is not a proof that the *prose* is right;
  that stays a review.
- The WCAG mapping's criterion set and the guide's section set are pinned
  equal, so a new mapped criterion must be given an author-facing section
  or an explicit not-applicable reason.
- **Not done here.** No new widget or platform behavior; no change to the
  matrix verdicts; no fix for the recorded failures (M284 owns them); no
  `.github/workflows/ci.yml` change (the roadmap files are out of scope for
  this milestone).
- **Unverified.** The live screen-reader legs stay `[H]`: this guide
  describes what the tree exposes, not what VoiceOver, NVDA or Orca say. The
  text-spacing criterion stays `U` (no native override channel to audit).
