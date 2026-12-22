# ADR-0263: M198 scope — audits are a gate, exemptions are bounded debt

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M198 (gate G21)
- **Companion policy:** `docs/production/supply-chain.md`
- **Companion store:** `supply-chain/`
- **Companion suite:** `crates/alacer-testing/tests/m198_exit_criteria.rs`

## Context

`cargo-audit`/`cargo-deny` know what is *known-bad*; they say nothing about
whether anyone has *read* the 470-odd crates the framework links. `cargo-vet`
is the audit gate: Mozilla's design, built on a store of audits and a
config that names whom you trust. The first question it forces is the hard
one - trust whom, and what do we do with the long tail nobody audited?

## Decision

- **Trust three organisations:** Mozilla, Google and the Bytecode Alliance
  as import sources. An import is not blanket trust: an audit counts only
  when its criteria meet the requirement for that crate.
- **Criteria:** `safe-to-deploy` for shipped dependencies, `safe-to-run`
  for build/test-only ones.
- **Exemptions are bounded debt.** `cargo vet init` exempted every crate;
  after pruning against the imports the store holds 465 (80 fully audited,
  1 partially). The exit suite records the bound and fails if it grows: a
  new dependency is certified or explicitly justified, never silently
  exempted.
- **The gate is `cargo vet --locked`** (the store is reproducible: the
  imports are locked), in CI as the G21 job.
- `cargo-vet` was not installed; it is a build tool, installed by the job
  (and locally with `cargo install cargo-vet --locked`).

## Consequences

- A dependency bump that nobody audited fails the gate until someone
  certifies it or adds a bounded exemption.
- Auditing is incremental: `cargo vet certify` writes our own audits into
  `audits.toml`, and `cargo vet prune` reclaims exemptions as imports grow.
- The exemption count is the visible debt metric: 546 at init, 465 now.
