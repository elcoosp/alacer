# ADR-0172: M167 scope — the panic budget: library panics classified and ratcheted

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M167 (gate G18)
- **Companion suite:** `crates/alacer-testing/tests/m167_exit_criteria.rs`
- **Companion checker:** `scripts/check_panic_budget.py` (+ `scripts/test_check_panic_budget.py`)
- **Companion budget:** `benchmarks/panic-budget.json`
- **Companion CI job:** `.github/workflows/panic-budget.yml`

## Context

The roadmap's truth ledger recorded the number plainly: ~1,094
`unwrap`/`expect`/`panic!` across crate `src`, inline test modules included,
with no ceiling and no ratchet. A panic in a GUI framework is not a
localized failure: it unwinds a frame that owns the arena's mutation lease,
the platform's window, and the a11y sink, and the process that hosts them is
the app's. The house already forbids `unsafe` and denies `missing_docs`; a
library panic is the remaining undocumented escape hatch.

The audit's premise is that most of those sites are not accidents. They are
invariants stated three lines above (`ensure_paint_order` just built the
cache; the window was just stored; a `NodeId` minted by this arena is live)
or lock poisonings, where continuing on corrupt state would be worse than
the panic. A panic-freedom milestone that deletes those messages would make
the framework less honest, not safer. What was missing was not the absence
of panics: it was a *classification*, a *lint floor*, and a *ratchet*.

## Decision

Three layers, each catching what the one below cannot:

1. **Classify every library-path site.** Each `unwrap`/`expect`/`panic!`
   in `crates/*/src` outside `#[cfg(test)]` is one of:
   - **removed** — the panic was avoidable and the control flow now says so;
   - **typed refusal** — the site now returns the type's `Option`/`Result`;
   - **expected at a seam** — kept, with a reasoned
     `#[expect(clippy::unwrap_used | expect_used | panic, reason = "…")]`
     on the smallest scope that covers it (an item, an `impl`, a statement).
2. **Deny the lints for library code.**
   `[workspace.lints.clippy]` denies `unwrap_used`, `expect_used` and
   `panic`. Test code keeps them: each crate's `lib.rs` carries
   `#![cfg_attr(test, allow(…))]` for inline test modules, `clippy.toml`
   sets `allow-*-in-tests` so `#[test]` functions and `#[cfg(test)]` code are
   exempt, and the integration tests and benches (separate crates compiled
   with `--test`) carry the same `cfg_attr` line in their own root. Examples
   are not test code and carry a plain `#![allow(…)]`: an example's panic is
   a demo failure, not a library contract. There is no workspace-wide allow.
3. **Ratchet the count.** `scripts/check_panic_budget.py` counts the token
   set ``.unwrap()``, ``.expect(``, ``panic!(`` in each crate's `src`
   (masking `#[cfg(test)]` items and skipping comment lines, a documented
   heuristic, not a parser), compares against the per-crate ceilings in
   `benchmarks/panic-budget.json`, and fails a crate over its ceiling.
   `--update` rewrites the ceilings downward; raising one is a hand edit a
   review must justify. The CI job runs the checker and its unit suite.

## The classification

Counted with the budget heuristic (library paths, inline test modules
masked, comment lines skipped). The roadmap's ~1,094 is a raw grep that
includes inline test modules; this table is the library-path subset.

| Crate             | Before | After | What stays, and why                                             |
| ----------------- | -----: | ----: | --------------------------------------------------------------- |
| alacer            |      0 |     0 | —                                                               |
| alacer-a11y       |      0 |     0 | —                                                               |
| alacer-core       |     29 |    28 | arena id/liveness invariants; lock poisoning; paint-order cache  |
| alacer-inspect    |      1 |     1 | the accept loop's unrecoverable-error panic                      |
| alacer-layout     |     17 |    17 | taffy node mapping; spec-cell lock; the LRU's non-empty eviction |
| alacer-macro      |      0 |     0 | —                                                               |
| alacer-platform   |      5 |     5 | non-zero viewport conversion; the just-stored window             |
| alacer-render     |      1 |     1 | a closed, finite rounded path finishes                           |
| alacer-testing    |     17 |    17 | the harness's contract: fail the test loudly, never silently     |
| alacer-text       |      4 |     2 | the LRU eviction and the font registry's index                   |
| alacer-view       |      2 |     1 | an unregistered element is a wiring bug                         |
| alacer-widgets    |     14 |    14 | scroll-state locks; the canonical todo view's own children       |
| **Total**         | **90** | **86** |                                                                 |

### Removed or converted to a typed refusal (4)

| Site                              | Change                                                        |
| --------------------------------- | ------------------------------------------------------------- |
| `core/src/damage.rs` merge        | `slot.expect("checked full above")` → `let Some(existing) = *slot else { continue }` |
| `text/src/raster.rs` (2)           | font index `expect`s → `usize::try_from(index).ok()?` and `FontRef::from_index(…)?` (the function already answers `Option<GlyphBitmap>`) |
| `view/src/mount.rs` unmount        | `mounted.pop().expect("len checked")` → `let Some(dropped) = mounted.pop() else { break }` |

### Expected at a seam (86)

| Seam                                                                   | Sites | Lint(s)              | Reason recorded at the site                                                                                                     |
| ---------------------------------------------------------------------- | ----: | -------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `core/arena.rs` — a `NodeId` minted by this arena is live; a live parent has a live child | 13 | `panic`, `expect_used` | the arena's own invariant; the panic names the id and the operation that lost it                                                |
| `core/flux.rs`, `layout/host.rs`, `widgets/list.rs` — lock poisoning    | 24 | `expect_used`        | a poisoned lock means another thread panicked mid-critical-section; the guarded state is unrecoverable and the panic is the contract |
| `layout/host.rs`, `layout/measure_cache.rs` — arena node ↔ live taffy node, compute root has a layout, non-root has a parent, the LRU is non-empty on eviction | 15 | `expect_used`        | the host's invariant, named by the message                                                                                       |
| `core/passes.rs` — the paint-order cache                               | 3 | `expect_used`        | `ensure_paint_order` ran on the line above                                                                                       |
| `platform` — non-zero dimensions, the just-stored window               | 5 | `expect_used`        | values clamped or stored on the line above                                                                                       |
| `testing` — the harness's assertions                                  | 17 | `panic`, `expect_used` | the crate *is* test support: a silent return would hide the app bug under test                                                |
| `text` — LRU eviction, font registry index                             | 2 | `expect_used`        | the loop keeps the set above capacity; a registry fits `u64`                                                                    |
| `view/registry.rs` — an unregistered element                           | 1 | `panic`              | an app wiring bug; the message names the element and the fix                                                                    |
| `widgets/canon.rs` — the canonical todo view                           | 2 | `expect_used`        | the signal's owner is the app; the footer is the declared last child                                                             |
| `core/clipboard.rs`, `core/text_seam.rs` — a missing seam              | 2 | `panic`              | a widget reached a seam before assembly installed one: a wiring bug with an actionable message                                  |
| `inspect` — the accept loop (the join's `panic_any` re-raise sits beside it, outside the token set) | 1 | `panic` | a bound listener losing its descriptor is unrecoverable; the join re-raises the thread's payload verbatim             |
| `render/software.rs` — a closed path                                  | 1 | `expect_used`        | a closed path with finite points finishes                                                                                        |

## Consequences

- A new bare `unwrap`/`expect`/`panic!` in library code fails clippy, not a
  review; a new one behind an `#[expect]` fails the budget unless the
  ceiling is raised by hand, which the ratchet's `--update` cannot do.
- The reasoned `#[expect]` is the only suppression shape: an `#[allow]`
  would silently cover every future site in its scope, while an
  `#[expect]` fails the build once the seam is fixed and the attribute is
  left behind (an unfulfilled expectation is a warning under `-D warnings`).
- The heuristic is a tripwire, not a proof: it can miss a token hidden in a
  string or macro payload and can count one written in a non-comment string.
  The clippy deny is the proof layer; the budget is the trend.
- Non-library targets (tests, benches, examples) stay ergonomic: their
  allows are per-file crate attributes, visible in the diff, never a
  workspace-wide allow.
- **Not done here.** No error-taxonomy unification: the typed refusals the
  seams *should* grow (the arena's dead-id panic → a checked handle, the
  platform's seams → `PlatformError`) ride M168's hierarchy, which this
  budget's ceilings will ratchet down as it lands. No `panic = "abort"`
  profile decision. The G18 job is a dedicated workflow file because
  `.github/workflows/ci.yml` is shared state this session does not own; it
  folds into `ci.yml` (and the dedicated file goes) at integration.
