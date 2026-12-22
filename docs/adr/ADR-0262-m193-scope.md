# ADR-0262: M193 scope — the twelve manifests say who they are, docs.rs says what they document

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M193
- **Companion lint:** `scripts/check_metadata.py` (+ `scripts/test_check_metadata.py`)
- **Companion doc:** `docs/production/publishing.md`
- **Companion suite:** `crates/alacer-testing/tests/m193_exit_criteria.rs`

## Context

The family publishes twelve crates at one version, and until now the
manifests carried the shared identity (license, authors, repository,
keywords, categories) in `[workspace.package]` with per-crate descriptions,
but nothing documented the crates on docs.rs: no `[package.metadata.docs.rs]`
block, no `all-features`, no `docsrs` cfg. A crate whose optional features
are not documented is half-published, and a metadata field that is silently
missing is a publish refusal discovered at the worst moment.

## Decision

- Every member declares `[package.metadata.docs.rs]` with
  `all-features = true` and `rustdoc-args = ["--cfg", "docsrs"]`, so
  cfg-gated items render.
- The `targets` list is the set of platforms the crate documents, and it is
  required exactly when the crate's source branches on `cfg(target_os)`:
  docs.rs builds every listed target, so the list is a support claim, never
  decoration. Today the branching crates (`alacer`, `alacer-core`,
  `alacer-platform`, `alacer-testing`, `alacer-widgets`) list Linux, macOS
  and Windows.
- Every member inherits `readme` from the workspace like the other identity
  fields.
- `scripts/check_metadata.py` enforces: description present, the six
  inherited fields, the docs.rs block, the target rule, and the keyword
  rules (1-5, lowercase, <= 20 chars, unique, no spaces) and category shape
  (lowercase crates.io slugs).
- Name reservation is a human step `[H]`: `cargo search` checks
  availability, the owner claims the names by publishing. Recorded in
  `docs/production/publishing.md`, never claimed as done.

## Consequences

- A crate added without a docs.rs block fails the lint, and a crate that
  grows a `cfg(target_os)` branch without declaring the target fails too.
- The crates.io operations (reservation, the first publish) stay with the
  owner; the repository proves everything up to them.
- Keywords are one shared list today; a crate needing its own overrides the
  inherited value and the lint reads the crate's own table.
