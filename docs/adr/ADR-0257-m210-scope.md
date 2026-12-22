# ADR-0257: M210 scope — device loss is an event, not the end of the app

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M210; `docs/architecture.md` §12
- **Depends on:** ADR-0197 (M186 platform seam), ADR-0225 (M205 DPI at the boundary)
- **Companion suite:** `crates/alacer-testing/tests/m210_exit_criteria.rs`

## Context

The Platform seam (M186) gave the present path a place to live, but nothing
inside it expected the GPU to go away. The wgpu backend wrapped the surface
status in one catch-all (`other => None`) and dropped the frame; a device loss
was invisible until a later wgpu call panicked on a dead device; and the
pipeline forgets a frame's damage as soon as it hands the frame over, so every
skipped present was a permanently unpainted region.

Three events have to be separated, because they mean three different things:

1. **The device is lost** (driver reset, GPU hang, out-of-memory, removal).
   Every GPU object is invalid: device, queue, pipelines, buffers, atlases.
2. **The surface is lost or outdated** (monitor change, resize race, driver
   reset). The device may be fine; the swapchain is not.
3. **The swapchain is merely unavailable this frame** (timeout, occluded
   window, a validation error already reported). Nothing is broken; the frame
   just did not happen.

wgpu reports (1) asynchronously on a device callback, (2) and (3) as the
result of `Surface::get_current_texture`. The app state lives upstream of all
of them in `PassPipeline`; only the present target is at stake.

## Decision

### The loss taxonomy

`alacer_platform::recovery` is a pure module (no wgpu, no winit) that names
the events and decides the response; the wgpu backend classifies and
performs. `DeviceLostReason` maps as:

| wgpu reason | `DeviceLoss` | Meaning | Action |
| --- | --- | --- | --- |
| `Unknown` | `Recoverable` | driver reset, hang, OOM, removal | re-establish the present path |
| `Destroyed` | `Destroyed` | the app called `Device::destroy` | `Ignore` (teardown) |

The distinction is the point: `Destroyed` is *our* shutdown, so recreating a
device would resurrect work the process is dropping; `Unknown` is the
driver's, so the only honest move is to recover. `DeviceLoss::wants_recovery`
is the single predicate.

Surface acquisition normalizes to `SurfaceFault` and answers:

| `SurfaceFault` | Source | `SurfaceAction` |
| --- | --- | --- |
| `Timeout` | `CurrentSurfaceTexture::Timeout` | `Retry` (skip, try next frame) |
| `Occluded` | `Occluded` | `Skip` |
| `Outdated` | `Outdated` | `Reconfigure` |
| `Lost` | `Lost` | `Reconfigure`, escalating to `Recreate` after the budget |
| `Validation` | `Validation` | `Skip` (the error was already reported) |
| `OutOfMemory` | an out-of-memory error | the named refusal |

`Outdated`/`Lost` reconfigure the existing surface and retry next frame; a
surface that stays lost for `RecoveryState::MAX_RECONFIGURES` consecutive tries
is rebuilt (`BackendError::SurfaceLost`). `OutOfMemory` is
`BackendError::OutOfMemory`, a named error rather than a retry loop. wgpu 30's
acquisition enum has no OOM arm, so in practice OOM arrives as a device loss
(reason `Unknown`) and is recovered there; the named error is the taxonomy's
honest word for the fault when a wgpu error classifies as OOM. This suite does
not claim to have observed a real OOM.

### The recovery choice: software first

On a recoverable loss the present path **falls back to the software
presenter** whenever this build has one (`DeviceAction::FallBackToSoftware`):

- The software path has **no device to lose**: a driver that reset once can
  reset again, and a fallback that can fail the same way is not a fallback.
- It draws the **same scene through the same pixel contract** (Q8: one
  rasterization path, two honest backends), so the next frame is correct, not
  a degraded approximation.
- It needs **no adapter**: the wgpu device may be gone because the GPU itself
  is.

Only a build compiled without `backend-softbuffer` recreates the wgpu device
and surface, once (`MAX_RECREATES`); a second immediate loss is a broken
driver, so the machine answers `Degraded` and the app keeps running with no
present target instead of spinning on device creation.

### State preservation

Nothing in the recovery path touches `PassPipeline`, the view tree, the
widget state, or the a11y tree: they are upstream of `PlatformWindow::present`
and live in `AlacerApp`, not in the window. The present target is the only
thing rebuilt, and `WgpuRenderer` is constructed fresh (its `frame_valid`
false), so the first frame after recovery is a full render.

Damage is the one piece of frame state that would otherwise be lost: the
pipeline hands it over and forgets it. `PendingFrame` keeps a skipped or
failed frame **owed** and upgrades the next plan to `Damage::FULL`; the full
scene is always in the frame report, so the repaint needs nothing from the
lost frame. The cost is one full repaint after a fault; the alternative is a
permanently unpainted region.

### The injection seam

`LossSignal` is the shared slot the wgpu callback writes and the renderer
reads. `WgpuRenderer::inject_device_loss` writes the same slot, so a test
forces the exact event the driver would with a plain state write, never
`unsafe` GPU teardown. The exit suite drives `LossSignal` + `RecoveryState` +
a fake present target with no GPU at all; the wgpu callback leg itself is
compile-verified here and needs a real device to observe (the M211 lane).

## Consequences

- A driver reset costs one software frame (or one device recreate in a
  wgpu-only build), and the app, its state, and its next frame survive.
- A swapchain timeout no longer loses the frame: it is retried in full.
- The wgpu backend's `render`/`render_partial` now report `PresentOutcome`, so
  the caller can tell a skipped frame from a presented one.
- The recovery contract is provable headlessly, because the policy is pure
  and the backend only performs it.
