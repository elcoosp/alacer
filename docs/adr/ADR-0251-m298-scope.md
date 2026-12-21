# ADR-0251: M298 scope — sysmon: a live chart, a virtual table, and a tray model

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M298 — example app `sysmon`
- **Companion suite:** `crates/alacer-testing/tests/m298_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/sysmon.rs` (the shared half in `crates/alacer/examples/sysmon/app.rs`)

## Decision

The roadmap's second real app is a small system monitor assembled from
three seams the framework already ships: the M82 `Canvas` for a live
metric chart, the M264 `VirtualList::table` for a process list that never
mounts a row per process, and the M221 tray model for a status item whose
menu pauses sampling or quits. M298 is the consumer that proves the three
compose in one app, and the exit gate is the app's own headless suite.

**The data source is a trait, not a dependency.** `ProcessSource` names
two honest implementations. `SyntheticSource` is a seeded LCG producing
`DEFAULT_ROWS` (10,000) process rows; the same seed replays the same
stream on every platform, which is what the suite pins. On macOS only,
`PsSource` reads the OS's process list through `std::process::Command`
(`ps -A -o pid=,comm=,%cpu=,rss=`), parses pid/name/cpu/resident set into
the same `ProcessRow`, and is selected by the example's `--real` flag.
Every other OS prints one line saying the real source is macOS-only and
falls back to the synthetic stream; a failing `ps` returns the empty
snapshot rather than invented rows. No crate is added for any of it.

**The chart is a Canvas painter over a shared history.** `SysmonModel`
keeps two fixed 64-sample rings (mean CPU, total resident memory), rolled
once per advancing tick. `chart_painter` reads them at paint time through
the same `PaintCtx` every widget paints with, draws a four-band grid and
each series as a step line of thin quads normalized to its own maximum.
The painter's identity is stable, so a data tick repaints by requesting
`PAINT` on the canvas node, never by rebuilding the widget.

**The table is the window, not the set.** The app mounts
`VirtualList::table` with the snapshot's row count, a 22 px row height and
a 330 px viewport. The container declares the full set; only the
viewport's rows plus overscan are mounted, and the pool is recycled. A new
snapshot changes every row's text, so the hook empties and re-mounts the
window on a generation change (the pool stays bounded at every step) —
the M264 handle has no content-refresh door, and this example does not
grow one.

**The tray is a model first.** `tray_menu` builds the ordered
`TrayMenu` (open, pause/resume checked while paused, separator, quit),
`tray_icon` a generated 16 × 16 RGBA disc, `tray_config` the whole
`TrayConfig`, and `tray_action` maps ids onto the app's `TrayAction`.
That model builds with or without the native leg. The example's live
`TrayHost` (show, poll, `set_menu` on pause, quit) is behind the `tray`
feature; a feature-less build prints that the model exists and runs on.
The tray must be polled on the event-loop thread, so the patch hook drains
it beside the pipeline writes.

**The update loop keeps the idle contract.** A timer thread advances the
shared model once per 100 ms and fires the patch channel (the dashboard's
shape). The hook is the only pipeline writer: it writes the frame signal,
requests the chart's `PAINT`, and re-mounts the table window when the data
generation moved. While paused, `SysmonModel::advance` returns `false`
without touching the rings, the generation or the process snapshot; the
hook sees the unchanged generation and writes nothing, so the fired patch
settles into an idle frame with no repaint. Resuming advances again and
the next frame paints.

**The suite drives the same app.** `m298_exit_criteria.rs` includes
`examples/sysmon/app.rs` by path, mounts it through the real pipeline in a
`TestHarness`, and pins: the seeded stream is deterministic (same seed
twice, a different stream for another seed); the chart consumes samples
and renders non-background pixels; a 10,000-process table mounts fewer
than 100 rows and stays bounded after a 5,000-row scroll; the tray model
validates and maps its ids; and pausing leaves the model's frame fixed and
the next tick idle. Sharing by path keeps the app code in the row's crate
(examples) instead of promoting a demo into a library crate.

## Consequences

- The example is a real app with an exit suite, not a screenshot: every
  claim above is asserted headlessly.
- The synthetic source is the reproducible default; the macOS `ps` source
  is an opt-in showing the same trait carrying real data.
- The chart's cost is the canvas's primitives (a bounded history), and the
  table's cost is the window (bounded by the viewport), independent of the
  10,000 declared processes.
- **Not done here.** No new widget or platform API; no content-refresh door
  on `VirtualList` (the two-phase re-mount is the app's workaround); no
  snapshot scenario for the new window (the suite asserts structure and
  pixels, not a blessed image); the live tray status item is
  `UNVERIFIED` headlessly (it needs a desktop session and the `tray`
  feature), and the `ps` source is macOS-only and not exercised by CI.
- The roadmap ratchet and status ledgers are updated by the coordinating
  session, not this milestone branch (the task's scope rule).
