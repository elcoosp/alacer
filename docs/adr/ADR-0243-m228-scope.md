# ADR-0243: M228 scope — Windows runs the full suite, when a Windows host says so

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M228 (gate G10)
- **Companion record:** `docs/production/windows-ci.md`
- **Companion suite:** `crates/alacer-testing/tests/m228_exit_criteria.rs`

## Decision

The Windows job was the last smoke build among the three OS jobs: it ran five
display-free crates with no `--all-features` and no doctests, while Linux ran
the whole workspace and macOS (M217, ADR-0231) now does too. M228 brings
Windows to the same command: `cargo test --workspace --all-features` plus
`cargo test --workspace --doc` on `windows-latest`.

The scope is deliberately split into what can be decided from a non-Windows
host and what cannot:

- **Decided here.** The exact job YAML lives in the record, the current smoke
  job is quoted beside it, and every test area that can behave differently on
  Windows is triaged with a disposition (`OK`, `GUARDED`, `FIXED`,
  `FOLLOW-UP`, `UNVERIFIED`). The triage re-reads what the macOS upgrade
  found: the `target_os` branches in the keymap vocabulary, the per-OS
  snapshot tolerance, the RSS and CPU-model probes, host font discovery, and
  the absence of hidden skips.
- **Not decided here.** No Windows host was available, so no test was run on
  Windows. The record carries no counts and claims no result. The CI leg is
  `UNVERIFIED` until GitHub Actions runs it, and the milestone's "CI job
  green" exit gate is closed by that run, not by this ADR.

The workflow file is owner-edited by the working rules, as it was for M217;
the record holds the proposed job until it is applied.

The triage also names the changes this milestone does **not** make, because
they belong to other milestones' suites or to shared files: the `python3`
invocations in `m7`/`m190`/`m300`, the CRLF-sensitive raw-text matching in
`m34`/`m185`/`m186`/`m217` (the repo ships no `.gitattributes`), the
Unix-only `/Users/` check in `m275`, and the forward-slash `concat!` in
`m168`. This milestone's own suite is written portably (path joins, CRLF
normalization) as the pattern those follow-ups should copy.

## Consequences

- When the job is applied and green, a Windows regression fails a Windows job,
  and the three OS jobs run one command so they cannot drift in coverage.
- Until then the record is a plan with a triage, not evidence. Nothing in it
  may be cited as a Windows pass, and the claims ledger keeps the CI leg
  unverified.
- What stays unobservable without a Windows host: actual pass/fail counts;
  whether the 20% snapshot headroom is enough for the Windows text stack;
  whether a headless wgpu adapter (DX12/WARP) exists on the runner; whether
  DLL-based hot reload can replace a loaded module; whether trybuild's golden
  diagnostics match; and whether the slower runner keeps the timing-sensitive
  tests inside their deadlines.
- The triage is a reading of the source. Rows marked `UNVERIFIED` can only be
  retired by the first Windows run; rows marked `FOLLOW-UP` need their owning
  milestones, not M228.
