# ADR-0197: M186 scope — the Platform seam behind AlacerApp

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M186; `docs/architecture.md` §12
- **Depends on:** ADR-0191 (M185 builder)
- **Companion suite:** `crates/alacer-testing/tests/m186_exit_criteria.rs`

## Context

Architecture §12 promised from the first cut that Alacer would isolate the
platform behind a thin `Platform` trait "so a future custom loop (display-link
pacing, layer-shell) never breaks the public API". By M185 the platform had a
builder and a window config, but the loop itself was winit all the way down:
`AlacerApp` *was* an `ApplicationHandler`, its `resumed` created a
`winit::window::Window`, its present path owned `wgpu`/`softbuffer` surfaces
built from that window, and every window operation (redraw, IME, cursor,
resize) was a winit call. There was no seam to test the loop headlessly and no
place for M205 (DPI), M210 (device loss), M213 (multi-window), or M214 (window
lifecycle) to grow without touching the winit code path.

The row asks for a thin trait, the winit implementation as one impl, the
builder generic over it, a documented `raw-window-handle` escape hatch, and a
mock proving an app can be driven without winit.

## Decision

Three traits divide the seam (all in `crates/alacer-platform/src/platform.rs`).

#### `Platform`

The loop's own operations: open the window, run the event loop with a
callback, hand out the clipboard, attach the hot-reload wake channel.

| Method | Operation | `WinitPlatform` | `MockPlatform` |
| --- | --- | --- | --- |
| `open_window` | create/configure the window | records the config; creates the window in `resumed` | creates the mock window eagerly |
| `run` | run the event loop with a callback | `EventLoop::run_app` over the winit adapter | drives one scripted frame |
| `clipboard` | clipboard access | `ArboardClipboard` | `MemoryClipboard` |
| `attach_patch_channel` | hot-reload wake-up | attaches the loop proxy | ignores it |
| `attach_menu` | install the native menubar (M220) | builds the NSMenu on macOS when the feature is on | ignores it |

#### `PlatformWindow`

The window the loop drives: redraw, extent, DPI, appearance, IME, cursor,
resize, present, and the native handles.

| Method | Operation |
| --- | --- |


| `request_redraw` | ask the OS for a frame |
| `inner_size` | the window's inner extent (physical pixels) |
| `scale_factor` | the DPI query |
| `theme` | the OS appearance fact |
| `set_visible` | show/hide |
| `set_ime_allowed` | enable/disable IME |
| `set_ime_cursor_area` | anchor the candidate window |
| `set_cursor` | apply the resolved cursor shape |
| `resize` | resize the present target |
| `present` | present a frame (the damage ladder lives behind it) |
| `window_handle` | the native window handle (escape hatch) |
| `display_handle` | the native display handle (escape hatch) |
| `dialog_owner` | the dialog parent window (M232): the owner handle the OS attaches a panel to |
| `monitors` | the monitor model as last polled (M215) |
| `current_monitor` | the monitor the window sits on (M215) |
| `refresh_monitors` | the explicit poll door (M215) |
| `set_minimized` | minimize/restore (M214) |
| `set_maximized` | maximize/restore (M214) |
| `set_fullscreen` | fullscreen on/off (M214) |
| `outer_position` | the window's physical position (M214) |

#### `PlatformDriver`

The app's side: normalized events in, frame work out. The vocabulary is
`alacer-core`'s only — no winit type crosses the seam.

| Method | Operation |
| --- | --- |
| `moved` | the window moved (monitor refresh, M215) |
| `close_requested` | the close ask, vetoable (M214) |
| `window_state` | the current state of the window (M214) |
| `set_window_state` | apply a minimize/maximize/fullscreen command (M214) |
| `focused` | the window gained or lost focus (M214) |
| `occluded` | the window is hidden behind others: stop wanting frames (M214) |
| `resumed` | the window exists and is visible |
| `resized` | the extent changed |
| `redraw` | render and present one frame |
| `theme_changed` | the OS appearance flipped |
| `cursor_moved` | the pointer moved |
| `cursor_left` | the pointer left the window |
| `mouse_input` | a mouse button changed state |
| `wheel` | the wheel scrolled |
| `key` | a mapped key event |
| `ime` | a mapped IME event |
| `user_event` | a loop user event (the patch today) |
| `about_to_wait` | the loop is idle |
| `initial_tree` | the full a11y tree an AT asked for |
| `a11y_action` | one a11y action request |
| `a11y_updates` | the a11y updates since the last frame |
| `menu` | a native menu action (M220) |

**Placement.** The window, its present target (`wgpu` surface or
`softbuffer` presenter), the persistent softbuffer framebuffer, the AccessKit
adapter, and the event-loop proxy live in `WinitPlatform`/`WinitWindow`. The
pipeline, input state (cursor, click chain, applied IME/cursor deltas), and the
patch hook live in `AlacerApp`.

**Genericity.** `AlacerApp<P: Platform = WinitPlatform>` is generic with the
winit platform as the default type parameter, so `AlacerApp::new(..).run()`
and every existing example keep their exact signature and type. `AppBuilder`
gains `run_on(platform)` beside `run()`; `run()` is `run_on(WinitPlatform)`.
The mock is constructed by the test and driven by `run_on`.

**The callback contract.** `Platform::run(&mut dyn PlatformDriver)` is the
whole loop abstraction. `WinitPlatform` implements it with a private
`WinitHandler` (`ApplicationHandler`) that translates winit events into driver
calls; the mock implements it with a scripted sequence. The winit translation
keeps every behavior the old `AlacerApp` handler had: AccessKit observes every
event, key/IME mapping rides the tracked modifiers, resize reaches the present
target, and the a11y drain happens at the frame boundary.

### The `raw-window-handle` escape hatch

`PlatformWindow::window_handle()` and `display_handle()` return
`raw_window_handle` 0.6 values (`RawWindowHandle`, `RawDisplayHandle`) or a
`HandleError` when the platform has none. A consumer that needs the native
window (embedding Alacer in another toolkit, a custom surface, a platform
integration the trait does not name) reads those values instead of
downcasting to winit. The winit implementation returns the window's real
handles; the mock returns `HandleError::Unavailable` honestly. The trait is
the stable door; winit's concrete `Window` stays an implementation detail.

## Consequences

- The loop can be driven headlessly: the exit suite runs a full frame
  (resume, tick, present, a11y drain, idle) through `MockPlatform` with no
  window and no winit event loop.
- A future platform (display-link pacing, layer-shell) implements three
  traits instead of forking the app. M205's DPI query, M210's device loss,
  M213's N windows, and M214's lifecycle each have a named seam to grow.
- The winit path is unchanged in behavior: same window attributes, same
  backend selection and env override, same event mapping, same present
  ladder, same a11y routing.
- The trait method sets are pinned both ways: the ADR table and the source
  must name the same methods, so a method cannot be added to one without the
  other.
- **Not done here.** No second real backend (the trait is winit plus a
  mock); no multi-window (M213 owns N); no DPI mapping beyond exposing
  `scale_factor` (M205); no window lifecycle interception (M214); no native
  menus, dialogs, or tray (M220–M221); extra mouse buttons still answer no
  widget contract (the pointer vocabulary names left/right/middle). The mock
  is a test fixture, not a shipped platform.

