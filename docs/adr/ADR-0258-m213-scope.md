# ADR-0258: M213 scope — N windows over one flux

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M213
- **Depends on:** ADR-0191 (M185 `WindowConfig`/`AppBuilder`), ADR-0197 (M186 the `Platform` seam), ADR-0253 (M232 the dialog owner slot)
- **Companion suite:** `crates/alacer-testing/tests/m213_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/multi_window.rs`

## Context

M185 gave the window a config and the app a builder, and the builder already
collected N `WindowConfig`s — but `run` opened the first and warned about the
rest. M186 made the loop a seam (`Platform`, `PlatformWindow`,
`PlatformDriver`) with one window per run and one `WinitHandler` owning one
`WinitWindow`, one AccessKit adapter, and one keyboard-modifier state. The
pipeline owns the arena, the flux, focus, the a11y sink, and damage in one
value, so "two windows" could not be "one pipeline presented twice": the
first window's tick consumes the damage and the focused node is one field.

The roadmap row asks for `AlacerApp` with N windows, **per-window pipeline +
shared flux**, and per-window focus/a11y. The exit gate is a two-window test
and an example.

Two facts shaped the design:

- `PassPipeline` is `!Send` and owns non-clonable stage boxes (layout host,
  scene journal, a11y sink). There is no honest `Clone`, and a "fork" that
  rebuilt stages would need a factory every stage trait does not have.
- The reactive graph is already shareable: signals are `Copy` handles into a
  `reactive_graph` owner arena. One `Owner` can back many `Flux` values; only
  the mask queue is keyed by `NodeId`, and `NodeId`s are per-arena.

## Decision

### The sharing model: one reactive owner, one mask queue per window

`Flux::fork(&self) -> Flux` (in `alacer-core`) clones the owner and shares the
effect counters, but gives the fork **its own mask queue and its own causal
capture**. Signals created on either handle live in the same owner arena, so
they are the same value to both windows; a write reruns every effect
subscribed to it, whichever fork registered the effect. Each effect queues
its masks into the queue captured at bind time, so window A's `NodeId 7` and
window B's `NodeId 7` never merge: the queues are separate because the
arenas are.

Batching is the flux's documented contract, unchanged: `Flux::batch` is a
global scope, so N synchronous writes inside one batch coalesce into one
effect rerun per subscribed effect, and each window's pipeline drains its own
queue on its next tick. A write outside a batch reruns per write, still one
queue entry per node after the mask merge. Closing a window drops its fork
and with it that fork's effects: the other windows stay subscribed.

The app never re-wires a pipeline's flux behind the caller. Sharing is by
construction: the caller assembles the pipelines over `flux.fork()`
(`alacer::pipeline_with_flux` is the facade's assembly door). `AppBuilder`
takes the first pipeline itself and pairs extra configs with their pipelines
through `AppBuilder::window_with(config, pipeline)`; a config with no
pipeline is warned about and skipped, never silently dropped into a window
that cannot present.

### Per-window state

`AlacerApp` holds `Vec<WindowSlot>` plus the platform and the app-global
patch channel/menubar model. A `WindowSlot` is one window's whole app state:

- its `PassPipeline` (arena, focus, a11y sink, damage, IME request);
- its `WindowConfig`, pointer position, pending-present flag, click chain,
  and the applied IME/cursor deltas (`§10.3`'s only-the-delta discipline);
- its glyph source, and the shared patch hook / menu dispatcher handles
  (`Rc<RefCell<…>>`): a patch or menu action is app-global, but the hook
  mutates each window's own pipeline.

The dialog owner slot stays on window 0 (ADR-0253's per-window owner note is
the follow-up). `PlatformDriver` is implemented by `WindowSlot`; the
single-window `PlatformDriver for AlacerApp` delegates to slot 0, so
`AppBuilder::run` and every one-window example are behavior-identical.

### Focus and a11y

Focus is the pipeline's `focused` field, so it is per window by construction:
a Tab routed to window A moves A's focused node and never B's. Keyboard input
is routed to the window that received it (the `WindowId` in the winit loop,
the driver index in a mock), never hit-tested and never broadcast. Each window
owns its AccessKit adapter and drains its own sink at its own redraw
boundary; a11y actions and initial-tree requests are addressed by the
AccessKit event's `window_id`.

### The platform seam: `MultiWindowDriver` beside `PlatformDriver`

`PlatformDriver` (one window) stays exactly the trait M186 pinned.
`MultiWindowDriver` is the app's whole-window side:

| Method | Operation |
| --- | --- |
| `window_count` | how many windows are still open |
| `window_driver(index)` | that window's `PlatformDriver` |
| `window_closed(index)` | drop that window's state; `true` when it was the last |

`MultiWindowPlatform::run_windows` is a separate opt-in trait rather than a
method on `Platform`, so the single-window contract (and every embedder
implementing it) is unchanged; `AppBuilder::run_windows_on` is the door.
`WinitPlatform` implements it; the exit suite's mock implements it. A
platform without it falls back to the first window through the ordinary
`run`.

### The winit loop notes: one loop, one `WindowId` per window

`WinitHandler` now owns `WinitPlatform::windows: Vec<WinitWindowEntry>`, each
entry `{ WindowId, WinitWindow, Adapter, Modifiers }`. `resumed` creates one
winit window per recorded config. `window_event` finds the entry by
`window_id` and routes to `driver.window_driver(index)` with that entry's
window; a `Resized`/`ScaleFactorChanged` reaches only that window's present
target, keyboard maps against that entry's modifiers, and AccessKit observes
only that window. `CloseRequested` removes the entry and calls
`window_closed`; the loop exits only when that answers `true` (the last
window). Patch events broadcast to every window (each regenerates its own
view); a menu action dispatches once through window 0's shared dispatcher.
`Platform::run` wraps the one driver in `SingleWindowDriver`, so the
single-window path runs the same handler with a one-window set.

### How the mock proves two windows

The exit suite's `MockPlatform` records one `MockWindow` per opened config in
`run_windows`, then scripts the loop exactly as winit routes it: resume and
redraw each window (two presents), write the shared signal and redraw both
(both bindings read the new value), Tab in window 0 then window 1 (each
window's focus probe sees exactly one focus and no blur from the other
window), close window 0 (`window_closed` answers `false`, the remaining
driver still presents), close the last (`true`). Window identity is recorded
separately from the driver index, so the present that follows a close is
provably the surviving window's.

## Consequences

- A consumer gets N real windows from N configs plus N pipelines; the M185
  warning about extras is gone where a pipeline was supplied.
- Shared flux means one write updates every window, with batching unchanged
  and per-window mask queues preventing cross-arena `NodeId` collisions.
- Per-window focus, a11y, damage, IME, and cursor deltas fall out of the
  one-pipeline-per-window rule instead of new keyed maps in `passes.rs`.
- The single-window path is the same code with a one-element window set.
- `Flux::fork` is a core API: an embedder that drives two pipelines on one
  thread can share signals without the platform crate.
- **Not done here.** One dialog owner (window 0); no window lifecycle
  interception beyond close (M214); no per-window theme composition beyond
  each window's own `theme()` fact; no cross-window focus transfer (focus is
  strictly per window); the winit multi-window path is compile-verified and
  behavior-identical by construction, but the exit suite drives the mock, not
  a live two-window session.
