# ADR-0259: M254 scope — damage at scale is the cross product of snapping and windows

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M254
- **Depends on:** ADR-0256 (M206: fractional snapping, snapped damage), ADR-0258 (M213: N windows over one flux), ADR-0225 (M205: logical/physical split)
- **Companion suite:** `crates/alacer-testing/tests/m254_exit_criteria.rs`

## Context

M206 proved that a snapped partial present is pixel-equal to a full
present at every fractional scale, in one window. M213 proved that N
windows route independently: one pipeline per window, one mask queue per
fork, per-window focus, a11y and damage. Each was true alone; their
interaction was untested. A shared pipeline would have hidden it, and so
would a single scale: a window's damage is logical, its present target is
physical, and the conversion depends on *that window's* factor. Two windows
at different factors presenting from one loop is the case where a
conversion applied with the wrong factor, or one window's damage consumed
by another's present, would show as stale or bleeding pixels.

The roadmap row is "Damage at scale: partial-present equivalence at
fractional DPI + multi-window", with "fuzz extended" as the exit gate.

## Decision

### The matrix

Six fractional factors (2.0 is the integer control in the same matrix) and
three windows. Window `w` in round `r` gets `SCALES[(r + w) mod 6]`, so
inside one round the three windows have **different** factors and over six
rounds every **(window, scale) pair** occurs exactly once:

| Round | window 0 | window 1 | window 2 |
| --- | --- | --- | --- |
| 0 | 1.25 | 4/3 | 1.5 |
| 1 | 4/3 | 1.5 | 1.75 |
| 2 | 1.5 | 1.75 | 2.0 |
| 3 | 1.75 | 2.0 | 2.5 |
| 4 | 2.0 | 2.5 | 1.25 |
| 5 | 2.5 | 1.25 | 4/3 |

The rotating assignment is the point: a bug that always uses window 0's
factor, or that lets window 0's damage drive window 1, fails on some round
rather than passing because the factors happened to agree.

### The seeds

`SEEDS = [0, 3, 11, 29, 61, 127]`. Window `w` of seed `s` draws from
`SceneGenerator::new(s * 0x9E37_79B9_7F4A_7C15 + w, FUZZ_VIEWPORT)` (the
M206 seeded-scene approach): each window has its own stream, and every
failure names its seed and window. The streams are fixed, so a failure is
a regression test, not a flake.

### The per-window rule

Each window is an independent present unit: its own `ScaleFactor`, its own
logical viewport, its own persistent framebuffer. A present converts only
with its window's factor:

- the scene through `scale_scene(scene, window.scale)`;
- the logical damage through `Damage::scaled(window.scale, viewport)`,
  which expands each region outward to whole pixels before the merge
  (ADR-0256).

No conversion reads another window's factor, and no present writes another
window's framebuffer. The platform leg proves the same rule on the real
`MultiWindowPlatform` seam: one `PassPipeline` per window over
`Flux::fork()`s of one owner, each `MockWindow` presenting at its own
factor, with a signal write bound to window 0 alone.

## Equivalence results

The suite asserts, for every seed and every (window, scale) pair:

| Property | Assertion |
| --- | --- |
| Equivalence | the partial present equals a full present of the same window (`pixel_diff_ratio == 0.0`) |
| Per-window damage | presenting window 1 leaves windows 0 and 2 byte-for-byte unchanged |
| Coverage | every pixel whose bytes changed is inside a scaled damage region |
| Convergence | a stale framebuffer repainted over the damage equals the fresh full present |
| Platform routing | each window presents at its assigned factor, and the changed window's pixels move while the others' do not |

No divergence was found: the M206 snap and the M213 routing compose without
a fix. The suite pins the composition; it does not repair a defect.

## Consequences

- The damage/snap contract is now proven across windows and factors
  together, so the "present target is the window's own" rule (ADR-0225) is
  tested where it can actually be violated: two windows, two factors, one
  loop.
- The fuzz's failure messages carry `(seed, window, scale)`, so a future
  regression localizes to one cell of the matrix.
- **Not done here.** No live multi-window session on a real compositor (the
  mock drives the seam, the winit path stays compile-verified); no GPU-side
  damage measurement (M212); no Wayland fractional-scale protocol (M207) or
  Windows per-monitor-v2 declaration (M234); the harness's scale remains a
  present-side simulation, not a second windowing backend.
