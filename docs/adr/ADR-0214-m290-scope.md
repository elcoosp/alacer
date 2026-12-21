# ADR-0214: M290 scope — the book split: mdBook from §13.6, the spec stays the spec

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M290
- **Inputs:** `docs/architecture.md` §13.6 (docs and migration), §21 (glossary), ADR-10 (testing), ADR-9 (workspace discipline)
- **Companion suite:** `crates/alacer-testing/tests/m290_exit_criteria.rs`
- **Companion gate:** `scripts/check_book_links.py` (+ `scripts/test_check_book_links.py`)

## Context

The roadmap's gap table said it plainly: `docs/` is the spec, ADRs, the
examples catalog, protocol notes and migration guides, and there is no
book, tutorial, cookbook, or demo asset. §13.6 asked for a book written
against the benchmark canon (counter / todo / data-table), migration notes,
and an examples gallery. M191's glossary already collected the project's
words in one place.

The risk in "write a book" is duplication: a second copy of the
architecture drifts from the first, and two disagreeing documents are worse
than one. So the split has a hard rule: **the book teaches, the
specification argues.** A chapter that is pure spec reference links the
architecture section; it does not restate it.

## Decision

### The outline

`docs/book` is an mdBook (`book.toml`, `src/SUMMARY.md`, chapters under
`src/`):

```text
Introduction
Getting started     installation · your first app
Concepts            invalidation currency · pass contract · flux · arena ·
                    views and identity · layout · paint and the scene journal ·
                    seams · widgets
Accessibility       accessibility by construction
Performance         performance
Testing             testing as a product
The inspector       the Causality inspector
Tutorials           counter · todo · dashboard
Migrating           from egui · from iced
Reference           the architecture specification · glossary · examples gallery
```

Every chapter is one H1 and one subject. The concepts chapters follow the
frame's own order (a write, the masks, the passes, then each consumer), so a
reader meets the machinery in the order it runs.

### What moved, what linked

- **Taught in the book, new prose:** getting started, the ten-pass walk,
  the accessibility/performance/testing/inspector tours, and the three
  tutorials.
- **Derived from existing material:** the concepts chapters and the
  reference glossary condense M191's glossary; the tutorials are built from
  the `counter`, `todo` and `dashboard` examples.
- **Linked, never copied:** `docs/architecture.md`. Every chapter that
  states a design fact links the section that argues it (the spec is at
  `docs/architecture.md`; chapters use its GitHub URL so the link resolves
  in the rendered book as well as in the source tree). The migration
  chapters link `docs/migration/*.md`, and the examples gallery links
  `docs/examples.md`.
- **Not touched:** the spec, the roadmap, the status/claims ledgers, and
  `ci.yml`.

### The link-check rule

`scripts/check_book_links.py` enforces two rules over every chapter:

1. **Links.** Every inline link or image that is not external
   (`http:`, `https:`, `mailto:`, ...) and not a bare `#fragment` resolves
   relative to its chapter (a leading `/` against `src/`). Links inside
   fenced code are ignored.
2. **Code.** Every `rust` fence compiles as a doctest-equivalent: rustdoc
   hidden lines are honored, inner attributes are hoisted, a block without
   `fn main` is wrapped in one, and the set is compiled in one throwaway
   cargo project depending on the workspace crates by path. A fence marked
   `rust,ignore` is allowed only when its first line documents why
   (`// ignore: <reason>`).

The Rust side reads the same book: the m290 suite asserts SUMMARY lists
every chapter (no ghost, no orphan), every chapter starts with exactly one
H1, each tutorial names an example file that exists, and the spec is linked
without being copied into `docs/book/src`.

## Consequences

- The book is a checked artifact, not prose that rots: a renamed chapter
  breaks the orphan test, a moving example breaks the tutorial test, a dead
  link or a stale code block breaks the Python gate.
- Adding a chapter is a two-file act (`SUMMARY.md` + the chapter), and
  adding a Rust snippet is a compile act.
- The book builds locally with mdBook 0.5.4 (`mdbook build docs/book`, the
  output git-ignored under `docs/book/book/`).
- **Not done here.** No hosted deployment (M300), no per-widget reference
  pages (M292), no cookbook (M294), no migration refresh (M295), no demo
  assets (M296). The tutorials are the three canon apps; the deeper series
  and doc-extracted tests are M291's.
- The CI job is written in the M290 report rather than added here:
  `ci.yml` is out of this milestone's edit scope.
