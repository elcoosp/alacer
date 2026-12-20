# ADR-0164: M159 scope — coverage: the baseline before the floor

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M159 (gate G13)
- **Companion baseline:** `docs/production/coverage.md`
- **Companion suite:** `crates/alacer-testing/tests/m159_exit_criteria.rs`

## Context

G13 is a per-crate line-coverage floor, ratchet-up only. The roadmap
splits it deliberately: M159 records the baseline, M178 turns the
baseline into floors. The distinction matters because a floor invented
before a measurement is either arbitrary or dishonest. At the M159 seed
there was no coverage measurement in the repository at all, and the
claims register lists coverage among the absent gates.

A single workspace percentage is also the wrong shape for a ratchet. It
hides which crate is weak: a well-covered core can mask an untested
platform seam until the aggregate moves. And a number without the
command, toolchain and host that produced it cannot be re-derived or
compared, so it is not evidence.

## Decision

**Measurement.** `cargo-llvm-cov` (LLVM source-based coverage) over the
whole workspace with every feature, exporting the machine-readable JSON:

```
cargo llvm-cov --workspace --all-features --json --output-path target/coverage/coverage.json
```

**Per-crate baseline.** `docs/production/coverage.md` records, for each
workspace crate, the line and region percentages obtained by summing
each file's covered and total counts over every source file under
`crates/<crate>/` in `coverage.json`. The report states the exact
command, the `cargo-llvm-cov`/`rustc` versions, the host triple and OS,
and the date. The percentages are a snapshot, not a contract: no floor is
enforced at M159.

**CI job.** A `coverage (G13, M159)` job on `ubuntu-latest` installs the
repository's `linux-deps` action, restores `rust-cache`, runs the same
command and uploads `coverage.json` as a build artifact. The YAML lives
in this ADR and the milestone report; `.github/workflows/ci.yml` is not
edited by this milestone's agent, per the roadmap's file ownership.

```yaml
  coverage:
    name: coverage (G13, M159)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - uses: ./.github/actions/linux-deps
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - name: Install llvm-tools (cargo-llvm-cov's instrumentation)
        run: rustup component add llvm-tools-preview
      - name: Install cargo-llvm-cov
        uses: taiki-e/install-action@v2
        with:
          tool: cargo-llvm-cov
      - uses: Swatinem/rust-cache@v2
      - name: Measure coverage (headless, software backend)
        run: cargo llvm-cov --workspace --all-features --json --output-path target/coverage/coverage.json
      - name: Upload coverage.json
        uses: actions/upload-artifact@v4
        with:
          name: coverage-json
          path: target/coverage/coverage.json
```

**Artifact, not source.** `coverage.json` is generated output. The
command writes it under `target/coverage/`, which the existing `/target`
ignore rule already excludes, so it is never committed. It travels
between runs as the CI artifact.

**Exit suite.** `crates/alacer-testing/tests/m159_exit_criteria.rs`
parses the workspace manifest's `members` and the committed report, then
refuses: a table that is not exactly one row per crate, a row that is not
a member, a duplicated or missing crate, a cell that is not a numeric
percentage, a percentage outside `[0, 100]`, or a report that does not
name the exact command.

## Consequences

- Adding or removing a workspace crate fails the suite until the baseline
  table is updated: the report cannot silently drift from the manifest.
- M178 can set per-crate floors from recorded numbers instead of guesses,
  and the ratchet-up rule has a starting point it can trust.
- Until M178, coverage regressions are visible in the artifact and in a
  diff of the report, but they are not blocking. That is the intended
  meaning of "baseline recorded (no floor yet)".
- The numbers are host-dependent: the committed baseline was measured on
  the host named in the report, while the CI job measures on
  `ubuntu-latest`. The host is recorded with every number so the two are
  never confused; the CI artifact is the portable re-measure.
- Inline `#[cfg(test)]` modules in a crate's own sources count toward
  that crate's coverage, as they do for any `cargo test`-driven
  measurement. The baseline records the number as measured; a floor that
  wants to exclude test code would need a different command, recorded in
  the same place.
