# ADR-0162: M157 scope — the claims register: every claim says its evidence

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M157
- **Companion ledger:** `docs/production/CLAIMS.md`
- **Companion checker:** `scripts/check_claims.py`

## Context

The README is the project's contract with its users: twelve crates, zero
`unsafe`, 208 gated benchmarks, 14.82× incremental relayout, a 144-example
catalog, 162 ADRs, CI shapes per platform. Every one of those claims was
written by hand and nothing tied it to the artifact that proves it. A
number can rot silently when a count moves; a claim can outlive the code
it describes. The roadmap's production contract (§1) makes each README
claim an exit condition of 1.0, so the register has to exist before any
other claim is measured.

## Decision

One ledger, `docs/production/CLAIMS.md`, in two markdown tables:

- **Coverage** (`Source | Section | Claims`): every `##` section of the
  README names at least one claim id. The checker refuses a README
  section without a row, so a new section cannot slip past the register.
- **Ledger** (`ID | Claim | Source | Status | Evidence`): each row quotes
  the exact claimed substring of its source file. `Source` is a
  repo-relative path (optionally `#L<line>`), `Status` is `verified`,
  `unmeasured` or `unverified`, and `Evidence` is either existing repo
  paths (verified) or a mandatory `UNMEASURED:`/`UNVERIFIED:` reason.

`scripts/check_claims.py` enforces the schema, unique ids, that every
quote still appears in its source (drift is a failure, not a warning),
that every evidence path exists, that an unproven claim carries its
reason, and that coverage is complete. It runs in CI; `python3
scripts/check_claims.py` is the local gate.

## Consequences

- Adding or changing a README claim without a ledger row fails CI.
- A claim that cannot be proven must be labelled with the reason, never
  silently kept: the ledger makes the gap visible in the diff.
- Evidence is path-based, so a deleted test or baseline fails the register
  the moment it disappears.
- Architecture-level state claims stay in the ratchet
  (`docs/roadmap-production.toml`); this register tracks what the project
  says it *is*. The split is stated at the top of the ledger.
- The ledger seeds 71 rows covering all eleven README sections.
