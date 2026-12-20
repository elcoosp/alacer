# ADR-0182: M170 scope — the `incremental_layout` fuzz target and the dirty-propagation vs rebuild oracle

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M170 (release train R0)
- **Companion suite:** `crates/alacer-testing/tests/m170_exit_criteria.rs`
- **Companion oracle:** `crates/alacer-testing/src/incremental_layout.rs`
- **Fuzz crate:** `fuzz/` (`fuzz_targets/incremental_layout.rs`)

## Decision

The robustness exit names cargo-fuzz targets among the CI-gated proofs,
and G14 is their contract: each target runs 60 seconds, no crash. M170 owns
the layout target. Its oracle is the roadmap row's own words:
**dirty propagation must compute exactly what a full rebuild computes**.

**The decoder.** Input bytes are a bounded program over a logical tree:
insert a child (parent, position, style, intrinsic spec, text), remove a
subtree, reorder a parent's children, restyle a node (direction, grow,
shrink, size, padding, gap, alignment, display), rewrite a text leaf, or
resize the viewport. The bounds are `MAX_NODES` = 24 inserted nodes and
`MAX_OPS` = 64 operations. The decoder allocates nothing from a length
the input names: text comes from a fixed eight-string palette, and every
selector is a byte modulo a live count.

**The two engines.** The incremental side is one mounted `Arena` driven
through the real `LayoutHost`; each operation marks only the touched nodes
dirty (`STRUCTURE` for insert/remove/reorder, `LAYOUT` for restyle/text,
the root for a resize). The oracle side rebuilds the same logical tree in a
fresh arena with a fresh `LayoutHost` after **every** step. Node identity
between the two trees is the scene index, so the comparison is per logical
node: absolute origin and size, each axis within
`GEOMETRY_EPSILON = 0.01` device pixels.

**Why an epsilon.** The incremental path may compute a subtree rooted at a
different arranger than the rebuild, so its floating-point accumulation
order differs. A hundredth of a pixel is far below a visible difference and
far above the rounding drift of two orders of the same sums; a real dirty
propagation bug moves a box by whole pixels. The oracle also asserts that
the persistent engine's Taffy node count stays bounded by the live scene
plus the synthetic fill root, and that every incremental node's style,
measure spec and child order still equal the logical scene.

**The corpus.** Three committed seeds: `mixed` (a fixed sequence covering
all six operation kinds), `one_insert`, and `resize`. The exit-criteria
suite drives every seed and asserts the mixed sequence still covers each
kind, so the corpus cannot silently decay into uninteresting inputs.

## Divergences the oracle found and the engine fixes

The first 60-second runs found five real defects, each fixed in
`alacer-layout` rather than worked around in the oracle.

1. **A standalone candidate lost its parent's flex context.** The candidate
   shortcut computed an LCA standalone when its style fixed both axes. But
   `flex_grow`/`flex_shrink` move the main axis even with both base sizes
   declared, so a fixed-size growing child was published at its base size
   (a display restore left it at zero). The shortcut now requires
   `grow == 0`, `shrink == 0` **and** an LCA that is not itself dirty: a
   dirty LCA's cached available space clamps a grown box, so the compute
   "converges" on the stale size.
2. **A standalone compute could converge on a clamped box.** Even a
   non-dirty candidate's content-sized axis can exactly fill the cached
   available space; equality cannot distinguish "content is this big" from
   "content wanted more". Convergence now requires that no content-sized
   axis reached its available-space ceiling, and a zero cached box is never
   trusted (a hidden node's box is zero).
3. **A candidate's root-context box survived as clean.** The standalone
   compute leaves the node clean with constraints that ignored its parent.
   A later ancestor compute can reuse that box by coincidence, so the node
   is marked dirty again after a converged or walked-up candidate compute;
   the published layout stays valid for the frame.
4. **Walking up could reach the arena root and panic.** The root arranges
   under the synthetic fill root, so the loop now computes it there instead
   of asking for its parent.
5. **A hidden subtree published stale bounds.** Taffy never lays out a
   `display: none` subtree, so its stored layouts are stale in a persistent
   tree and zero in a fresh rebuild. `publish` now carries the hidden state
   and zeroes the whole subtree at the hidden node's absolute origin; a
   candidate region under a hidden ancestor is forced to the fill root so
   the publish walk sees it.

The W1 gate still passes: its workload's LCA is a fixed-size, non-growing
section that is not itself dirty, exactly the case the shortcut keeps.

## The CI gate (G14)

The existing `fuzz-smoke` job runs each target for 60 seconds. M170 extends
it with one line; `.github/workflows/ci.yml` is not edited here.

```yaml
      - run: cargo fuzz run incremental_layout -- -max_total_time=60
        working-directory: fuzz
```

On the recorded Apple Silicon host the final run completed 102,414
executions in 60 seconds with no crash. The exact count is not a contract;
the exit is.

## Consequences

- A new layout mutation is a coordinated change by construction: the
  decoder, the scene apply step and the oracle live in one module, and the
  suite drives every committed seed through the same entry point.
- The oracle is shared code, not a test-only copy: the fuzz target and the
  M170 suite call the same `drive_bytes`, so a seed's meaning cannot drift
  between them.
- Any future candidate-shortcut change must keep the W1 gate and this
  oracle green together; they constrain opposite ends (speed and exact
  equivalence).
- **Not done here.** No CI workflow edit, no ratchet or status update, no
  benchmark case (the row names none). The fuzz run is a wall-clock gate
  recorded above, not a benchmark. Live GPU/backend differences are outside
  this target: it drives the layout engine alone, with a deterministic text
  measurer.
