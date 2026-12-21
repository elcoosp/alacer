# ADR-0231: M217 scope — macOS runs the same full suite as Linux

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M217 (gate G11)
- **Companion record:** `docs/production/macos-ci.md`
- **Companion suite:** `crates/alacer-testing/tests/m217_exit_criteria.rs`

## Context

The Linux gate runs the whole workspace. The macOS job ran
`cargo check --workspace --all-features` and then the tests of four
display-free crates (`core`, `layout`, `view`, `widgets`) — a smoke build.
Everything else (platform, render, a11y, text, inspect, testing, the facade)
compiled on macOS but never ran there. A macOS-only behaviour difference
could therefore pass CI and only surface in the field.

The reason for the narrow job was fear of display-dependent tests. On a real
macOS host there is a WindowServer session, and the headless harness is the
same software pipeline it is on Linux, so the fear did not survive a full
run.

## Decision

- G11 becomes the full headless suite: the macOS job runs
  `cargo test --workspace --all-features --no-fail-fast` plus
  `cargo test --workspace --doc`, the same commands as the Linux `test` job.
- The recorded run on an Apple Silicon host is green: **266 targets, 2307
  passed, 0 failed, 3 ignored** (the three are pre-existing source-level
  `ignore` doctests, also ignored on Linux).
- No test is skipped to make macOS green. The workspace has no `#[ignore]`
  in a test file; the only OS branches are in `m38_exit_criteria`, and macOS
  runs its Command-based branch rather than being dropped.
- Snapshots keep the M249 policy: the corpus is Linux-blessed, so macOS
  compares at the 20% foreign-font-stack tolerance (ADR-0175), not 2%. The
  tolerance is inherited, not loosened here.
- The workflow file is owner-edited by the M217 working rules; the exact job
  YAML lives in the companion record and replaces `macos-smoke`.

## Consequences

- A macOS regression now fails a macOS job. The Linux and macOS jobs run one
  command, so they cannot drift in coverage.
- The suite is correctness evidence only. Live VoiceOver (M219), live IME
  (M218), the Apple Silicon perf rig and `baselines-macos.json` (M225), and a
  macOS-blessed snapshot corpus remain separate, labelled gaps in the record.
- The 20% macOS snapshot headroom is honest but not free: a subtle paint
  regression can still pass on macOS until per-OS baselines land. Linux
  remains the pixel-exact gate.
