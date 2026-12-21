# ADR-0227: M255 scope — the stress tree is 100k nodes, exact and walked

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M255
- **Depends on:** ADR-0185 (the soak's capacities and the host-scoped evidence rule), ADR-0011 (the coordinated benchmark corpus)
- **Companion suite:** `crates/alacer-testing/tests/m255_exit_criteria.rs`
- **Companion workload:** `alacer_testing::stress` (`crates/alacer-testing/src/stress.rs`)
- **Companion corpus:** `crates/alacer-layout/benches/stress.rs`

## Context

M255 asks for a 100k-node stress workload with W1 measured at that scale, arena/walk/layout budgets, and the degradation ladder's rungs observable. The existing W1 evidence stops at 10,000 nodes (`w1_churn` and `w1_gate`), the arena cases stop at 10,000, and the ladder suite's rungs are driven on a handful of nodes. Nothing said whether the persistent engine's advantage survives two more orders of magnitude, whether the walk and mask drain stay linear, or whether a frame over budget takes the same rungs when the tree is large.

## Decision

**The shape is exact.** A root column holds 271 fixed-size sections; each section holds 368 label leaves. That is `1 + 271 + 271 × 368 = 100,000` live nodes, pinned as `STRESS_NODES` and asserted by both the suite and the criterion bench. The sections are fixed-size (the W1 workhorse shape, architecture §8.2 item 4), so leaf churn stays inside its section. Churn is 27 sections per frame, 9,936 leaves, ~10% of the tree.

**The workload** (`alacer_testing::stress::run`) records, with the host fingerprint:

| Operation | Debug test profile | Release criterion |
| --- | --- | --- |
| arena build (100k) | 37.1 ms | — |
| pre-order walk (100k) | 8.4 ms | 426 µs |
| mask drain (one section) | 1.8 ms | — |
| full relayout, median | 767.6 ms | 120.2 ms |
| incremental relayout, median | 130.5 ms | 26.2 ms |
| **W1 ratio** | **5.88×** | **4.58×** |

Both hosts: **Apple M4, macOS 26.6, aarch64, 10 logical CPUs** (`macos aarch64 / Apple M4 / 10 cpus`, fingerprint `0a932e6a999c56f9`). The debug numbers are 8 frames each, taken with the test alone; with the suite's other 100k tests running in parallel the same test printed 2.17× (incremental 374 ms), still above the floor. The criterion numbers are 10 samples from `cargo bench -p alacer-layout --bench stress`. Absolute times are this host's, never the declared rig's (a Linux 2-core Xeon, `benchmarks/rig.json`).

**The budgets.** The exit floor at 100k is 1× (`w1_100k_incremental_speedup`, numerator `stress/layout_full_100k`, denominator `stress/layout_incremental_100k`): at this scale the claim is that incremental is not slower than a full rebuild, not that the small-tree 2× design floor still holds. Arena and walk times are recorded on the report and published as corpus cases rather than ratio gates (no honest denominator pairs them).

**The corpus grew 208 → 211** by the coordinated rule (ADR-0011): `stress/arena_walk_100k`, `stress/layout_full_100k`, `stress/layout_incremental_100k`, each with its published baseline and a `same-host` regression gate, plus the ratio budget. The roadmap's `corpus_pin` is the integration session's edit; this ADR records the new total.

**The ladder rungs are observable at 100k.** `stress::ladder_rungs_at_100k` mounts the stress shape through the real pipeline, attaches a `CausalRecorder` as the pipeline observer, and drives, in order: an input storm the frame cannot afford (`DegradationStep::DropInput`, remainder postponed, never lost), a partial paint overrun with the deliberate 5 ms paint (`ForceFullPaint`), a dirty label delta due on an overrun frame (`SkipA11y`), and the recovery frame (`None`). The assertions read the rungs back from the inspector's frame journal, not from the tick's return value, so the sequence is the recorded one. The existing `degradation_ladder` suite gains the same beat as a test; the m255 suite asserts it independently.

## Consequences

- W1's advantage is measured at 100k, not assumed: ~5–6× in the debug suite, 4.58× in release, with the full rebuild under a second in debug and ~120 ms in release.
- The walk is exactly 100k nodes by construction and assertion; a shape change that missed the count would fail the suite and the bench's own assert.
- The 100k ladder beat costs ~3 s and the W1 workload ~12 s in the debug test profile; the whole milestone suite finishes in ~12 s when run together, well under the few-minute bound.
- **Host scope, stated plainly.** The committed baseline header is the declared rig's fingerprint (Xeon); the three new entries were measured on the Apple M4 above. A `same-host` regression gate therefore skips them until the corpus is re-collected on the rig. The ratio budget is host-independent and is the gate that binds everywhere.
- **Not done here.** The 80 `m*_exit_criteria.rs` corpus pins still read 208; the pin sweep to 211 (and the roadmap `corpus_pin`) is the integration session's coordinated follow-up. No GPU measurement: the 100k tree is headless software-path evidence.
