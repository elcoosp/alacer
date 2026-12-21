# Windows DPI awareness (M234)

|            |                                                               |
| ---------- | ------------------------------------------------------------- |
| Milestone  | M234 "Windows DPI awareness: per-monitor-v2 via winit; WM_DPICHANGED" |
| Scope ADR  | `docs/adr/ADR-0244-m234-scope.md`                              |
| Base       | M205 / `ADR-0225` (the logical/physical contract)              |
| Host       | macOS (this cut): the Windows leg below is **UNVERIFIED**      |

This record separates what is provable on the machine that wrote the code
from what needs a Windows host. Nothing in the second half is claimed as
measured.

## 1. Where per-monitor-v2 comes from

Alacer does not set DPI awareness itself. `alacer-platform` builds the
event loop with winit's default attributes
(`EventLoop::with_user_event().build()` in
`crates/alacer-platform/src/lib.rs`), and in winit 0.30.13 the Windows
default is `dpi_aware: true`
(`platform_impl/windows/event_loop.rs`, `PlatformSpecificEventLoopAttributes::default`).
Building the loop calls `become_dpi_aware()`
(`platform_impl/windows/event_loop.rs`, guarded by `if attributes.dpi_aware`),
whose Windows implementation is
`platform_impl/windows/dpi.rs::become_dpi_aware`:

1. `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`
   on Windows 10 1607+;
2. if v2 is unavailable (pre-1703), the same call with
   `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE` (v1);
3. on Windows 8.1+, `SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE)`;
4. on Vista+, `SetProcessDPIAware()`.

`enable_non_client_dpi_scaling(hwnd)` is called when the window is created
(`platform_impl/windows/window.rs`), so the title bar and borders scale
with the client area. Alacer never calls `with_dpi_aware(false)`; the
`m234` suite greps the platform source for that opt-out and fails if it
appears.

**This is a runtime call, not a winit manifest.** winit 0.30.13 ships no
application manifest; the awareness comes from the API calls above. The
per-monitor-v2 behavior is therefore Alacer's default by inheritance, not
something `alacer-platform` configures.

### Does the app manifest (M224 / M236) have to declare it?

The manifest is owned by other milestones (M224 macOS bundle, M236 Windows
packaging); this record only states the requirement so their authors can
meet it:

- **Either omit `dpiAware` / `dpiAwareness` entirely** and let winit set
  per-monitor-v2 at runtime, **or declare `PerMonitorV2` explicitly**
  (`<dpiAwareness>PerMonitorV2</dpiAwareness>` in the `windowsSettings`
  section).
- **Never declare `true`, `false`, `system`, or `permonitor` (v1).** Windows
  applies a manifest's awareness at process start; the later
  `SetProcessDpiAwarenessContext` call is then refused and winit's fallback
  chain cannot upgrade it. A system-aware manifest silently disables
  `WM_DPICHANGED` and brings back bitmap-stretched, blurry windows on a
  mixed-DPI desktop.
- Per-monitor-v2 needs Windows 10 1703+. Older hosts fall back to v1, which
  still delivers `WM_DPICHANGED` but without non-client scaling fixes.

## 2. `WM_DPICHANGED`

`WM_DPICHANGED` is delivered by Windows when the window crosses into a
monitor with a different DPI (or the DPI of its monitor changes). winit's
handler (`platform_impl/windows/event_loop.rs`, the `WM_DPICHANGED` arm):

- reads the new DPI from `wParam` and updates the window's stored scale;
- treats `lParam` as the OS's **suggested window rect** (`RECT`), adjusts
  it to remove the non-client margins, and derives a physical inner size
  that preserves the window's *logical* extent (except for fullscreen or
  maximized windows, where it keeps the old physical size);
- sends `WindowEvent::ScaleFactorChanged { scale_factor,
  inner_size_writer }`, where the writer's default is that derived size;
- after the handler returns, `SetWindowPos` moves/resizes the window to
  the suggested position and the (possibly overridden) inner size, which
  produces the following `WindowEvent::Resized`.

Alacer's handler in `crates/alacer-platform/src/lib.rs`:

1. binds `inner_size_writer` and **drops it**, honoring the OS/winit
   suggested rect instead of fighting it (an explicit
   `request_inner_size` would override the fullscreen/maximized case);
2. applies the new factor to the carried window scale (`set_scale`) so the
   pointer, wheel, IME and damage conversions use the new factor;
3. re-sizes the present target to the extent winit currently reports and
   drives the resize path, which marks the frame dirty (no lost damage);
4. requests a redraw.

The `Resized` event that follows is authoritative for the final extent; the
`Resized` arm re-reads `window.scale_factor()`, so a resize racing the scale
event never lays out against a stale factor. Layout stays logical, the
present target stays physical.

## 3. Code-verified on this host

- The logical/physical contract and its conversions (M205, ADR-0225):
  layout, a11y bounds and hit-testing are logical; the present target is
  physical.
- The handler shape: `inner_size_writer` is bound and dropped, the scale is
  applied to the window, and the resize path is driven
  (`m234_exit_criteria` greps the source).
- The event loop keeps winit's DPI-aware default: no `with_dpi_aware(false)`
  in the platform source.
- The scale path at the pipeline level at **1.0, 1.5 and 2.0**: layout and
  a11y bounds unchanged, present extent `viewport × scale`, physical pointer
  round-trips and hits the same node, and logical damage scaled to physical
  damage without under-coverage (`crates/alacer-testing/tests/m234_exit_criteria.rs`).
- Snapshots: 1.0 reuses `m1_00_hello_label.png`, 2.0 reuses
  `m205_scale_2_0.png`. 1.5 is checked dimensionally only; fractional
  pixel snapping is M206's.

## 4. UNVERIFIED: needs a Windows host

None of the following was observed here (macOS). They are **UNVERIFIED**,
not assumed:

| Claim | Why it needs Windows | Exact ask |
| --- | --- | --- |
| Process really runs per-monitor-v2 | the API call and the manifest outcome are Windows-only | On Windows 10 1703+ / 11, log `GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext())` at startup and confirm `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`. |
| `WM_DPICHANGED` is delivered and the suggested rect lands | needs a real mixed-DPI desktop and a win32 message loop | Two monitors at different scale (e.g. 100% and 150%): drag the window across, confirm a `ScaleFactorChanged` followed by `Resized`, and that the window is not bitmap-stretched (crisp text). |
| Per-monitor move updates layout/present/hit-test live | needs the real monitor switch | With the app running, click a known button after the move: it must highlight at the cursor, and the present extent must equal `inner_size` at the new scale. |
| Non-client area scales | needs the real title bar | Resize/drag on the HiDPI monitor; the title bar and borders must scale with the client, not double or blur. |
| Snapshots at 100% / 150% / 200% | the corpus is blessed on Linux and only approximated elsewhere | Run the m234 suite on Windows at each scale and record the pixel-diff ratios against the blessed frames; bless Windows-specific frames only if the fonts genuinely differ. |

The Windows leg stays **blocked / UNVERIFIED** in the ratchet until a
Windows host produces that evidence. No Windows measurement is claimed in
this cut.
