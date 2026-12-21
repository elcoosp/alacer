# Threading contract

|              |                                                                     |
| ------------ | ------------------------------------------------------------------- |
| **Status**   | Accepted (M180, ADR-0181)                                           |
| **Applies**  | every crate; asserted in `alacer-core`, documented by `alacer-inspect` |
| **Mechanism**| `alacer_core::threading::ThreadOwner`                                |
| **Suite**    | `crates/alacer-testing/tests/m180_exit_criteria.rs`                  |

## The rule

Alacer has one UI thread. The **main thread** is the thread that constructs
the pass pipeline; in an app that is the thread running the platform event
loop (winit's `run_app`, `crates/alacer-platform/src/lib.rs`), which is the
process's main thread on every supported OS because winit requires it there.
The name in this document means that owning thread, not "whatever thread
`main()` happened to start on" in a test harness.

Everything that touches the retained tree belongs to that thread:

- **arena mutation** — mounting, adding, removing, reordering, merging masks,
  taking masks, writing bounds, queueing and draining mutations, and every
  `WidgetMut` guard;
- **the ten passes** — event, focusable, focus, mutate, style, layout,
  compose, paint, accessibility, action (`PassPipeline::tick`);
- **layout** and **paint**, which run inside the tick;
- **the a11y sink**, driven by pass 9 on the same thread;
- **the inspector's capture**, which the pipeline drives through the
  observer slot on the same thread;
- **the platform event loop**, which owns the pipeline and the window.

The rule is compile-enforced first: `Arena` and `PassPipeline` are `!Send`
and `!Sync` (see the table below), so safe Rust cannot move them across a
thread. The debug assertion is defence in depth for the day a bound
loosens — a widget trait object that becomes `Send`, an injected stage that
becomes shareable.

## The asserted doors

Each row is a door whose first statement is
`ThreadOwner::assert_current("<door>")`. The m180 suite parses this table
and the two source files and fails if the sets differ.

| Door                               |
| ---------------------------------- |
| `Arena::set_root`                  |
| `Arena::add_child`                 |
| `Arena::remove_subtree`             |
| `Arena::reorder_children`           |
| `Arena::merge_mask`                |
| `Arena::take_masks`                |
| `Arena::update_bounds`             |
| `Arena::queue_mutation`            |
| `Arena::drain_mutations`           |
| `Arena::mutate`                    |
| `PassPipeline::mount_root`         |
| `PassPipeline::add_child`          |
| `PassPipeline::request_focus`      |
| `PassPipeline::focus_move`         |
| `PassPipeline::focus_move_in`      |
| `PassPipeline::scroll_into_view`   |
| `PassPipeline::queue_pointer`      |
| `PassPipeline::announce`           |
| `PassPipeline::clear_announcement`  |
| `PassPipeline::dispatch_pointer`   |
| `PassPipeline::dispatch_key`       |
| `PassPipeline::dispatch_ime`       |
| `PassPipeline::dispatch_a11y_action`|
| `PassPipeline::tick`               |

`Arena::mutate` also covers the guards it hands out: a `WidgetMut` can only
exist after the checked door, and its drop merges masks through the checked
arena. `PassPipeline::tick` is the paint door: layout, compose, paint and the
a11y pass all run inside it, so one check guards the whole frame.

## What crosses threads

| Type                    | `Send` | `Sync` | Why                                                              |
| ----------------------- | :----: | :----: | ---------------------------------------------------------------- |
| `CausalRecorder`        |  yes   |  yes   | `Arc<Mutex<Recording>>` plus atomics — shared with every session   |
| `RecorderHandle`        |  yes   |  yes   | the same shared state, installed as the pipeline's observer       |
| `ThreadOwner`           |  yes   |  yes   | a `ThreadId`; moving it is how the m180 suite proves the check     |
| `NodeId`                |  yes   |  yes   | a `NonZeroU64`                                                    |
| `WireEvent`             |  yes   |  yes   | owned strings and numbers, serialized on the observing thread     |
| `TreeSnapshot`          |  yes   |  yes   | owned nodes, shared to the a11y sink and the inspector as `Arc`   |
| `Arena`                 |  no    |  no    | `Box<dyn Widget>` and widget state are single-threaded             |
| `PassPipeline`          |  no    |  no    | owns the arena, the `Flux` reactive owner, and boxed stages        |

The `!Send` entries are compiler facts, not policy: a change that tried to
move a pipeline would fail to compile before any assertion ran. The positive
entries are pinned by the m180 suite (`is_send`/`is_sync` bounds).

## The inspector exception boundary

`alacer-inspect` is the one place where two threads intentionally meet, and
it meets through a mutex, never through the pipeline:

- the **frame loop** drives `RecorderHandle::observe` (the observer slot) on
  the main thread, which serializes each fact and pushes it onto the
  recorder's broadcast queue;
- **session threads** (one per inspector connection, spawned by
  `InspectorServer::serve_forever`, which itself runs on the accept thread
  `attach_inspector` spawns) call `CausalRecorder::take_broadcast` and write
  the drained payloads to their sockets;
- readers (`CausalRecorder::frames`, `edges`, …) lock the same recording.

`RecorderHandle::observe` and `CausalRecorder::take_broadcast` are therefore
**not** guarded by a main-thread assertion, by design. The mutex is the
contract there: facts are stamped with one monotonic number under the same
lock the rings are written under, so a drain observes each fact once and in
push order. The m180 suite exercises the boundary directly: a worker thread
observes a numbered frame sequence, the main thread drains, and the test
pins no loss and no reorder.

## Adding a thread

1. **Do not move the pipeline.** A new thread gets owned data or a shared
   handle from the table above; it never gets `&mut Arena`, `&mut
   PassPipeline`, or a `Box<dyn InspectObserver>` it did not own.
2. **Facts cross the recorder, not the tree.** If a worker learns something
   the inspector should see, it sends a fact through the recorder's mutex
   (or another explicitly shared channel), exactly as the session threads
   read them.
3. **Prove the crossing type.** A new type that crosses threads joins the
   table and gets an `is_send`/`is_sync` assertion in the m180 suite. A type
   that cannot be proved stays on the owning thread.
4. **A new main-thread door gets the check.** Add
   `self.owner.assert_current("Type::door")` as the door's first statement,
   add the row above, and the m180 suite will require the two to agree.
5. **An exception is named, never silent.** If a door must run off-thread,
   it must not carry the check; document it in this file under the
   exception boundary and test the crossing. Two exceptions exist today:
   `RecorderHandle::observe` and `CausalRecorder::take_broadcast`.

## Why the assertion is free in release

`ThreadOwner` stores its `ThreadId` in a field compiled only under
`cfg(debug_assertions)`, so in release the type is zero-sized and
`ThreadOwner::new()` is the empty struct literal. `assert_current`'s body is
likewise split: in debug it calls a `check_current` helper (a `ThreadId`
comparison and a panic arm), and in release it is `let _ = door;` with no
call, no branch, and no read. The optimiser has nothing to remove because
the code was never emitted. In debug a violation panics with the door, both
thread ids, the reaching thread's name, and a pointer to this document.
