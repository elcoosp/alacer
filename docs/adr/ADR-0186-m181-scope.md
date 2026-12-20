# ADR-0186: M181 scope — the public surface is audited before it is frozen

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M181
- **Companion report:** `docs/production/api-surface.md`
- **Companion suite:** `crates/alacer-testing/tests/m181_exit_criteria.rs`

## Context

Twelve crates expose a combined surface of tens of thousands of items
(`alacer-core` alone lists 11,131 after `--simplified` drops blanket and
auto-trait impls). Nothing had ever enumerated it as a whole. The freeze at
1.0 is a promise about *this* set, so the set has to be visible, counted
and classified first: an API that is frozen by accident is a liability,
and a type that was meant to be extensible but is sealed (or the reverse)
is a 1.0 mistake.

## Decision

- Generate per-crate listings with `cargo public-api -p <crate>
  --simplified` over rustdoc JSON on the pinned toolchain, and commit a
  report (`docs/production/api-surface.md`) with provenance, per-crate
  counts and a classification.
- The classification vocabulary is **keep** (stable as is), **change**
  (known change before 1.0, naming the milestone), **seal** (growable
  public enum/trait to make `#[non_exhaustive]` or private at M182).
- Raw listings are build artifacts, never committed (they churn with
  formatting and are reproducible).
- The report is a proposal to the review board (M192); the board records
  the decision. Semver-visible findings are cross-referenced with the
  baseline report (`docs/production/semver-baseline.md`), not duplicated.

## Consequences

- M182, M185, M188, M190 and M200 all have a concrete list to act on.
- The exit suite keeps the report complete and well-formed, so a crate
  added to the workspace without a surface row fails.
- Counts are informative, not a contract: the classification and the
  freeze snapshot are.
