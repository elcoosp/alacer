# ADR-0266: M215 scope — the monitor model is polled, the move is a scale change

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M215
- **Depends on:** ADR-0225 (M205 scale factor), ADR-0258 (M213 multi-window), ADR-0197 (M186 the platform seam)
- **Companion suite:** `crates/alacer-testing/tests/m215_exit_criteria.rs`

## Context

M205 made the scale factor a real fact: logical coordinates are the app's,
physical pixels are the window's, and the platform boundary is the one
conversion point. It also noted the per-monitor case in one sentence: winit's
`scale_factor` is the monitor's, and moving a window across monitors is
exactly a `ScaleFactorChanged`. M213 then made the loop drive N windows, each
with its own present target. What no milestone had yet done was name the
monitors themselves.

The row asks for three things: a monitor list, a cross-monitor move, and a
mid-frame scale change. The first has a hard limit in the adopted core:
**winit 0.30 has no monitor-hotplug event**. There is no `MonitorAdded` /
`MonitorRemoved` to subscribe to. It exposes `available_monitors`,
`primary_monitor`, `current_monitor`, and per-`MonitorHandle` facts
(`name`, `position`, `size`, `scale_factor`, `refresh_rate_millihertz`), and it
emits `Moved` and `Resized` for a window. A list that pretends to be an event
stream would be a lie; a list that is only built once would go stale on the
first plug.

The other two are already in the M205 handler's shape: `ScaleFactorChanged`
adopts the new factor, resizes the present target, drives the resize path and
requests a redraw; a pending frame is upgraded to full damage at the next
present. M215's job is to make the monitor facts explicit, keep that behavior
across a move, and pin the frame-boundary rule.

## Decision

### The monitor model

`alacer_platform::monitor` (re-exported as `Monitor`, `MonitorId`,
`MonitorList`, `MonitorSpec`, `MonitorDelta`, `PendingScale`) is a pure model
with no winit type in it:

| Type | Fact |
| --- | --- |
| `MonitorId(u64)` | identity within a platform session |
| `Monitor` | `id`, `name: Option<String>`, `origin`, physical `size`, `scale: ScaleFactor` |
| `MonitorSpec` | one OS observation, before identity is assigned |
| `MonitorList` | the monitors in OS order, the primary id, a revision, the id counter |
| `MonitorDelta` | `added`, `removed`, `scale_changed` |
| `PendingScale` | a scale staged between passes, applied at the frame boundary |

`winit`'s `MonitorHandle` is opaque and has no id, so the model assigns one.
A refresh matches each observation to the previous monitor by **name and
origin** (origin and size when unnamed), reuses the id, and reports what
changed. A monitor that stayed keeps its id through a scale or resolution
change; a renamed or rearranged monitor reads as removed plus added. That is
the honest limit of the underlying API, documented on `MonitorId`, not a
hotplug the platform failed to see.

`MonitorList::refresh` is the only mutator and returns the delta. The list
follows the OS's order, so an index into the observations is an index into the
list; the window's current monitor is that index.

### The refresh points (there is no event)

Because winit 0.30 has no hotplug event, the list is a **polled fact**. The
platform refreshes it:

- on **resume**, after the window exists (the first query);
- on every **`Moved`**, the OS's own hint that the window crossed monitors
  (and that the arrangement may have changed);
- on every **`Resized`**, beside the existing scale re-read;
- on every **`ScaleFactorChanged`**, before the present target is resized;
- through the explicit **`PlatformWindow::refresh_monitors`** door, which
  re-queries and returns the reconciled list without waiting for an event.

`PlatformWindow::monitors` reads the last model (a clone) and
`PlatformWindow::current_monitor` the window's monitor as of that refresh.
Both have empty/`None` defaults, so a platform with no monitor concept stays
honest and every existing implementation keeps compiling.

### The cross-monitor move

A move is two OS facts and one rule:

1. `Moved` refreshes the monitor list and the current monitor.
2. If the destination's DPI differs, winit emits `ScaleFactorChanged`; the
   handler adopts the monitor's factor, resizes the present target to the
   OS's physical extent, drives `PlatformDriver::resized` (which marks the
   frame dirty) and requests a redraw. This is M205's conversion, now with
   the monitor named.
3. **A move is not a present.** The handler never calls
   `PendingFrame::presented`; `WinitWindow::present` still reads the owed
   flag and upgrades the plan to `Damage::FULL`. So a damaged frame owed
   before the move is repainted after it, at the destination's scale, with no
   lost region.

### The mid-frame scale change

`PendingScale` makes the rule explicit: **one frame, one factor**. A
`ScaleFactorChanged` arriving between passes stages the new factor instead
of writing the carried one. Input conversion reads `PendingScale::effective`
(the staged fact, never stale), and the top of `present` calls `take` once,
before any geometry converts. Two changes before a boundary keep only the
last: it is the OS's current fact, not a history to replay. The present
target still resizes immediately to the OS's physical extent, and the
pipeline still lays out from `window.scale_factor()` (the OS's live query),
so layout and paint agree at the boundary.

### Headless simulation

The exit suite's mock window carries the same facts `WinitWindow` does:
a `MonitorList`, a `PendingScale`, and a `PendingFrame`. It scripts the
move exactly as the loop routes it (stage scale, resize target, `resized`,
redraw), and proves:

- the monitor list round-trips through the `PlatformWindow` door and a
  plug/unplug/scale-change reconciles by identity;
- a move to a 2.0 monitor presents at the doubled physical extent;
- a partial frame skipped before the move stays owed and the post-move
  present paints in full;
- `PendingScale` applies the last staged factor at the boundary.

## Consequences

- The platform now names the monitors, reports their origin/size/scale/name,
  keeps ids stable across refreshes, and tells a consumer what changed.
- A cross-monitor move is the M205 scale change plus a refreshed monitor
  model; the pending-frame rule already kept damage, and the suite pins it.
- A consumer that wants a hotplug answer between events calls
  `refresh_monitors`; the default is the empty list, so nothing regresses.
- **UNVERIFIED, `[H]`/`[HW]` manual leg:** a real display plug/unplug and a
  real cross-monitor drag were not observed for this cut. The suite is the
  simulated leg only; the manual leg stays open until a human unplugs a monitor
  on real hardware.
- **Not done here.** No monitor-specific window placement or fullscreen
  mode selection; no refresh-rate or HDR facts beyond what the model keeps;
  no OS-level hotplug subscription (winit 0.30 does not offer one); no
  Windows per-monitor-v2 declaration (M234, ADR-0244).
