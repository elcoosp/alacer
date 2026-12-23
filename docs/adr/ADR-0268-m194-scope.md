# ADR-0268: M194 scope — the registry cut is opt-in and follows the DAG order

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M194
- **Companion workflow:** `.github/workflows/release.yml` (the `publish` job)
- **Companion suite:** `crates/alacer-testing/tests/m194_exit_criteria.rs`

## Context

The release workflow built and attached example binaries, and the packaging
pre-flight (`check_publish.py`) proved the twelve crates could be packaged,
but nothing wrote them to the registry. The first real cut (M195) is a
registry operation: irreversible per version (a yanked crate is not
deleted), credential-bearing, and dependent on order - `alacer-core` must
be served by crates.io before `alacer-view` can resolve it.

## Decision

- A `publish` job in `release.yml` with a **`workflow_dispatch` input
  `publish` (boolean, default false)**: a tag push runs the packaging
  pre-flight only; the registry cut needs an explicit dispatch. The token
  rides `CARGO_REGISTRY_TOKEN` (a repository secret, never printed), or a
  trusted publisher can replace it later without changing the job.
- **The order is computed, not hand-written:** `check_publish.py --order`
  prints the topological order of the workspace's runtime edges, and the
  job loops `cargo publish -p "$crate"` over it. After each crate the job
  waits until the registry answers for it (the registry is eventually
  consistent; a dependent crate built too early fails to resolve).
- The pre-flight (`--dry-run`: the order and the staging plan) always runs,
  so a broken package graph fails before any credential is used.
- The suite pins both halves: the workflow shape (dispatch-gated, order
  loop, token) and the order itself (twelve crates, every path dependency
  earlier).

## Consequences

- A tag push can never publish by accident.
- The cut stays a human-authorized operation (`[H]`, the token) while the
  mechanism is tested.
- Re-running a partially failed cut republishes only the missing crates:
  `cargo publish` refuses an already-published version by name, and the
  loop can be resumed from the first missing crate (the runbook, M204).
