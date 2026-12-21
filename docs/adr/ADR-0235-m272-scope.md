# ADR-0235: M272 scope — the async bridge: one executor, futures landing in signals

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M272
- **Depends on:** ADR-0002 (the scheduling contract: one write batch ⇒ at most one effect rerun), ADR-0172 (the panic policy)
- **Companion suite:** `crates/alacer-testing/tests/m272_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/async_fetch.rs`

## Context

The reactive graph has always spawned through `any_spawner` transitively:
`reactive_graph`'s effects and resources ride its global executor. An Alacer
app could therefore *have* an executor, but had no public way to install one,
spawn a future, or land a future's result in a signal. The gap was the
application seam, not the machinery: the crate was already in the graph and
the lockfile, and an app that wrote `signal.set(fetch().await)` by hand had to
name a transitive dependency and re-invent the batch.

There was a second, quieter gap. A future's write is an ordinary signal
write, so it must obey the same scheduling contract as a click's: one write
batch, at most one effect rerun, the masks coalesced. A helper that wrote
outside a batch would turn one fetch into a rebuild storm - the exact failure
ADR-0002's kill-switch exists to prevent.

## Decision

1. **`any_spawner` is an adopted core, declared directly.** It joins
   `alacer-core`'s dependencies (and the workspace's) with no features: the
   default surface already carries `spawn`, `spawn_local`, `poll_local`,
   `CustomExecutor`, and the pinned-future aliases. No runtime is added - the
   lockfile's `tokio` is another crate's wasm-only transitive, and neither
   tokio nor async-std becomes an Alacer dependency, optional or otherwise.
2. **The bridge is `alacer_core::task`** (`crates/alacer-core/src/task.rs`):
   - the re-exported vocabulary: `Executor`, `ExecutorError`,
     `CustomExecutor`, `PinnedFuture`, `PinnedLocalFuture`;
   - `spawn(future)` / `spawn_local(future)` - thin named doors over
     `Executor::spawn` / `Executor::spawn_local`;
   - `Flux::spawn_into_signal(future) -> FluxRwSignal<Option<T>>` for a `Send`
     future, and `Flux::spawn_local_into_signal(future)` for a `!Send` one.
     Both allocate the signal under the flux's owner, await the future, and
     write `Some(value)` **inside `reactive_graph`'s `batch`** - so the landing
     write is one coalesced batch and the bound views rerender exactly once.
     `None` is the pre-completion value; there is no error channel because the
     future's own output carries one if it wants (the bridge never invents a
     result).
3. **The facade re-exports it at `alacer::task`** (`crates/alacer/src/task.rs`),
   never in the curated prelude: an app writes `alacer::task::{Executor,
   spawn, spawn_local}` and never names `any_spawner`. The `alacer_`-prefixed
   path keeps ADR-0196's no-adopted-core-leak rule; the prelude stays
   view-and-widget vocabulary.
4. **The executor contract is documented, not wrapped.** `any_spawner` owns
   one global executor per process, installed once by the app:
   - `spawn` takes a `Send` future and may run it anywhere;
   - `spawn_local` takes a `!Send` future and runs it on the installing
     thread (the UI thread);
   - `poll_local` lets a polling executor drive local tasks; an executor that
     drives them itself answers it as a no-op;
   - a second init answers `ExecutorError::AlreadySet`;
   - with no executor installed, spawns panic in debug builds (with the
     caller's location) and are no-ops in release.

   The module docs carry the tokio wiring (`Executor::init_tokio()`, the
   `tokio` feature, the `LocalSet` `spawn_local` needs) and the async-std
   wiring (no built-in init: a `CustomExecutor` over `async_std::task::spawn`
   plus a `LocalPool` for the local half).
5. **The deterministic executor is the default in the example and the
   suite.** Both implement `CustomExecutor` over a thread-local task queue and
   poll it by hand - no runtime, no wall clock, so "the fetch yields three
   times then lands" is the same run everywhere. The suite drives the four
   contracts: spawn-to-completion lands the value, the landing write reruns a
   bound effect exactly once, a dropped task never writes, and a panicking
   future propagates out of the poll while leaving the signal at its old value
   and still writable.

## Consequences

- An app has one documented place to install its executor and one documented
  way to turn a future into UI state; it no longer names a transitive crate or
  hand-rolls the batch.
- The landing write is indistinguishable from an event-handler write at the
  scheduling tier: same batch, same masks, same one-rerun contract.
- A future that never completes keeps its `None` signal alive for as long as
  the flux owner lives - the same lifetime rule as every arena item, not a
  leak the bridge introduces. Dropping the task stops the write; dropping the
  owner drops the signal.
- The bridge adds no runtime and no dependency edge beyond the one the graph
  already had.
- **Not done here.** No built-in executor feature is enabled on
  `any_spawner` (an app opts into `tokio`, `futures-executor`, … itself, so
  the framework never pays for a runtime it does not use); no join handle,
  cancellation token, or error type beyond the future's own output; no
  async support inside the pass pipeline (a task lands a signal, the frame
  consumes the masks - the pipeline never awaits).
- **UNVERIFIED at live runtimes.** The tokio and async-std snippets are
  documentation, not compiled tests - neither runtime is a dependency of this
  workspace, so the suite proves the custom-executor path they both reduce to.
  A future milestone with a real runtime dependency should promote one
  snippet to a `no_run`/compiled example.
