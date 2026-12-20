# ADR-0174: M178 scope — coverage floors that only ratchet up

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M178 (gate G13)
- **Baseline:** `docs/production/coverage.md` (M159)
- **Companion ledger:** `benchmarks/coverage-floors.json`
- **Companion checker:** `scripts/check_coverage_floor.py`

## Context

M159 measured the workspace for the first time (87.83% lines overall,
from 99.33% in `alacer-a11y` to 34.65% in `alacer-platform`) and enforced
no floor. A baseline without a floor is a report: coverage can fall the
next day and nothing notices. G13 makes it a gate, but a naive gate is
worse than none: a floor set at today's exact number fails on unrelated
churn, and a floor that can be edited down at will is decoration.

## Decision

- `benchmarks/coverage-floors.json` holds one integer line-coverage floor
  per workspace crate, seeded from the M159 baseline minus a documented
  two-point headroom, plus the baseline reference and the metric.
- `scripts/check_coverage_floor.py` aggregates the `cargo llvm-cov` JSON
  export per crate (source path, longest crate name first, so
  `alacer-core` never counts as `alacer`), fails when any crate is below
  its floor, and fails when a crate has no data at all.
- `--update` recomputes the floors from a measurement and **refuses to
  lower any floor**: the ratchet only turns up. Improving a crate raises
  its floor in the same PR.
- The coverage CI job measures, enforces, unit-tests the checker, and
  uploads `coverage.json` as an artifact (G13 blocking).
- The floors are host-scoped like every absolute measurement: the
  committed numbers come from the M159 host and the CI job runs on
  `ubuntu-latest`; the JSON records where they came from so the two are
  never conflated. Per-OS tolerances are M249.

## Consequences

- A crate cannot silently lose coverage; a regression is a red PR.
- `alacer-platform`'s floor (32) is low because its winit/wgpu adapters
  are feature-gated and exercised only through headless composition: the
  floor records that honestly instead of pretending.
- Floors are integers: sub-point noise from test ordering does not fail.
- Raising a floor is part of the improvement PR, not a separate chore.
- The baseline's test-suite noise (host-dependent snapshots, M249) is
  inherited: the floor is two points below the measured number so that
  noise does not mask real drops.
