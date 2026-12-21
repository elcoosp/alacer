# ADR-0247: M258 scope — the idle RSS ceiling, and every cache evicts under pressure

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M258; `docs/architecture.md` §13.5 / §14.3 (idle RSS), G23
- **Builds on:** ADR-0185 (M175: the soak and the eviction proofs), ADR-0207 (M257: the host-scoped budget gate), ADR-0168 (M165: the budget ledger)
- **Companion suite:** `crates/alacer-testing/tests/m258_exit_criteria.rs`
- **Companion data:** `benchmarks/budgets.json` (the `idle_rss` row)

## Decision

The roadmap row asks for **< 40 MB idle on the rig** and **cache eviction
under pressure**, with the RSS corpus case labelled maintainer-run. M165
recorded 40.52 MB on this Apple M4 (39,568 KiB median of 30 samples); M257
did not re-measure it. M258 re-measures with the same protocol, attributes
the footprint, removes the largest reducible contributor, and extends the
M175 eviction proofs from "has a bound" to "stays bounded when driven past
it".

## Measurement protocol

The M175 reader (`ps -o rss= -p <pid>`, macOS) and the M165 probe
(`crates/alacer/examples/budget_probe.rs`, the real headless pipeline with
the software raster, no window, no GPU context) are unchanged:

```
cargo build --release -p alacer --example budget_probe
for run in 1..5:
    ALACER_BUDGET_IDLE_MS=3000 ./target/release/examples/budget_probe &
    for sample in 1..6: ps -o rss= -p <pid>; sleep 0.3
# value = median of the 30 samples
```

`ps` on macOS reports KiB. MB below is decimal (10^6 bytes, the strict
reading of §13.5); MiB is shown beside it.

## The RSS breakdown (Apple M4, `7318e385163e60b2`)

`vmmap -summary` and `heap` on the idle probe, before the change:

- **ps RSS ≈ 39.7 MB.** Physical footprint 21.0 MB. The gap is resident
  shared-library pages (`__TEXT`, `__OBJC_RO`, frameworks) that `ps`
  counts and the footprint does not; no milestone budget owns those.
- **Malloc heap ≈ 11.9 MB**, of which **one 7,913,472-byte allocation
  (7.9 MB) came from `alacer_text::registry::FontRegistry::intern`** —
  a private copy of the ~7.9 MB system UI font blob (SFNS on macOS).
- The rest of the heap is parley/fontique shaping and fallback caches
  (~0.9 MB in the shaping call), the text layout cache, the apparatus
  rings and the arena.

| Reading | Before M258 | After M258 | Delta |
|---|---|---|---|
| Idle RSS, median of 30 samples / 5 runs | **39,680 KiB = 40.63 MB** (40.52 MB in the ledger's earlier run) | **16,768 KiB = 17.17 MB** | −22,912 KiB = −23.46 MB (−22.4 MiB) |
| Font registry heap | 7,913,472 B (a copy) | 0 B (shared handle) | −7.9 MB |
| §13.5 `< 40 MB` (decimal) | over by 1.6% | **under** | passes |

A confirmation run after the change (18 samples / 3 runs) read 16,720 KiB;
the second measurement is not the recorded one, the first is.

## The change

`FontRegistry` stored `(tag, Arc<[u8]>, index)` and `intern` copied every
font blob into a fresh `Arc<[u8]>`. A parley `FontData` is already an
`Arc`-backed shared blob, so the copy doubled the resident cost of every
interned font. The registry now stores the shared `FontData` handle:

- `FontRegistry::font` (crate-visible) resolves a tag to the shared handle
  without copying; the glyph source's raster path uses it through
  `GlyphRasterizer::rasterize_font` (crate-visible).
- `FontRegistry::font_data` and `GlyphRasterizer::rasterize` keep their
  exact public signatures and behavior (they copy on demand); both new
  methods are crate-visible, so the public-API baseline does not change.

**Effect:** the idle heap loses the 7.9 MB font copy; the measured ps RSS
falls 23.46 MB, more than the copy because the allocator's large-region
bookkeeping is no longer touched (only the RSS number is claimed as a
measurement, not that decomposition). Correctness is unchanged: the
`alacer-text` suite, including the upright-baseline raster test, passes.

## Eviction under pressure

The m258 suite drives each cache past its bound and proves the oldest entry
left while the newest survived, charging each retained set against a
simulated budget whose total is the sum of the caches' own bounds:

| Cache | Bound | Pressure | Proof |
|---|---|---|---|
| Shaping (`LayoutCache`) | 8 in the proof (256 in the app) | 200 distinct shapes | len == cap; oldest misses; newest hits |
| Glyph coverage | `RASTER_CACHE_CAP` 4,096 | cap + 64 placements | len == cap; evictions ≥ 64; oldest misses; newest hits |
| Atlas LRU book | key budget 4 | 10 admitted keys | len == 4; coldest key evicted first |
| Inspector edge ring | `EDGE_RING_CAP` | cap + 50 facts | ring holds cap; first survivor is fact 50; `evicted` == 50 |
| Editing history | 3 in the proof (100 default) | 6 non-coalescing steps | depth 3; exactly 3 undos reachable |
| Arena slots | live + max(live, 64) | 256 mount/remove | capacity within the tombstone slack; removed ids not live |

The M175 soak is re-run at the reduced frame count: both text caches end at
(never over) their caps, every ring inside its cap, and the peak RSS under
its ceiling. The aggregate assertion is the point: retained entries never
exceed the sum of the bounds.

## The maintainer-run label rule

The `idle_rss` budget is a **maintainer-run** row, like the other §13.5
probe rows: it is not a criterion case in `benchmarks/contracts.json` and
does not run in CI. Its number is evidence from the host that ran it, and
the ledger records that host's fingerprint, machine and command. The
declared rig's number is **not** this host's number: `benchmarks/rig.json`
declares `ee37c3efc5995352` (Linux x86_64, 2-core Xeon), and
`scripts/check_budgets.py --strict` binds an over-target row only on the
host that owns the target. This row was measured on `7318e385163e60b2`
(Apple M4); it is under the target here, and remains advisory evidence for
the rig until it is run there.

## Consequences

- Idle RSS on this host is 17.17 MB, under §13.5's 40 MB decimal ceiling;
  the ledger's row now says so with its host.
- The font registry no longer duplicates font blobs; every `FontData` the
  collection holds is shared with the registry.
- `font_data`'s copy is still available to external callers of the frozen
  API, but the render path never pays it.
- **Not done here.** No change to the shared-library resident pages that
  dominate the remaining ps RSS; no CPU/GPU atlas occupancy assertion (M211
  / M238 own the GPU lane); the rig's own RSS is unmeasured.
