# Flux: the reactive core

Terms: flux, signal, memo, effect, owner, RenderEffect

**Flux** is the reactive layer around the adopted `reactive_graph` crate:
signals, memos, effects and owners. It sits *upstream* of invalidation and
never mutates widgets.

## The mental model: a river above the mill

Reactivity is a river; the pass pipeline is the mill downstream. A view reads
a signal, a handler writes it, and `reactive_graph` decides which memos and
effects must re-run. What Alacer adds is the last mile: an effect's drain ends
by queueing `Change` masks on arena nodes, never by touching the tree.

- A **signal** is a value handle (`RwSignal`) a view reads and a handler
  writes.
- A **memo** is a derived signal: a cached computation that re-runs only when
  a dependency it read changes.
- An **effect** is a computation run for its side effects. Here the side
  effect is a mask.
- An **owner** is a scope that owns effects and values and disposes them in
  order. It survives hot-patch frames, which is why state survives a reload.
- A **`RenderEffect`** is a synchronous-first-run effect bound to one dynamic
  render slot: the bridge the view closure uses.

The rule that keeps the design honest is one sentence: *reactivity is
upstream of invalidation*. A widget never observes a signal directly. That is
why a bound label and the accessibility tree always agree about a write: both
read the same mask the same effect queued.

```mermaid
flowchart LR
    H["handler"] -->|set| S["signal"]
    S --> M["memo"]
    S --> E["effect"]
    M --> E
    E -->|"masks, never mutation"| Q["mask queue"]
    Q --> P["pass pipeline"]
```

Batching is the scheduling contract, not an optimisation detail. One write
batch produces at most one layout+paint cycle: N synchronous writes inside
`batch` coalesce into one effect rerun, which queues the union of the masks it
decided on.

## A runnable example

```rust
use alacer::core::flux::Flux;
use reactive_graph::traits::{Get as _, Set as _};

let flux = Flux::new();
let count = flux.signal(0_i32);
let doubled = flux.memo(move |_| count.get() * 2);
assert_eq!(doubled.get(), 0);

// Two writes, one batch: the memo re-runs once and reads the final value.
Flux::batch_of(|| {
    count.set(3);
    count.set(4);
});
assert_eq!(doubled.get(), 8);
println!("{}", doubled.get());
// => 8
```

## Common mistakes

- **Mutating widgets from an effect.** The mask bridge exists so that effects
  compute *what changed*, not *how to change it*. Widget mutation belongs to
  the `mutate` pass; an effect that reaches into the arena breaks the single
  rule the whole design rests on.
- **Writing outside a batch when several signals move together.** Unbatched
  writes can rerun an effect per write; the masks still coalesce in the queue,
  but the reactive work is paid more than once.
- **Assuming a memo is eager.** A memo recomputes when read (pull), after its
  dependencies mark it dirty (push). Code that relies on a side effect inside
  a memo is relying on when someone happens to read it.
- **Leaking an owner.** Values created under an owner die with it. Holding a
  signal past its owner's disposal is a use-after-free the type system cannot
  see; keep the owner alive for as long as its signals are captured.
- **Binding without a mask decision.** `Flux::bind` asks the closure for the
  masks a value change implies. Returning `Change::ALL` "to be safe" turns
  every write into a full relayout, repaint and re-announcement.

The decision to adopt rather than reimplement, and exactly what Alacer adds
and gives upstream, are specified in
[architecture §5.1](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#51-decision-adopt-reactive_graph-extend-upstream)
and
[§5.2](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#52-what-alacer-adds-and-gives-upstream).
The tree the masks land on is [the arena](arena.md).
