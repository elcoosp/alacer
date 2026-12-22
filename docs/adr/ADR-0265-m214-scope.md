# ADR-0265: M214 scope — the window lifecycle is app state, the OS owns the events

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M214; `docs/architecture.md` §12
- **Depends on:** ADR-0258 (M213 windows and slots), ADR-0257 (M210 recovery and the present outcome), ADR-0225 (M205 DPI at the boundary), ADR-0197 (M186 the `Platform` seam)
- **Companion suite:** `crates/alacer-testing/tests/m214_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/window_lifecycle.rs`

## Context

M213 gave the app N windows, each a `WindowSlot` with its own pipeline, and
left the lifecycle at the minimum: `CloseRequested` removed the window and
the last removal ended the loop. The OS moves a window in many other ways —
the user minimizes it, maximizes it, takes it fullscreen, hides it behind
another window, focuses it, drags it elsewhere, or asks to close it — and
none of those facts reached the app. Two consequences were real:

- **No app control or record.** The app could configure the opening size
  and position (`WindowConfig`) and nothing after that. There was no word
  for "this window is maximized now", nothing to persist, nothing to
  restore.
- **Occlusion cost frames.** A window fully hidden behind another kept
  receiving `about_to_wait` and kept requesting redraws, spending a frame's
  work for pixels nobody can see. The A7 idle contract says zero CPU
  between interactions, and an occluded window is the clearest case of an
  interaction that cannot be seen.

The roadmap row asks for minimize/maximize/fullscreen, close-request
interception, a state-persistence hook, and occlusion → idle. The exit gate
is the suite plus an example.

## Decision

### `WindowState`: one word over seven flags

`alacer_platform::WindowState` is the lifecycle vocabulary, shared by the
seam, the app, and the persistence hook:

| Field | Fact | Persisted |
| --- | --- | --- |
| `position` | outer position, logical pixels | yes |
| `size` | inner size, logical pixels | yes |
| `maximized` | maximized | yes |
| `fullscreen` | fullscreen | yes |
| `minimized` | minimized | live |
| `focused` | keyboard focus | live |
| `occluded` | hidden behind another window | live |

The first four are what a state hook saves and a restore hook loads back;
the last three are live facts the platform reports. One struct carries both
so the word is the whole truth, and a hook simply writes the fields it
wants. `WindowState::word()` is the summary, most specific first:
`minimized` > `fullscreen` > `maximized` > `occluded` > `focused` >
`normal` (a minimized fullscreen window is minimized to the user; the
flags still say both). `WindowState::wants_frames()` is the A7 predicate:
not occluded and not minimized.

### Control: the app asks, the driver applies

`WindowCommand` is the app's ask: `Minimize`, `Maximize`, `Restore` (clear
minimize, maximize, and fullscreen), `Fullscreen(bool)`. It travels the
`PlatformDriver` seam (`set_window_state`), so a `WindowSlot` applies it to
its own window and records the answer. `PlatformWindow` grew the matching
OS calls (`set_minimized`, `set_maximized`, `set_fullscreen`) with do-nothing
defaults: a headless window has no window manager to ask, and the state
still records the request, which is what the mock proves. The opening state
is the builder's (`WindowConfig::with_maximized` / `with_fullscreen`), so an
app configures a launch as well as commanding a running window.

OS-initiated changes arrive as events and are recorded in the same state:
`Resized` re-reads the logical extent, `Moved` the logical position,
`Occluded` and `Focused` their flags. The app reads it through
`PlatformDriver::window_state` (the slot's word), or
`AlacerApp::window_state(index)` outside the loop.

### Close interception: default close, the hook may veto

`CloseRequest` is a two-variant answer, not a bool: `Close` (the default)
and `KeepOpen`. A bool at this seam invites the inverted reading in every
call site; the enum names the outcome. The winit handler asks the
`MultiWindowDriver` before removing anything; a `KeepOpen` returns without
touching the window set. `AppBuilder::on_close_request` installs the app's
hook (keyed by the window's identity), and the last window's accepted close
still ends the loop exactly as M213 left it. With no hook the answer is
`Close`, so the single-window path is behavior-identical.

### Persistence: save on close, restore into the config

Windows carry a stable identity: their opening order, assigned once and
unchanged when another window closes and the indices shift. Two hooks key on
it:

- `AppBuilder::on_window_state` receives `(identity, WindowState)` when a
  window closes, and again for every window still open when the loop exits
  (an early exit persists what it leaves).
- `AppBuilder::restore_window_state` is asked for each identity before the
  windows open; an answer folds into that window's `WindowConfig` through
  `WindowConfig::with_state` (position, size, maximized, fullscreen; a
  minimized state is not restored).

The framework never picks a storage location: the example writes a file
beside the app, a consumer may write a settings store.

### Occlusion → idle

The `WindowSlot` gates both the redraw request (`about_to_wait` asks only
when `needs_present && wants_frames`) and the frame body (`render_frame`
returns early when the window wants no frames, so an OS redraw delivered
anyway paints nothing). `Occluded(true)` clears the pending present;
`Occluded(false)` sets it, so visibility resumes exactly one owed frame.
Minimization rides the same predicate through `WindowCommand::Minimize`.

### The mock proves it

The exit suite's `MockPlatform` opens one window per config, then scripts the
winit routing: the restore hook's size reaching `resumed`'s state, each
command moving both the state word and the mock window's flag, a vetoed
close leaving `window_count` at one, an accepted close removing it and
persisting the state (the hook sees the maximized fact), and an occlusion
that stops redraw requests and presents while the following visibility
resumes them. The winit event arms are compile-verified here; the live
window-manager leg is the platform's.

## Consequences

- The app can command, observe, persist, and restore a window's lifecycle;
  the state word is one value in logs and the a11y tier.
- A close is vetoable per window with a named answer, and the default is
  unchanged.
- An occluded or minimized window costs no frames, keeping A7 honest when
  the user cannot see the result.
- **Not done here.** No per-window theme composition beyond `theme()`, no
  titlebar-style or traffic-light control (M223), no Windows snap-layout or
  DWM integration (M235), no App Nap timer coalescing (M227: this ADR is
  the idle predicate it builds on), and no live two-window session in the
  suite (the mock drives the routing, as in M213).
