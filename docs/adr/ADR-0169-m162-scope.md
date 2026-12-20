# ADR-0169: M162 scope — the semver gate: API breaks become visible before they ship

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M162 (gate G15)
- **Companion report:** `docs/production/semver-baseline.md`
- **Companion suite:** `crates/alacer-testing/tests/m162_exit_criteria.rs`

## Context

Twelve crates ship as one family, and the public surface is the product.
Nothing in CI compared the current API against the last release: a renamed
method, a narrowed enum or a changed trait bound merged green and only a
user's build found it. The roadmap makes `cargo-semver-checks` the gate
(G15), advisory until the API freeze (M190) and blocking after it.

## Decision

A `semver` CI job runs `cargo semver-checks --baseline-rev <last tag>
--workspace` with `continue-on-error: true`, on a full-history checkout so
`git describe --tags --abbrev=0` resolves the last release tag. The job's
verdicts are recorded per crate in `docs/production/semver-baseline.md`,
with the exact command, toolchain and host.

Advisory, not blocking: until the API review board (M192) freezes the
surface, a reported break is a review signal, not a merge blocker. The
report is the artifact the board reads.

## Consequences

- A semver-visible break shows up in the PR's checks the moment it is
  introduced; the team can choose to bump, deprecate or revert.
- The baseline is a tag, so the comparison is always against what users
  actually depend on.
- M190 flips the job blocking by deleting `continue-on-error` and adding
  the policy document; no other wiring changes.
- `cargo-semver-checks` is slow on twelve crates; the job is separate from
  the main test job and never gates it.
