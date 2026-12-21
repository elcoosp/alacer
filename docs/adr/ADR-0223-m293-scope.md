# ADR-0223: M293 scope — the concept guide: five chapters, five contracts

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M293
- **Inputs:** `docs/architecture.md` §3 (A1), §5 (flux), §6 (structure),
  §7 (arena and passes), §9 (rendering), §21 (glossary); M191's
  `docs/production/glossary.md`; M290's book split (ADR-0214)
- **Companion suite:** `crates/alacer-testing/tests/m293_exit_criteria.rs`
- **Companion gate:** `scripts/check_book_links.py`

## Context

M290 stood the book up: an mdBook with a concepts section whose chapters were
one screen each, mostly prose plus a text sketch. That is a map, not a guide.
The frame's central machinery — one invalidation currency, ten ordered passes,
the reactive layer feeding them, the arena holding the tree, the journal
recording the paint — is exactly the part where a reader needs a mental model,
a picture, a runnable example, and the mistakes everyone makes first.

The roadmap row asks for "invalidation currency/passes/masks/journals/flux
with diagrams". The risk is the same one M290 named: a concept chapter that
restates the specification becomes a second, drifting copy. So the rule
carries forward: **the chapter teaches, the specification argues**, and every
chapter links the architecture section that is its spec.

## Decision

### The five chapters

The guide is built around five chapters under `docs/book/src/concepts/`,
replacing the M290 stubs:

```text
invalidation-currency   the Change masks: a ledger of debts, the propagation table
pass-contract           the ten passes, what each consumes and produces
flux                    signals -> writes -> masks; reactivity upstream of invalidation
arena                   the retained tree and identity; guards publish masks on drop
paint-and-journal       the scene journal and damage; replay, partial paint, fallback
```

Each chapter has the same teaching shape:

- a **mental model** in one image (a ledger, ten clerks, a river above the
  mill, a hotel, a script and a damage list);
- a **Mermaid diagram** of the mechanism;
- a small **runnable Rust example**, compiled by the book's fence checker;
- a **`## Common mistakes`** section;
- a **link to the architecture section** that is the specification.

`SUMMARY.md` lists the five in reading order (M290 already did; no reorder was
needed). Chapters keep exactly one H1, so M290's orphan/H1 contracts still
hold.

### The checked contract

`m293_exit_criteria.rs` asserts, over the five chapters:

1. each exists and `SUMMARY.md` lists it;
2. each has a closed ```mermaid fence opening with a known diagram kind,
   and each has a ```rust fence that asserts something;
3. each has a `## Common mistakes` section and an anchored link to
   `architecture.md`;
4. every term on the chapter's `Terms:` line is defined in
   `docs/production/glossary.md`.

The Rust fences are compiled (and marked output run) by
`scripts/check_book_links.py`. Mermaid has no renderer in this repository's
toolchain, so the suite checks its shape and review checks it by eye: the
diagrams stay deliberately simple (flowcharts with quoted labels).

### What is not done here

- No new architecture text, no new glossary term, no new widget.
- No ratchet, `STATUS.md`, `CLAIMS.md` or `ci.yml` edit: the roadmap's
  operating contract normally wants the ratchet in the same commit, but this
  milestone's instructions reserve those files for the orchestrator.
- Mermaid rendering remains a book-build concern (an mdBook preprocessor is
  not installed here); the diagrams are valid Mermaid source, which GitHub
  renders as-is, matching `docs/architecture.md`'s own fences.

## Consequences

- The concepts section is a checked artifact: a missing diagram, a chapter
  dropped from `SUMMARY.md`, an undefined term, or a Rust fence that no longer
  compiles fails a named test rather than embarrassing the book.
- A new concept chapter is a two-file act (`SUMMARY.md` + the chapter) plus a
  `Terms:` line whose words already exist in the glossary.
- The guide stays a guide: every design fact points at
  `docs/architecture.md` instead of being restated, so the spec remains the
  single source of truth.
