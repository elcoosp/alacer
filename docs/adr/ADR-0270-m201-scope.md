# ADR-0270: M201 scope — a release is a function of its source

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M201
- **Companion recipe:** `scripts/check_reproducible.sh`
- **Companion record:** `docs/production/reproducible-builds.md`
- **Companion suite:** `crates/alacer-testing/tests/m201_exit_criteria.rs`

## Context

The release publishes binaries built on a runner. If a rebuild of the same
commit differs, nobody can tell an honest binary from a tampered one, and
the SBOM/provenance of M197 describes an artifact whose bytes are not
pinned to anything. Rust builds are reproducible in principle, but only
when the recipe removes the three usual sources of drift: absolute paths
in the metadata and debug info, incremental state, and timestamps.

## Decision

The recipe (`scripts/check_reproducible.sh`) builds the same artifact
(`alacer --example counter`) twice, into two independent target
directories, with:

- the pinned toolchain (`rust-toolchain.toml`) and `--locked` dependencies;
- `CARGO_INCREMENTAL=0`;
- `--remap-path-prefix` for both the checkout and the target directory, so
  neither absolute path can reach the artifact;
- a fixed `SOURCE_DATE_EPOCH`.

The two binaries are compared by sha256; any difference fails. The record
(`docs/production/reproducible-builds.md`) stores the two hashes, the host
and the toolchain, and the exit suite refuses a record whose hashes differ
or whose recipe lost one of the flags.

## Consequences

- A dependency or toolchain change that breaks reproducibility is caught
  by the recipe, not by a user.
- The comparison is a same-host proof: a cross-host rebuild may still
  differ (linker and OS versions), which the record labels honestly.
- The recipe is the CI job's body (the release environment is the same
  image), so the published artifacts can be re-derived.
