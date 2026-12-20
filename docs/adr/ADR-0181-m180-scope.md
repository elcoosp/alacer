# ADR-0181: M180 scope — the main-thread contract, asserted in debug and free in release

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M180
- **Companion contract:** `docs/production/threading.md`
- **Companion suite:** `crates/alacer-testing/tests/m180_exit_criteria.rs`
- **Crates:** `alacer-core` (the mechanism and the asserts), `alacer-inspect`
  (the documented exception boundary), `alacer-platform` (the event loop the
  contract names)

## Context

Alacer's threading reality was documented in prose, not as a contract.
`docs/architecture.md` §14.3 says the main thread owns the frame loop, the
arena, and paint, and that async work lands in the frame via signals; the
platform layer runs winit's `run_app` on the owning thread; the inspector
serves from its own accept thread and one session thread per connection.
What was missing was the executable middle: which exact doors are
main-thread-only, what may cross a thread boundary, and what a new thread is
allowed to touch.

The gap is a correctness gap, not a documentation nicety. The arena's
mutation lease protects against re-entrancy on one thread; nothing named the
thread. A future change that loosened a widget trait object to `Send` (a
plausible refactor) would make cross-thread mutation compile, and the failure
would be a torn tree or a data race on the paint path rather than a message.
The inspector already crosses threads deliberately, and that crossing needed
to be named as an exception so a later audit does not "fix" it by adding a
check that would deadlock or panic legitimate session threads.

## Decision

**Document the contract, assert its doors in debug, and prove the boundary.**

- **The mechanism** (`alacer-core/src/threading.rs`): `ThreadOwner` records
  the constructing thread's `ThreadId` and exposes
  `assert_current(door: &str)`. `Arena` and `PassPipeline` each carry one,
  built with the object. Every covered door's first statement is the check
  with a unique door literal.
- **The covered doors:** all ten mutating `Arena` doors (mount, add, remove,
  reorder, merge and take masks, bounds, queue and drain mutations, the
  `WidgetMut` factory) and the `PassPipeline` tree, dispatch, focus, scroll,
  announcement, a11y-action, and tick doors. `PassPipeline::tick` is the
  paint door: layout, compose, paint, and the a11y pass run inside it, so one
  check guards the frame.
- **Debug-only by construction:** the `ThreadId` field is
  `#[cfg(debug_assertions)]`, and `assert_current`'s body is split the same
  way. In release `ThreadOwner` is a zero-sized type and the check is
  `let _ = door;` — no call, no branch, no read, so there is nothing for the
  optimiser to remove. In debug the check is one `ThreadId` comparison and a
  panic naming the door, both thread ids, and the contract document.
- **The inspector exception boundary:** `RecorderHandle::observe` and
  `CausalRecorder::take_broadcast` are deliberately not asserted. Session
  threads drain the broadcast queue the frame loop fills, under the
  recorder's mutex; the mutex and the fact stamps are the contract there.
  Both methods' docs name the exception, and `docs/production/threading.md`
  lists it.
- **The document** (`docs/production/threading.md`) carries the door table,
  the `Send`/`Sync` crossing table with reasons, the exception boundary, and
  the rules for adding a thread. The m180 suite parses the table and the two
  asserting source files and fails if the sets differ, so the document
  cannot drift from the code.

The trigger for the runtime check is honest about its layering: `Arena` and
`PassPipeline` are `!Send` and `!Sync` today (boxed `dyn Widget`, the
`Flux` reactive owner, boxed stages), so safe Rust already cannot move them
across threads. The assertion is defence in depth for the day a bound
loosens, and the m180 suite's worker-thread test proves the check fires by
moving a `ThreadOwner` itself.

## Consequences

- A door reached from the wrong thread panics in debug with an actionable
  message instead of corrupting the tree; release keeps today's code
  exactly, at zero size and zero branches.
- Adding a main-thread door is a two-file change: the assert and the table
  row. The suite fails until both exist.
- Adding a thread is governed: a new crossing type must be proved
  `Send + Sync` in the suite, and a new off-thread door must be documented
  as an exception rather than silently skipping the check.
- **Not done here.** No runtime enforcement in release (the contract is a
  debug tripwire plus the compiler's `!Send`); no assertion on read-only
  arena accessors (reads are guarded by the mutation and tick doors that
  precede them); no platform-layer assert (the winit loop is the owner by
  construction, and `alacer-platform` has no second thread of its own); no
  parallel layout or paint (an explicit v1 non-goal, architecture §15).
