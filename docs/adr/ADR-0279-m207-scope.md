# ADR-0279: M207 scope — Wayland's four decisions, one honest matrix

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M207
- **Companion record:** `docs/production/wayland.md`
- **Companion suite:** `crates/alacer-testing/tests/m207_exit_criteria.rs`

## Context

Wayland is not X11 with different names: the client draws its decorations,
activation is a protocol, scale can be fractional, and cursors are surfaces.
None of that can be observed on this host (macOS, no Linux desktop session),
so the row's real deliverable is the recorded decision plus the code that
implements it - and an explicit refusal to claim the compositor matrix.

## Decision

- **CSD by default** (`decorations = true`): winit draws the header on
  Wayland, the window manager draws it on X11; an app wanting its own chrome
  sets `decorations(false)`.
- **xdg activation** is winit's for input-driven windows; out-of-band
  attention requests go through `request_user_attention`, never a raise.
- **Fractional scale** is `wp_fractional_scale_v1` surfaced by winit as the
  window scale factor, consumed by the M205 contract and snapped by M206.
- **Cursors** are the `CursorStyle` vocabulary, an exhaustive one-to-one
  switch onto winit's `CursorIcon` (the M182 table keeps it exhaustive).
- **The compositor matrix** (GNOME/KDE/sway) is `[H]`, every cell
  **UNVERIFIED**: a Linux desktop session is required, and the record says so.

## Consequences

- The decisions are reviewable and each points at code.
- The live matrix remains an explicit human ask, never an assumed pass.
- A future Wayland-specific bug lands with a matrix row to reproduce it.
