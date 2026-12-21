# ADR-0190: M262 scope — the frame is a trace, and the trace leaves the process

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M262
- **Companion suite:** `crates/alacer-testing/tests/m262_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/frame_trace.rs`
- **Crates:** `alacer-core` (the spans), `alacer-inspect` (the export and
  the protocol answer)

## Context

The pipeline has traced since its first frame: every pass opens a
`tracing` span on the `alacer::pass` target, and the frame ledger prices
each run. But the spans said only *which* pass opened, not what it reached
(nodes, masks) or how long it took, and the recorded journal had no way
out of the process. An operator with a slow frame could read the ledger in
the inspector's panel, but could not hand the frame to the tool they
actually profile with. The pass contract's own vocabulary also had a hole:
`PassKind::Action` existed and `interframe` documented dispatch-driven
event *and* action runs, yet the a11y action route never ledgered itself.

## Decision

**Name every phase, enrich its span, and export the journal.**

- **The span vocabulary** (`crates/alacer-core/src/passes.rs`), all on the
  existing `tracing` infrastructure (no second system):
  - `alacer::frame` / `frame` — the frame root, fields `number`,
    `viewport_width`, `viewport_height`, `dirty_nodes`, `passes_ran`,
    `elapsed_nanos`.
  - `alacer::frame` / `input_drain` — the frame-batched input drain,
    fields `events`, `remaining`, `degraded`, `elapsed_nanos`.
  - `alacer::pass` / `pass` — one per pass kind, fields `pass`, `nodes`,
    `masks`, `ran`, `elapsed_nanos`. The tick's eight ride `run_pass`;
    the event halves and the a11y action route open their own.
  - `alacer::a11y` / `a11y_emit` — the sink's apply, fields `nodes`,
    `updated`, `removed`, `elapsed_nanos` (the lengths rule: the tree
    never rides the span).
- **The action ledger** (`PassPipeline::dispatch_a11y_action`): pass 10 now
  records a `PassRun` into `interframe` exactly as the event passes do, so
  the next frame's summary carries it. The entry's `ran` is the door's
  `consumed` verdict: a refused ask queues no work and leaves the frame
  idle.
- **The export** (`crates/alacer-inspect/src/trace.rs`):
  `chrome_trace(&[RecordedFrame]) -> serde_json::Value` emits the Chrome
  Trace Event Format document `{"traceEvents": [...], "displayTimeUnit":
  "ms"}`. Metadata `M` events name the process and thread; every frame is
  a complete `X` event and every ledger pass a nested `X` event, all on one
  `tid`/`pid` lane. The journal records durations, not instants, so frames
  are laid on a synthetic monotonic timeline and timestamps convert
  nanoseconds to Chrome's microseconds. `CausalRecorder::chrome_trace()`
  is the ring-reading door.
- **The protocol** (additive at version 1, ADR-0010's rule): the `trace`
  control answers one `WireEvent::Trace { trace }` event carrying the
  document verbatim. The ask reads without disturbing, like `stats` and
  the dump family.
- **The example** (`frame_trace.rs`): a short headless app with a queued
  pointer event and an AT press writes `frame_trace.json`, ready for
  `chrome://tracing` or Perfetto.

## Consequences

- A slow frame is now readable outside the process, with the pass nesting
  and the wall times a profiler expects; a pass span names its reach
  without changing the ledger's contract.
- The export is a pure function of the recorded journal, so it is testable
  without a browser: the m262 suite pins the `X`/`M` shape, the
  `pid`/`tid`, the non-negative durations, and all ten pass kinds in the
  exported phases.
- The action route now appears in the frame ledger. Existing tests read
  the ledger as a subsequence or by pass lookup, so the added row is
  additive; an idle frame is unchanged because a refused action's `ran`
  stays false.
- **Not done here.** The export lays frames on a synthetic timeline (the
  journal has no absolute instants); the inspector's embedded client does
  not render the trace (M276's panel v2 is the natural home); and the
  spans remain `trace`-level, so their cost is the existing disabled-span
  branch.
