# ADR-0225: M205 scope — DPI: logical is the app's, physical is the window's

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M205; `docs/architecture.md` §12
- **Depends on:** ADR-0197 (M186 platform seam), ADR-0173 (M169 geometry guards)
- **Companion suite:** `crates/alacer-testing/tests/m205_exit_criteria.rs`

## Context

The platform seam (M186) already exposed `PlatformWindow::inner_size` as
**physical** pixels and `PlatformWindow::scale_factor` as the DPI query, but
nothing consumed the factor: `AlacerApp` fed the physical extent straight to
`PassPipeline::tick` as the layout viewport, fed winit's physical pointer
position straight to hit-testing, and presented the logical scene into the
physical target without a transform. At 1.0 that is invisible; at 1.25 or 2.0
the app lays out in device pixels (everything half-size on a Retina display),
a click lands at twice its logical position, and pixel scroll deltas move
twice as far. `scale_factor`/`ScaleFactor`/`Dpi` had zero hits in
`alacer-platform/src` beyond the query itself.

The row asks for `ScaleFactorChanged` handling, logical↔physical conversion
at layout/paint/hit-test/a11y bounds, and per-monitor DPI.

## Decision

### The contract

- **Logical coordinates are the app's.** Layout, style, hit-testing, pointer
  routing, the scene, damage regions, and a11y tree bounds are all logical
  pixels. The pipeline never learns the window's factor.
- **Physical pixels are the window's.** The present target (surface or
  softbuffer), the pointer's raw position, and pixel scroll deltas arrive
  physical.
- **One conversion point: the platform boundary.** `ScaleFactor`
  (`crates/alacer-core/src/geom.rs`) is the currency; `alacer-platform`
  converts on the way in and on the way out. Nothing else divides or
  multiplies by a DPI factor.

The factor is **total**: non-finite or non-positive is `ScaleFactor::ONE`
(no NaN ever reaches a coordinate). The window carries its factor
(`WinitWindow::scale`) so one frame converts with the factor it was laid out
under; `ScaleFactorChanged` is one field write plus the resize path.

### The conversion table

| Fact | Space at the pipeline | Boundary conversion | Space at the window |
| --- | --- | --- | --- |
| Layout viewport | logical `Size` | `inner_size / scale` | physical `(u32, u32)` |
| Pointer position | logical `Point` | `physical / scale` (after the existing quantization) | physical `f64` |
| Wheel pixel delta | logical `Vector` | `physical / scale` | physical `f64` |
| Wheel line delta | logical `Vector` | unchanged (a line is logical) | — |
| Scene primitives | logical | `scale_scene` multiplies geometry (quad rects/radii/strokes/clips, glyph origins/sizes, image destinations) | physical |
| Damage regions | logical | `Damage::scaled` (re-clamped to the physical viewport) | physical |
| Present target | — | `window.inner_size` | physical `(u32, u32)` |
| a11y tree bounds | logical | none — the tree stays logical | logical |
| IME caret | logical | winit `LogicalPosition`/`LogicalSize` | logical |
| Window config sizes | logical | winit `LogicalSize`/`LogicalPosition` | logical |

`scale_scene` scales a glyph's **font size**, not a rasterized bitmap: the
text seam re-rasterizes at the larger size, so HiDPI text is crisp. Colors
and paint order are untouched. `Damage::scaled` can only merge regions
(over-paint is safe; under-paint is the bug the damage model refuses), and
the full-frame fallback stays full.

### `ScaleFactorChanged` is a resize

winit reports a monitor move or DPI change as `ScaleFactorChanged`, not as a
logical resize. The handler:

1. records the new factor on the window (the monitor's fact);
2. resizes the present target to the current physical extent;
3. drives `PlatformDriver::resized` (the same path a window resize takes,
   which marks the frame dirty);
4. requests a redraw.

So no damage is lost and no panic is possible: the next frame lays out at
`physical / new_scale` and presents the scaled scene into the physical
target. The OS's suggested inner size is left to winit (the
`inner_size_writer` is dropped) and arrives as the following `Resized`. A
`Resized` event also re-reads `window.scale_factor()`, so a resize racing the
scale event never lays out against a stale factor. **Per-monitor DPI** is
this same fact: winit's `scale_factor` is the monitor's, and moving the
window across monitors is exactly a `ScaleFactorChanged`.

### Headless simulation

`alacer-testing::TestHarness` gained `scale_factor`,
`set_scale_factor`, `with_scale_factor`, `physical_viewport`, `to_physical`,
`to_logical`, and `click_physical`. The viewport stays logical; only
`pixels()` presents at `viewport × scale` by scaling the scene, so layout,
hit-testing and a11y run at the scale exactly as they do in production
without a framebuffer of the wrong size.

### Snapshot deltas

The fixed scene is the M1 hello frame at 240×320, so the 1.0 frame is the
**existing** `m1_00_hello_label.png`: at 1.0 the harness takes the pre-M205
code path and the suite asserts the pixels are byte-identical to the plain
harness. Two new blessed frames pin the larger grids:

| Snapshot | Scale | Physical extent | Logical layout |
| --- | --- | --- | --- |
| `m1_00_hello_label` (existing) | 1.0 | 240 × 320 | unchanged |
| `m205_scale_1_25` (new) | 1.25 | 300 × 400 | unchanged |
| `m205_scale_2_0` (new) | 2.0 | 480 × 640 | unchanged |

## Consequences

- A HiDPI window lays out in logical pixels, hit-tests the physical pointer
  correctly, scrolls the right distance, and paints a crisp scaled scene.
- The a11y tree stays in one space (logical), so an AT consumer sees stable
  bounds across a monitor move; the platform adapter owns any physical
  presentation of them.
- The 1.0 path is byte-identical by construction (the `is_one` branches),
  so the existing snapshot corpus and every pre-M205 test keep their pixels.
- **Not done here.** No fractional-scale pixel snapping or damage rounding
  (M206 owns the integer wrap and snapped damage at fractional scales); no
  Wayland fractional-scale protocol (M207); no Windows per-monitor-v2
  awareness declaration (M234); no monitor enumeration or hotplug list
  (M215). The harness's scale is a present-side simulation, not a second
  windowing backend.
