# ADR-0170: M163 scope — the MSRV is a contract with four witnesses

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M163 (gate G16)
- **Companion policy:** `docs/production/msrv.md`
- **Companion suite:** `crates/alacer-testing/tests/m163_exit_criteria.rs`

## Context

The workspace declares Rust 1.99 (edition 2024). Four places can disagree
about that number: the workspace manifest (`rust-version`), the toolchain
pin (`rust-toolchain.toml`), the prose policy, and CI. When they drift, the
declared minimum is a guess: a contributor on a newer compiler merges
syntax the declared MSRV rejects, and the first report is a user's failed
build. Resolver v3 makes it worse in a good way: dependency resolution is
MSRV-aware, so the lockfile stays on the highest 1.99-compatible versions
and the claim is worth keeping true.

## Decision

- The single declared MSRV is **1.99**, owned by
  `[workspace.package] rust-version`.
- `rust-toolchain.toml` pins 1.99.1 with clippy and rustfmt, so local
  builds and CI default to the contract.
- `docs/production/msrv.md` states the policy: raising the MSRV is a minor
  version bump, announced and justified, never a patch; the same commit
  updates the manifest, the pin, the document and the gate.
- G16 is a CI job that installs 1.99 and runs
  `cargo +1.99 check --workspace --all-features`.
- The exit suite pins the four witnesses to one number, so a drift in any
  of them fails a test, not a user.

## Consequences

- Contributors do not need to remember the number: the toolchain file and
  the test do.
- MSRV-aware resolution keeps routine `cargo update` from silently
  raising the floor.
- Supporting a second compiler version costs a matrix row (a later
  roadmap decision), not a re-plan.
