# ADR-0244: M234 scope — Windows DPI awareness is winit's call, our handler's honesty

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M234; `docs/architecture.md` §12
- **Depends on:** ADR-0225 (M205 DPI contract), ADR-0197 (M186 platform seam)
- **Companion suite:** `crates/alacer-testing/tests/m234_exit_criteria.rs`
- **Companion record:** `docs/production/windows-dpi.md`

## Context

M205 established the contract that makes DPI tractable: layout, hit-testing,
the scene, damage and a11y bounds are **logical**; the present target and raw
pointer are **physical**; `ScaleFactor` is the one currency and the platform
boundary the one conversion point. It also made `ScaleFactorChanged` a
resize: record the factor, re-size the present target, drive the resize path,
request a redraw. On macOS and Linux that is the whole story.

Windows adds one fact: the scale change arrives as `WM_DPICHANGED`, and the
OS hands the application a **suggested window rect** for the new DPI. winit
0.30.13 owns that message. It converts the suggested rect into a physical
inner size that preserves the logical extent (keeping the old physical size
for fullscreen/maximized windows), offers it through
`ScaleFactorChanged.inner_size_writer`, and applies it with `SetWindowPos`
after the handler returns, which produces the following `Resized`.

Separately, per-monitor-v2 awareness is not something Alacer configures.
winit's Windows event-loop attributes default to `dpi_aware: true`, so
building the loop calls `become_dpi_aware()` and requests
`DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` (with OS-version fallbacks). It
is a runtime call, not a winit manifest. An application manifest that pins a
lower awareness would win at process start and silently disable
`WM_DPICHANGED`; M224/M236 own those manifests.

## Decision

### The handler honors the suggested rect

The `ScaleFactorChanged` arm binds `inner_size_writer` and **drops it**.
Dropping applies winit's default, i.e. the size derived from the OS suggested
rect. The handler then applies the new factor to the window's carried scale,
re-sizes the present target to the extent winit currently reports, drives the
resize path (marking the frame dirty), and requests a redraw. The following
`Resized` is authoritative and re-reads the factor, so a resize racing the
scale event never lays out against a stale one.

Overriding the writer was rejected: an explicit `request_inner_size` would
undo winit's fullscreen/maximized exception and fight the OS about a rect the
application cannot see. Honoring the suggestion is the smaller, more honest
contract.

### Awareness is inherited, never opted out

`alacer-platform` builds the loop with winit's defaults and never calls
`with_dpi_aware(false)`. The requirement on the packaging manifests is
recorded (omit the DPI entries or declare `PerMonitorV2`; never
`system`/`permonitor`/`false`) but the manifests themselves are M224/M236's
files and are not touched here.

### Headless evidence

`m234_exit_criteria` checks the source shape (writer bound and dropped, scale
applied, `WM_DPICHANGED` and "suggested" documented, no awareness opt-out),
and drives the M205 harness through **1.0 → 1.5 → 2.0**: a11y bounds and
layout stay logical, the present extent is `viewport × scale`, a physical
pointer converts and hits the same node, and `Damage::scaled` covers the
scaled logical damage at every factor (the full-frame fallback stays full).
The 1.0 and 2.0 frames pin the existing blessed snapshots; 1.5 is checked
dimensionally because fractional pixel snapping is M206's.

## Consequences

- On Windows the window follows the OS's DPI suggestion, and the frame
  between `ScaleFactorChanged` and `Resized` is already converted with the
  new factor.
- Packaging cannot silently downgrade awareness without the record and the
  suite naming the requirement.
- **Not done here.** No fractional-scale snapping or damage rounding (M206);
  no manifest edit (M224/M236); no monitor enumeration or hotplug (M215).
- **UNVERIFIED (needs a Windows host).** The real `WM_DPICHANGED` delivery,
  a per-monitor move on a mixed-DPI desktop, non-client scaling, and the
  actual awareness context were not observed on this macOS host. The exact
  asks are in `docs/production/windows-dpi.md` §4; the Windows leg stays
  blocked until they are recorded.
