# ADR-0171: M166 scope — advisories are a gate, automation is grouped

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M166 (gate G19)
- **Companion suite:** `crates/alacer-testing/tests/m166_exit_criteria.rs`

## Context

A GUI framework links a deep dependency graph (471 crates in the
lockfile): winit, wgpu, AccessKit with zbus on Linux, parley, arboard. A
vulnerability in any of them is a defect in every app built on Alacer, and
the only place to catch it before a user does is CI. At the M166 cut the
lockfile carried three RUSTSEC advisories in `serde_json 1.0.154`
(RUSTSEC-2026-0649/-0650/-0659) and five yanked crates, all transitive.

## Decision

- **G19:** a CI job runs `cargo audit` and `cargo deny check advisories`.
  Vulnerabilities fail; yanked crates and unmaintained transitive
  dependencies are warnings with their dependency path, never silenced.
- **Fix at the source:** the same commit refreshes the lockfile
  (`serde_json` to 1.0.157, the yanked crates to non-yanked versions). An
  ignore entry in `deny.toml` requires a reachability argument in this ADR
  first; none is needed today.
- **Automation:** `.github/dependabot.yml` runs weekly for cargo and
  GitHub Actions, one grouped PR per ecosystem, so a week of bumps is one
  reviewable diff.
- `deny.toml` gains an explicit `[advisories]` section documenting the
  policy (`yanked = "warn"`, vulnerabilities fail by default).

## Consequences

- A new advisory fails CI the day the advisory database updates.
- Grouped updates can fail as a batch; the group names the culprit and the
  fix stays one revert away.
- Unmaintained crates stay visible as warnings: the upstream-first rule
  (A5) applies, and a reasoned ignore is a documented decision, not a
  quiet one.
- `cargo-vet` (M198) builds on the same supply-chain lane.
