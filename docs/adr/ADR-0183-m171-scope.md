# ADR-0183: M171 scope — the `journal_equivalence` fuzz target

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M171 (release train R0)
- **Companion suite:** `crates/alacer-testing/tests/m171_exit_criteria.rs`
- **Companion oracle:** `crates/alacer-testing/src/journal_equivalence.rs`
- **Fuzz crate:** `fuzz/` (`fuzz_targets/journal_equivalence.rs`)

## Decision

M171 is the render side of the robustness exit: the scene journal's
damaged partial repaint must equal a full render of the same scene, on
every present path that works headlessly, under arbitrary mutation
sequences. The oracle is shared code, not a test-only copy: the fuzz
target and the M171 suite decode the same bytes and assert the same
invariant, exactly as M160's `rsx_reconcile` does.

**The program.** The input decodes into a bounded mutation script over a
retained journal (`SceneJournalImpl`): a pool of six node ids, one
optional primitive list per slot, and the paint order. Each six-byte chunk
is one op, applied through the public `SceneJournal` seam:

| kind | op |
| ---- | -- |
| 0 | add a fresh layer (or replace the slot's layer in place) |
| 1 | remove the layer (journal `drop_layer` + order removal) |
| 2 | restyle (new fill, new rounding) |
| 3 | transform (move the layer) |
| 4 | opacity (new alpha tier) |
| 5 | re-clip (toggle the layer's clip rect) |
| 6 | reorder (move the layer in the paint order) |
| 7 | transform and opacity together |

**The damage.** After every op the damage is the union of the touched
layer's *old* and *new* primitive extents (`scene::primitives_extent`,
which inflates each primitive by its stroke half-width and the AA margin),
merged by the real `DamageBuilder`. A moved layer erases where it was and
paints where it is; a removed layer erases its last pixels; a reordered
layer damages its own extent, the only pixels its z-change can touch. The
cover-ratio escape hatch fires exactly as it does in production.

**The bounds.** At most 24 ops (`MAX_OPS`), six live layers, three
primitives per commit, and every coordinate clamped into a finite range
around the 160×120 viewport. A four-kilobyte input is still 24 ops.

**The backends.** Both present paths that work headlessly are driven:

- **Software** (always). `SoftwareRenderer::render_partial` repaints the
  damage onto the persistent framebuffer, which holds the previous step's
  rendering; the result must be pixel-equal to `SoftwareRenderer::render`
  of the same snapshot. The stats the suite checks prove the oracle's
  sensitivity: at least one step saw a stale framebuffer and at least one
  repainted through the region path, not only the full fallback.
- **`wgpu_headless`** (when the `gpu` feature is on, the default). The GPU
  has no scissored present path — it clears and redraws the whole target —
  so its oracle is the damage's coverage proof: outside the snapped
  damage regions, the previous and the new GPU frame are byte-identical.
  That is exactly what a partial present must guarantee, checked against
  the GPU's own rasterization rather than the software path's.

**The GPU-skip rule.** `HeadlessRenderer::new` requests a surface-free
adapter over Vulkan or GL. On a host with none it answers
`BackendError::NoAdapter`; the target prints
`journal_equivalence: GPU leg skipped: no headless wgpu adapter on this host`
and returns. The skip is honest: the software leg still ran, and the target
never fakes a GPU pass. Any other setup error is a panic.

**A real divergence, fixed.** The exact byte comparison caught one: the old
scissor was a tiny-skia `Mask` passed to the raster pipeline, and the
masked pipeline rounds anti-aliased coverage one channel unit away from the
unmasked full render even when the mask is fully opaque (a probe with
`Damage::FULL`, whose mask is 255 everywhere, still differed on 34 pixels of
a sharp AA quad). The existing equivalence fuzz never saw it because its
`pixel_diff_ratio` ignores channel deltas of 8 or less. The fix in
`alacer-render`: `render_partial` draws the region's primitives into a
full-frame scratch target at their **absolute** coordinates with **no
scissor mask**, then copies the region's rows into the frame. The scratch
carries the frame's dimensions so tiny-skia tiles it identically, and it is
reused across frames, so a warm frame allocates nothing; the cost is one
extra framebuffer. Every pre-existing partial-repaint suite (unit,
equivalence, fuzz, M3) stays green.

**The corpus.** Five named seeds: a layer churn, a style cycle, a
translate-and-clip program, a single op, and one longer mixed program.
libFuzzer's hash-named discoveries are removed before committing, as the
fuzz README already prescribes.

**The CI gate (G14).** The existing `fuzz-smoke` job gains the target; the
snippet is the extension of ADR-0165's job (`.github/workflows/ci.yml` is
not edited here):

```yaml
      - run: cargo fuzz run journal_equivalence -- -max_total_time=60
        working-directory: fuzz
```

On the recorded Apple Silicon host the 60-second run completed 8,644
executions with no crash and the GPU leg skipped (no headless adapter). The
exact count is not a contract; the exit is.

## Consequences

- The journal's retained-layer path, the damage model, and the software
  partial present are one invariant under one fuzz target, and the M171
  suite drives the same decoder deterministically.
- The software partial present is now byte-exact against a full render,
  not merely within the old tolerance; the mask-stage rounding is gone from
  the scissor path (the primitive's own clip rect still rides a mask, as
  the full render does too).
- A new op is a coordinated change by construction: the decoder, the apply
  helpers and the corpus live in one module, and the suite drives every
  committed seed.
- **Not done here.** No CI workflow edit (the snippet above is the
  contract). No ratchet or status update. The GPU leg is `UNVERIFIED` on
  this host: no headless adapter exists here, so the coverage proof is
  written and compiled but only the software leg ran.
