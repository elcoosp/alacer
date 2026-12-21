# ADR-0215: M190 scope — the semver gate blocks on the accepted baseline, not the tag

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M190 (gate G15)
- **Inputs:** `docs/production/semver-baseline.md` (M162), ADR-0169 (M162 scope), ADR-0188 (M182 seal sweep), `docs/production/api-surface.md` (M181)
- **Companion report:** `docs/production/semver.md`
- **Companion suite:** `crates/alacer-testing/tests/m190_exit_criteria.rs`
- **Companion checker:** `scripts/check_semver.py` + `scripts/test_check_semver.py`

## Context

G15 was advisory: a `semver` job ran `cargo semver-checks` against the last
tag with `continue-on-error: true` (ADR-0169). M190 makes it blocking and
writes the policy. The obvious wiring — delete `continue-on-error` — would
fail on the first PR, and for a reason nobody would fix: the M162 report
already recorded pre-1.0 breaks in eight of the twelve crates between
`v0.17.0` and the architecture work that followed it. A gate that is red on
day one is a gate people learn to bypass.

The real question is what “the previous version” means. For a tag it means
“whatever was published”, including moves the team deliberately made. For a
gate it must mean “the last state we accepted” — the thing a new PR is
compared against.

## Decision

**The baseline is the last accepted API state, committed as data.**

- `docs/production/api/<crate>.txt` holds the normalized
  `cargo public-api -p <crate> --simplified` listing for each of the twelve
  crates: one item per line, sorted, de-duplicated. It is generated, never
  hand-edited.
- `scripts/check_semver.py` regenerates every surface and fails when a
  baseline line is gone (a removal, a rename, or a changed signature, which
  is one removal plus one addition). New lines are reported and pass.
- `--accept` rewrites the baseline and is run only by hand in a reviewed PR,
  with the diff as the review artifact. CI never runs it.
- The `v0.17.0` findings are recorded once as accepted history in
  `docs/production/semver.md`; the baseline was taken after them, so they
  are not re-litigated.

**The break classes are defined, not implied.** `semver.md` lists B1–B8
(removed/renamed item, changed signature, added required trait method,
narrowed enum, changed trait bound, MSRV bump, changed struct shape, sealed
or removed implementation surface) and the non-breaking additions. Pre-1.0,
every break is a minor bump; a patch never breaks. Every break gets a
one-minor `#[deprecated]` runway unless an ADR accepts the exception.

**The gate is the baseline diff.** `cargo semver-checks` is kept as an
on-demand full-class report, not the blocker: it compares against the tag
whose breaks are accepted history. The text diff cannot decide alone whether
a new trait method has a default body (B3) or whether a new variant landed on
an exhaustive enum (B4); those stay review classes, named in the policy
rather than assumed covered.

## Consequences

- G15 is blocking and honest: a new removal or signature change fails the
  PR; the recorded history does not.
- A baseline update is always a visible, reviewable diff, and accepting a
  break is a deliberate act with a stated class and reason.
- The checker is fast (a warm workspace takes ~20 s) and needs only
  `cargo-public-api`, pinned in the CI job.
- The baseline is a snapshot of a build product: a tool or toolchain upgrade
  that changes the listing format regenerates all twelve files in one commit.
- Additions still need review for B3/B4. The policy says so; the gate does
  not pretend otherwise.
- **Not done here.** No 1.0 API freeze or tag (M303); no `cargo-semver-checks`
  baseline revision (there is no tag for the accepted state yet); no change
  to `.github/workflows/ci.yml` in this branch — the replacement job is
  specified in `semver.md` and this ADR, and lands with the CI owner.
