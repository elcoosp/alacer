# ADR-0216: M256 scope — startup to first frame: a measured budget and a lazy a11y/inspector seam

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M256 ("Startup-to-first-frame: measure + budget; lazy inspector/a11y-adapter init"); G23
- **Depends on:** ADR-0168 (M165: the §13.5 budget ledger and its checker)
- **Companion data:** `benchmarks/budgets.json` (the `startup_to_first_frame` row)
- **Companion checker:** `scripts/check_budgets.py` (+ `scripts/test_check_budgets.py`)
- **Companion suite:** `crates/alacer-testing/tests/m256_exit_criteria.rs`
- **Companion probe:** `crates/alacer/examples/budget_probe.rs` (unchanged)

## Decision

M165 put startup-to-first-frame in the ledger as an `anchor` with `target:
null`: §13.5 publishes no startup number, so the row was evidence, not a
gate. M256 closes that row and makes the two startup-only costs lazy.

**The measurement.** `budget_probe` mounts the counter-shaped UI on the
headless harness and times `main` entry to the first idle frame. On this
host (Apple M4, macOS 26.6.2, fingerprint `7318e385163e60b2`) M165 recorded
37.22 ms (median of 5) on a quiet run. M256 re-ran it as 31 interleaved
pairs of the pre-change and post-change binaries, so the host's load hits
both sides equally:

| Binary | median | p25 | p75 |
|---|---|---|---|
| before (eager adapter) | 52.991 ms | 48.668 | 58.727 |
| after (lazy adapter) | 54.412 ms | 51.922 | 58.034 |

The paired median delta is **+2.03 ms**, inside the host's run-to-run
spread (the machine was under concurrent load, load average ~20; the
absolute numbers are therefore higher than M165's quiet 37.22). The honest
conclusion: **the lazy adapter is not a startup-time win on this host.**
First-layout text shaping dominates the frame (~40 ms of the first tick in
a phase breakdown; the accessibility pass is ~6 µs), so deferring the
adapter changes structure, not the felt startup.

**The lazy seam.** Two opt-in costs now initialize on first use:

- `alacer_a11y::LazyAccessKitSink` is the default sink in
  `alacer::pipeline_default` and `TestHarness`. It records the bounded
  `(snapshot, delta)` window (the same `UPDATE_RING_CAP`) instead of
  converting each frame into AccessKit nodes. The first read through
  `A11ySink::as_any_mut` (the platform's frame-boundary drain, a harness
  query) replays the window in order into a real `AccessKitSink` and
  materializes once. A `LazyInitProbe` cloned before installation reports
  `0` until then and `1` after; the harness exposes it as
  `TestHarness::a11y_initializations()`. The replay is the eager sequence
  verbatim, so an adapter that does attach sees exactly what it saw before.
- `alacer_inspect::LazyInspector` holds `InspectorOptions` and binds the
  server (and spawns its accept loop) only when `attach`/`url` is first
  called. `InspectorProbe` is the same observable counter. `attach_inspector`
  itself is unchanged: this is the deferred form for an app that configures
  the inspector at startup but opens it on demand.

**The budget.** §13.5 still declares no startup number, so the row carries a
documented, host-local target: **75 ms**, 2× M165's quiet-host median
(37.22 ms) rounded up, with the value 54.412 ms from the after run. It is
`hard` (a real budget) but scoped to the Apple M4 that measured it: on the
declared rig the checker reports it as a foreign-host advisory, exactly the
same-host rule every other budget row follows. The target is this host's
until §13.5 declares the rig's.

## Consequences

- Startup is a budget row with a number, a host and a command; a regression
  past 75 ms on this host is an OVER, not a surprise.
- A headless app that never reads its a11y updates pays one bounded buffer,
  not a tree build, and an app that never opens the inspector pays nothing.
  The counters make both facts testable without a wall clock.
- The lazy sink preserves the eager contract exactly (ordered replay,
  bounded window, one materialization), so the existing a11y and platform
  suites pass unchanged.
- The m165 suite's "startup is not yet budgeted" assertion moved to the new
  target; that is the only edit outside M256's own files.

## Not done here

- No startup optimization: the measurement says text shaping owns the
  number, and that is the layout/text tier's work, not the a11y adapter's.
- No §13.5 number declared: the 75 ms target is this host's, and the
  declared rig still owns any absolute startup budget.
- No windowed/GPU startup measurement: the probe is the headless software
  raster path, as in M165.

## Reversal (2026-12-21): the a11y adapter stays eager

The first cut made `LazyAccessKitSink` the harness and pipeline default.
Two findings reversed that half of the decision, the inspector half stands:

1. **No measured startup win.** Interleaved pairs of before/after probes
   showed +2.03 ms (inside the spread): first-layout text shaping (~40 ms of
   the first tick) dominates, the a11y pass is ~6 µs.
2. **It retains state the warm-frame contract refuses.** To answer a later
   read the deferred adapter must keep a window of snapshots; the retained-
   growth bound in `zero_alloc_interaction` and `zero_alloc_warm_frame`
   exists exactly to catch that, and it went red (net +2,392 bytes for one
   keystroke). Buffering a delta per frame allocated too.

Decision: `AccessKitSink` is the default again in `pipeline_default` and
`TestHarness`. `LazyAccessKitSink` stays as an opt-in type (it now keeps a
bounded ring of `Arc<TreeSnapshot>` and materializes by one initialize over
the newest snapshot, so it no longer clones a delta per frame); the
`LazyInspector` stays the default for inspector attachment - it is not in
the frame path and its laziness is the real, tested win. The m256 suite pins
both halves: the harness sink is eager, the lazy type still defers and
rebuilds completely, and the inspector attaches on first use.
