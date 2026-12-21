# ADR-0206: M251 scope — the animation timeline over the time seam

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M251
- **Inputs:** ADR-0107 (the time seam), ADR-0108 (the pipeline clock), ADR-0083 (the reduced-motion fact), ADR-0192 (M187 theme tokens), A1 (one invalidation currency), A2 (adopt proven cores; own only the composition)
- **Companion suite:** `crates/alacer-testing/tests/m251_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/animation.rs`

## Context

The framework already had the two pieces an animation needs and no
composition between them. The clock is a seam
(`alacer_core::time::TimeSeam`, ADR-0107): one monotonic read, installed
where its consumer is assembled. The invalidation currency is one mask
set (`Change`, A1): `PAINT` for a visual fact, `LAYOUT` for geometry, with
ancestor propagation already normative. The OS's reduced-motion fact is
already resolved once per paint pass (`SettingSeam::reduced_motion`,
ADR-0083; a widget reads it as `PaintCtx::reduced_motion`).

What was missing was the thing that reads the clock, advances a motion,
and says which mask it changes. M251 is that composition, kept in core
so every widget tier can share it and no platform crate is involved.

## Decision

### The A2 audit: the motion types stay ours

The candidates were the general-purpose motion crates (`keyframe`,
`spring`). `keyframe` gives keyframe sequences and easing curves;
`spring` gives spring physics. Both are small math crates with their own
configuration types and their own idea of what drives them. Adopting
either would add a dependency and still leave the real work here: binding
the motion to `TimeSeam` (one clock read per frame), to `Change` (the mask
per animated property), and to the reduced-motion fact. The types this
milestone actually needs are:

- `Easing` — four curves, each a few lines of arithmetic;
- `Tween<T>` over a `Lerp` trait — `f32` and `Color` implementations;
- `Spring` — one closed-form critically damped position/velocity pair;
- `Timeline` — a vector of running entries and one clock read per tick.

That is tens of lines of documented arithmetic, not a subsystem. **The
conclusion is: do not adopt; own the composition.** This is a qualitative
comparison of scope and integration cost, not a benchmark of the crates.
No new dependency enters the workspace (the lockfile is unchanged).

### The timeline contract

`Timeline::tick(&dyn TimeSeam)` is one frame:

1. **One clock read.** The frame's delta is the difference from the
   previous read. The first read only establishes the baseline and
   advances nothing - a timeline started at an arbitrary clock value does
   not jump.
2. **Every running animation advances by the delta** and samples its
   value. Tweens interpolate with an easing over a normalized progress;
   the spring evaluates its closed form at the elapsed time. Because both
   are functions of elapsed time, a slow frame is not a different
   animation - the trajectory is frame-rate independent.
3. **A report is emitted only when the value changed**, carrying the
   property's mask: `PAINT` for `Color`, `Opacity` and `Transform`;
   `LAYOUT` for `Geometry`. `TimelineFrame::changed` is the union of the
   reports' masks - exactly the invalidation the frame asks the pipeline
   for. The app applies the sampled value through the mutate seam
   (`WidgetMut`) and requests the report's mask; nothing is requested for
   a write that landed where the value already was.
4. **A finished animation is done.** It is never sampled again: no mask,
   no report, on this frame or any later one (the idle contract, A7).
   `Timeline::is_idle` is the loop's stop condition.

Tween endpoints are exact by construction: progress at or past the
duration returns the end value, never a rounding short. The spring is
settled when the displacement is within `Spring::SETTLE_TOLERANCE` and
the speed within that tolerance scaled by the angular frequency - a
measured bound, not an assumption, and the suite checks it.

### The reduced-motion policy

`Timeline::set_reduced_motion` takes the OS fact the setting seam already
answers (once per frame; in a widget, `PaintCtx::reduced_motion`). When it
is on, the next tick **completes** every running animation: it jumps to the
animation's end value, requests that property's mask once, and idles. No
intermediate frame is painted, so the motion is skipped, not slowed. The
fact is consulted per tick, so flipping it mid-animation completes the
motion on the very next frame. The policy is the timeline's, and it is the
one every later motion tier (M271's disclosure, M285's conformance) is
expected to honor.

### W3@vsync

The harness can drive a frame clock: `ManualClock` advances by one vsync
and the timeline samples from it. At 60 Hz (16,666,666 ns per frame), the
example's 240 ms color tween plus the default critically damped spring
(0 → 24 px) settles in **64 frames**. The count is deterministic and
re-runnable: `cargo run -p alacer --example animation`.

The real-vsync leg is **UNMEASURED** on this host: the committed rig is
headless (`benchmarks/rig.json` records `"vsync":
"not-applicable-headless"`), with no display, present mode or GPU. The
W3 1k-node CPU workload remains the performance contract it was; GPU and
present-to-vsync truth belong to the real-GPU lane (M211/M238), and frame
pacing to M252.

## Consequences

- Core gains one small public module (`alacer_core::animation`) and no
  dependency. The clock and the mask remain the only seams it touches.
- An animation is now expressible as data: a property, a motion, and a
  mask. The example drives a widget's color and offset from it through
  the mutate seam, and the exit suite pins the five contracts.
- A new animated property is a coordinated change: the property's mask
  arm, the timeline report, and the suite move together.
- **Not done here.** No keyframe sequences or timeline composition; no
  interruption/retarget velocity handoff (a new spring starts at rest);
  no per-widget animation canon; no frame pacing or present-mode work
  (M252); no hardware-vsync measurement; no allocation budget for the
  per-frame report vector (M261 owns the alloc ledger).
