# ADR-0264: M202 scope — the NOTICE is generated, and the MPL decision is reasoned

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M202
- **Companion artifacts:** `NOTICE`, `scripts/gen_notice.py`, `scripts/check_provenance.py`
- **Companion suite:** `crates/alacer-testing/tests/m202_exit_criteria.rs`

## Context

The workspace is MIT OR Apache-2.0 and composes dozens of adopted cores
(reactive_graph, taffy, parley, swash, AccessKit, winit, wgpu, tiny-skia,
softbuffer, arboard, muda, rfd, tray-icon, usvg/resvg, image, unicode-bidi,
ICU4X, any_spawner). The license gate (`cargo deny check licenses`) guards
the allowlist, but nothing published the attribution, and the audit found a
real policy gap: the SVG and dialog dependencies pull **MPL-2.0**
(`usvg`/`resvg`, `option-ext` via rfd's directory lookup), which the
allowlist refused by omission rather than by decision.

## Decision

- **NOTICE is generated, never hand-written.** `scripts/gen_notice.py`
  reads `cargo metadata`, groups every non-workspace crate by its declared
  license expression, and appends the provenance table (the adopted cores
  and the idea sources with their licenses). `--check` fails on drift, so a
  dependency added without a NOTICE refresh is a red gate.
- **MPL-2.0 is allowed, with a reason.** It is file-level weak copyleft:
  the source-sharing obligation attaches to *modified* MPL files, and the
  crates that carry it are unmodified crates.io dependencies, never
  vendored or edited. It does not reach Alacer's own source, unlike the
  GPL family the policy refuses. Recorded beside the entry in `deny.toml`.
- **Provenance is linted.** `scripts/check_provenance.py` proves the NOTICE
  is current, that every upstream named in it is real (present in
  `Cargo.lock`), and that every `clean-room`/`ported from`/`adapted from`
  marker in the sources is attributed to a listed upstream.
- The clean-room rule stands: no third-party source is copied into the
  repository, so the NOTICE attributes ideas and crates, not code.

## Consequences

- Attribution cannot rot silently: the lockfile and the NOTICE move
  together or the lint fails.
- The MPL decision is visible and reviewable instead of an implicit refusal.
- `cargo deny check licenses` is green (the two unused allowlist entries
  remain warnings only: they are kept for dependencies that may return).
