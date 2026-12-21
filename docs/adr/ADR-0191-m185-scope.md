# ADR-0191: M185 scope — the window is one value, the app is one builder

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M185
- **Depends on:** ADR-0186 (M181 surface audit), ADR-0188 (M182 seal decisions)
- **Companion suite:** `crates/alacer-testing/tests/m185_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/window_config.rs`

## Context

The platform's only window door was `run_window(pipeline, title, size,
backend)` (and `AlacerApp::new`, which it called). That signature was already
the wrong shape for the roadmap: M205 (DPI), M210 (device loss), M213
(multi-window), M214 (window lifecycle) and M220–M221 (native menus, dialogs,
tray) all grow the window's state, and each would otherwise add another
argument or another `AlacerApp` constructor. The attributes the winit loop
actually applied were also invisible: `resumed` built
`Window::default_attributes().with_title(..).with_inner_size(..)`, so a
consumer who wanted a minimum size, a non-resizable window, an icon, or an
always-on-top window had no API at all.

M181 had already classified the surface: `alacer-platform` is **keep +
change**, and `docs/production/api-surface.md` names this row as the change
(`WindowConfig`/`AppBuilder` land; `run_window` becomes a deprecated shim).

## Decision

**`WindowConfig` is the window's whole vocabulary.** A consuming builder in
`alacer-platform` with one field per attribute the row names: `title`,
`size`, `min_size`, `max_size`, `resizable`, `decorations`, `transparent`,
`always_on_top`, `icon`, `position`. Sizes and positions are logical pixels
(winit scales them per monitor). Each setter is `with_*` (winit's own
convention) and each getter is the field's plain name, so the config
round-trips and is inspectable before a window exists.

The defaults are the old path's behavior, documented on `Default`:
winit's default attributes for the flags (`resizable` and `decorations`
true, opaque, normal window level, no icon, no position) plus a documented
title (`"Alacer"`) and size (`800 × 600`) for the two values `run_window`
used to require from its caller. `WindowConfig::attributes()` is the one
place logical values become winit's request; `AlacerApp::with_window_config`
is the one place the loop applies them.

**`AppBuilder` is the app's assembly.** `AppBuilder::new(pipeline)` collects:

- a root to mount before the first frame — `widget(Box<dyn Widget>)`, or
  `mount(|pipeline| ..)` for anything that needs the pipeline (the view
  tier's `ViewRoot::mount` and its bindings). The closure door exists because
  the ADR-9 DAG forbids `alacer-platform` from depending on `alacer-view`;
  the platform owns the assembly step, not the view type.
- `window(WindowConfig)`, a list. Multi-window is M213, so `run` opens the
  first config and warns (with the count) about the rest rather than
  silently dropping them; the builder already holds N.
- `backend(BackendPreference)` and the optional patch channel.

`run()` mounts the root and hands the pipeline + config to `AlacerApp`.
`run_headless_once()` runs exactly one frame without a window at the
configured viewport and returns `(FrameReport, Size)` — the probe the exit
suite uses to prove the configured size reached layout.

**`run_window` stays, deprecated.** It builds the same config from its
arguments and delegates to `AppBuilder`, so every existing example keeps
working while the deprecation note points at the replacement. `AlacerApp::new`
keeps its signature for the same reason and delegates to
`with_window_config`.

## Consequences

- A new window attribute is one field + one setter + one line in
  `attributes()`, never a new constructor or a new `run_window` argument.
- The M186 platform seam and M213 multi-window have a place to land: the
  builder already owns the window list and the root step.
- The exit suite pins the defaults, every setter's round trip, the
  deprecated shim's presence in the facade source (it cannot be *called*
  headlessly without opening a loop), and one headless frame at the
  configured size.
- `Icon` is re-exported from `alacer-platform` so configuring an icon does
  not force a consumer to depend on winit directly.
- The existing examples still call `run_window`; each carries a crate-level
  `#![allow(deprecated)]` so the deprecation is visible to external
  consumers without turning the repository's own clippy gate red. They
  migrate as they are touched, not in this slice.
- **Not done here.** Only one window opens (M213); the window lifecycle
  (minimize/maximize/fullscreen, close interception) is M214; DPI mapping is
  M205; the `Platform` trait is M186. `WindowConfig` stays exhaustive with
  private fields and a builder (the ADR-0188 S2 consumer-built shape), so
  adding a field is not a breaking change for its users.
