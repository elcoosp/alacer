# ADR-0269: M197 scope — the release carries its inventory and its provenance

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M197
- **Companion workflow:** `.github/workflows/release.yml` (the build job)
- **Companion suite:** `crates/alacer-testing/tests/m197_exit_criteria.rs`

## Context

The release job built the example binaries and attached them, but nothing
said *what went into them*: no inventory of the dependency graph as built,
and no statement tying the artifact to the source and the run that produced
it. For a 1.0 supply chain (M198's audits, M202's licenses) that is the
missing half of the story: the audits describe the inputs, the SBOM and the
attestation describe the output.

## Decision

- **SBOM:** `cargo cyclonedx --format json --all-features` (CycloneDX,
  SPDX-adjacent, the tool Sabre's own) generates one SBOM per crate; the
  release copies them into `dist/` beside the binaries as
  `<crate>-<runner-os>.cdx.json`.
- **Provenance:** `actions/attest-build-provenance@v2` with
  `subject-path: dist/` signs a statement binding those artifacts to the
  workflow, the commit and the runner. It needs `id-token: write` and
  `attestations: write`, declared at the workflow level.
- **The SBOMs are artifacts, not sources:** `.gitignore` refuses
  `*.cdx.json`; the release attaches them. A generated inventory committed
  to the repo would be stale the day after the next dependency bump.

## Consequences

- Every release artifact is accompanied by the exact inventory it was built
  from and a verifiable provenance statement
  (`gh attestation verify <file> --repo elcoosp/alacer`).
- The attestation is only as meaningful as the workflow it names: the
  release job runs from a tag on `main`, so the statement ties the binary
  to the tagged commit.
- SBOM generation adds one `cargo install` (cached by the job's rust-cache)
  and a few seconds per matrix entry.
