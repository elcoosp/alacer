# ADR-0267: M299 scope — the FAQ answers only what the tree can point at

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M299
- **Companion guide:** `docs/production/faq.md`
- **Companion suite:** `crates/alacer-testing/tests/m299_exit_criteria.rs`

## Context

Ten milestones of platform, text, accessibility and supply-chain work produced a lot of knobs and failure modes with no single place to look them up: a backend refusal, a headless CI run, a snapshot that fails on a foreign OS, an IME anchor that does not follow the caret, a screen reader that says nothing, an inspector that will not connect, a hot-reload patch that does not land, an MSRV mismatch, benchmark numbers that disagree across hosts, and packaging that is still roadmap work. The project's answer must be the documentation it already wrote, not a second story.

## Decision

- One guide, `docs/production/faq.md`, with one section per real question, each answer naming the mechanism and pointing at the owning document, ADR or API.
- A book chapter (`docs/book/src/reference/faq.md`) that links the full guide rather than duplicating it.
- The exit suite enforces the honesty: a fixed topic/anchor table must appear, and every repo path the guide mentions must exist. An answer that invents a document fails.

## Consequences

- A renamed document breaks the FAQ in CI, not for the user.
- The guide is deliberately shallow: it routes to the deep document (the inspector security model, the a11y guide, the hot-reload workflow, the MSRV policy) instead of restating it, so there is one truth per topic.
- Packaging answers name what exists (templates) and what is still a roadmap row (M216/M224/M236), never a command that does not exist.
