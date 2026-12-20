# ADR-0185: M175 scope — the soak is ten million frames, every cache has a proven bound

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M175
- **Depends on:** ADR-0172 (the panic policy the suite's lint header follows)
- **Companion suite:** `crates/alacer-testing/tests/m175_exit_criteria.rs`
- **Companion driver:** `crates/alacer-testing/src/soak.rs`

## Context

M175's row asks for a time-compressed 10M-frame headless soak with
RSS/arena/cache growth assertions and an eviction proof for every cache.
The caches are real and each already had an inline bound test, but nothing
drove them together for long enough to see a bound leak, and two caches had
no bound at all:

- the safe arena kept removed slots forever ("tombstone reclamation
  deferred forever", the storage's own comment) and a tombstone kept its
  widget box, so a mount/unmount session grew memory while `Arena::len`
  stayed flat;
- the glyph coverage cache in `alacer-text` was a plain `HashMap`, so a
  session that churned font sizes grew it without limit.

The GPU glyph atlas itself is `pub(crate)` in `alacer-platform` and cannot
be constructed from `alacer-testing` without a wgpu device; its eviction
policy, however, is the public `alacer_text::cache::Lru`, and the coverage
cache is the CPU side every atlas placement is packed from.

## Decision

**The soak.** `alacer_testing::soak::run_soak(frames)` mounts a small app
(a 12-row scrolling list, a text field, a churn label, a button), installs a
`CausalRecorder` as the pipeline observer, and drives exactly one pipeline
tick per frame. Every 64 frames one beat runs, cycling through the six
operations the row names: focus walk, focus request, character edit,
backspace/undo, programmatic scroll, in-place mutate (a unique string at a
rotating font size), mount/unmount churn, and a wheel over the list. Every
512 frames the tick is a software render (`TestHarness::pixels`, which ticks
itself) so glyphs actually reach the coverage cache; the frame count stays
exact either way.

- **Full count:** 10,000,000 frames ([`FULL_SOAK_FRAMES`]).
- **Debug default:** 250,000 frames ([`REDUCED_SOAK_FRAMES`]) so CI stays
  fast; `ALACER_SOAK_FRAMES=<n>` runs any count, and the milestone's full
  run is `ALACER_SOAK_FRAMES=10000000`. A release build defaults to the
  full count.

**Measured timing (this Apple Silicon macOS host, debug test profile):**
250,000 frames in 8.0 s; the full 10,000,000-frame run in 5 min 42 s
(341.8 s). A release build is the documented way to run the full soak in a
few minutes; the reduced run is what CI executes.

**Asserted bounds at the end of the run:**

| Cache | Bound | Assertion |
| --- | --- | --- |
| Arena live nodes | returns to the post-setup baseline | `len == baseline` |
| Arena reserved slots | `live + max(live, 64)` after reclaim | `capacity <= baseline + max(baseline, 64)` |
| Shaping cache (`LayoutCache`) | 256 entries, 8-frame window | `len == capacity` (churned full, never over) |
| Glyph coverage cache | 4,096 entries (`RASTER_CACHE_CAP`) | `len == capacity` (churned full, never over) |
| Inspector rings | 24 rings, each at its `*_RING_CAP` | every `held <= cap`; the edit ring `held == cap` and `evicted > 0` |
| Peak resident set | 512 MiB (`SOAK_RSS_CEILING_BYTES`) | `peak <= ceiling` |

The inspector's caps are the documented order: broadcast 4,096; frames
256; edges and writes 1,024; edit trail and the other fact rings 512 each.
The field's undo journal holds 100 steps (`EditHistory::DEFAULT_CAPACITY`)
and the edit echo trail 256 (`EDIT_TRAIL_CAP`).

**RSS reading, per OS.** `alacer_testing::soak::resident_rss_bytes` reads
the platform's own source: on Linux `/proc/self/status`'s `VmHWM` (the
kernel's peak resident set); on macOS `ps -o rss= -p <pid>` (the current
resident set, sampled every 100,000 frames and at the end, the maximum
recorded); on any other OS there is no reading and the assertion is
skipped, recorded as `None` rather than guessed. The 512 MiB ceiling is
generous against the measured 56,377,344-byte (≈54 MiB) peak because the
harness binary and the font data dominate; it still fails a cache that
grows with frames.

**The eviction proofs** (`m175_*_evicts_the_oldest`) fill each cache past
its bound and prove the oldest left, not that the cache grew:

- **text:** `LayoutCache::new(2, 100)` takes three keys; the oldest misses,
  the newest hits.
- **atlas:** the real `GlyphRasterizer` fills its 4,096-entry coverage cache
  past the cap; the oldest key misses again, the newest still hits, the
  eviction count moves. Beside it the real `Lru` book (the GPU atlas's
  policy) admits a key set, refreshes one hit, and evicts the coldest first.
- **rings:** a `CausalRecorder` takes `EDGE_RING_CAP + 50` edge facts; the
  ring holds exactly the cap, its first survivor is fact 50, and the stats
  row names 50 evictions.
- **history:** an `EditHistory` of capacity 3 records six non-coalescing
  steps; the depth reads 3 and exactly three undos are reachable.

**The leaks fixed.** `Arena::remove_subtree` now reclaims tombstones when
they outnumber the live set (order-preserving, amortized O(1)), and
`Arena::capacity` exposes the reserved slot count so the soak can prove it.
The glyph coverage cache is now bounded by `RASTER_CACHE_CAP` with the same
LRU book, and `GlyphRasterizer`/`TextContext` expose its occupancy,
capacity, and eviction count.

## Consequences

- Mount/unmount churn returns to a steady arena footprint instead of growing
  the safe storage's slot vector (and retaining the removed widgets) for the
  process's life.
- A long session that churns font sizes keeps the coverage cache at 4,096
  entries; a cold glyph re-rasterizes, correctness unchanged.
- The soak is the only test in the suite that reads process RSS, so the
  ceiling is set for the whole test binary, not the soak alone.
- The GPU atlas itself is still not directly asserted here: its type is
  crate-private and needs a wgpu device. This cut proves its policy (`Lru`)
  and its CPU feed (the coverage cache); a device-level atlas occupancy
  assertion belongs to the GPU lane (M211/M238), not the headless suite.
- The full 10M run is a documented environment variable, not the CI default;
  the reduced run fills every bounded cache several times over. A count
  below the reduced default may not fill the caches, and the at-cap
  assertions are the honest failure for that: the override is meant for the
  full run, not a shorter one.
