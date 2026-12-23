# ADR-0276: M208 scope — the primary selection is a second clipboard

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M208
- **Companion suite:** `crates/alacer-testing/tests/m208_exit_criteria.rs`

## Context

X11 and Wayland have two selections: the ordinary clipboard (Ctrl+C) and
PRIMARY (the last selection, pasted by a middle click). The framework exposed
only the first. The two are not interchangeable - a paste must read the
clipboard, a middle-click paste the primary - and macOS and Windows have no
primary selection at all, so the seam must say so rather than pretend.

## Decision

- `ClipboardSeam` grows `read_primary`/`write_primary` as **provided**
  doors: the default answers `None` and refuses the write, which on macOS
  and Windows is the honest truth, not an error.
- `MemoryClipboard` implements both slots, so any test can drive the
  distinction without an OS.
- The `arboard` adapter implements them under `#[cfg(target_os = "linux")]`
  via `LinuxClipboardKind::Primary` (`GetExtLinux`/`SetExtLinux`).
  **The cfg arm is not compiled on this macOS host**: its API use follows
  the arboard 3.7 source, and the live leg (an X11 or Wayland session with a
  real middle-click paste) is `[H]`, **UNVERIFIED**.
- Xft DPI needs no code: winit reports `Xft.dpi` as the window's scale
  factor, and the M205 scale contract already consumes it (the recorded
  fact is in the ADR, not a new knob).

## Consequences

- The clipboard tier has one vocabulary on every OS; the platform answers
  what it can.
- The Linux adapter is the only unverified code, isolated behind a cfg and
  labelled.
- A future Wayland data-device implementation replaces the adapter, not the
  seam.
