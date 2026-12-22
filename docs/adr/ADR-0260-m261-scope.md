# ADR-0260: M261 scope — the alloc ledger on animation, i18n and multi-window

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M261
- **Builds on:** ADR-0088 (the allocation ledger), ADR-0206 (M251 animation), ADR-0258 (M213 multi-window), ADR-0246 (M248 i18n shaping), ADR-0200 (M245 plural messages), ADR-0011 (the corpus rule)
- **Companion suite:** `crates/alacer-testing/tests/m261_exit_criteria.rs`

## Context

The A7 budget's sentence is "the warm paint path for a static UI performs
zero heap allocations". The M84 suite pins the idle tick, and the
interaction suites price a keystroke, but three warm paths the framework now
runs had never been priced: an **animating** frame (M251's timeline
advancing a running tween and spring), an **i18n** frame (a mixed-script
plural message formatted and laid out, M245/M248), and a **multi-window**
frame (M213's two windows over one flux ticking in one loop).

Each path was measured with the existing counter
(`alacer_testing::alloc::AllocationGuard`, dhat's `Alloc` hook) in the
steady state after a warm-up. The RED cut named three genuine per-frame
allocations, all of them reusable buffers rather than inherent work:

| Path | Beat | Before | After |
| ---- | ---- | ------ | ----- |
| animation | `Timeline::tick` (one tween + one spring) | 1 block / 96 bytes, every frame | 0 |
| i18n | `MessageCatalog::format` (plural, mixed script) | 15 blocks / 552 bytes (14 freed, 32 retained) | 0 on a warm call |
| i18n | ICU plural category | 4 blocks / 108 bytes, every query | 0 on a cached locale |
| multi-window | two pipelines ticking in one loop | 0 after the pipelines' one-time warm-up | 0 |

The animation beat's second half is inherent: a value that actually changes
must repaint, and the real pipeline materializes the scene journal, the a11y
delta and the pass ledger for that frame. Measured: **14 blocks / 1,492
bytes**, every block freed inside the frame (net 0 bytes). That is the one
justified budget, below.

## Decision

### Reused buffers, never skipped work

Three fixes, each hoisting a buffer out of a loop the caller already owns:

- **`Timeline::tick_into(&mut self, clock, &mut TimelineFrame)`**
  (`alacer-core/src/animation.rs`) advances a frame into a caller-owned
  buffer. `TimelineFrame::clear` empties the report vector keeping its
  capacity, so an app that ticks every animation frame keeps one frame and
  pays no allocation after its first growth. `Timeline::tick` is now exactly
  `tick_into` with a fresh frame, so its answer is unchanged and every
  existing caller keeps its signature.
- **`MessageCatalog::format_into(&self, locale, id, args, &mut String)`**
  (`alacer-core/src/l10n.rs`) formats into a caller-owned text buffer.
  `format` is the same call with a fresh `String`. The rendering internals
  were made allocation-free for a warm call: the fallback chain is walked as
  borrowed tag slices instead of `Locale::fallback_chain`'s vector; the
  field is split at its first two top-level commas without collecting; the
  plural selectors are a lazy iterator instead of a `Vec`; and numbers are
  written through `fmt` instead of `to_string`. The grammar and the rendered
  text are byte-identical to before (the M245 suite pins them).
- **The ICU plural adapter's cache** (`alacer-text/src/l10n.rs`): the
  resolved cardinal rules are kept per locale tag in a thread-local cache of
  at most eight entries (oldest evicted past the cap), and the decimal text
  the operands parse from is one reused thread-local `String`. A locale's
  rules are constructed once, not per query.

### The three paths as the suite prices them

1. **Animation.** A chip with a color tween and an offset spring is warmed
   for 20 frames, then ten beats are priced: `tick_into` (asserted exactly
   clean), the mutate-seam apply (clean), and the pipeline repaint (the
   budget below). The report really moves the value and the frame really
   repaints - the suite asserts the frame is not idle.
2. **i18n.** `{count, plural, one {# 項目} other {# éléments العربية 🎉}}`
   mounts as a label and lays out through the real text seam; the suite
   asserts its width and that the a11y tree carries the text. Ten warm beats
   format the same message into one reused buffer and tick the settled
   pipeline, both asserted exactly clean.
3. **Multi-window.** Two pipelines over `flux.fork()`, one label each, are
   warmed for 200 ticks (the measured one-time lazy initialization all lands
   within the first ~90), then 100 beats tick both in one loop, each asserted
   exactly clean.

### The justified budget

| Class | Budget | Reason | Retention bound |
| ----- | ------ | ------ | --------------- |
| Animating pipeline repaint | ≤ 20 blocks, ≤ 2,048 bytes per frame (measured 14 / 1,492) | A changed value repaints: the scene journal, a11y delta and pass ledger are materialized for that frame | Every block freed within the frame (`is_balanced`, net 0 bytes); the scene is an `Arc` into the cached snapshot |

Everything else is zero. The i18n rules cache is bounded to eight locale
entries (oldest evicted), the decimal buffer is one per thread, and the
rendered text is the caller's buffer.

## Consequences

- The warm-frame proof now covers the three paths it had never been measured
  on, and each is asserted by the allocator counter, not by inspection.
- The timeline's and the catalog's reusable doors are additive: existing
  callers keep `tick` and `format` unchanged.
- A regression that reintroduces a per-frame buffer trips the zero assertions;
  a repaint that doubles its churn trips the animation budget; a leak trips
  the retained-growth check (`live_allocs`/`live_bytes` unchanged across the
  measured window).
- **Not done here.** The animating pipeline's 14-block repaint churn is
  priced, not removed (that is the paint path's own buffer work, not a
  ledger fix). No changing-message relayout budget is asserted: the suite
  prices the steady state where the text did not change. No GPU or present
  path is involved (headless software raster, A4).
- **UNVERIFIED across hosts.** Allocation counts are host-independent in
  principle but were recorded on macOS arm64 (Apple Silicon) in the test
  profile; the counts, not timings, are the claim. The suite pins the counts
  on every host CI runs it.
