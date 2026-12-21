# Flux: the reactive core

**Flux** is the reactive layer around the adopted `reactive_graph` crate:
signals, memos, effects, and owners. It sits *upstream* of invalidation and
never mutates widgets.

- A **signal** is a value handle a view reads and a handler writes.
- A **memo** is a derived signal: a cached computation that re-runs only
  when something it read changes.
- An **effect** is a computation run for its side effects. In Alacer an
  effect's drain ends by queuing masks, never by touching the tree.
- An **owner** is a `reactive_graph` scope that owns effects and values and
  disposes them in order. It survives hot-reload frames.

The rule that keeps the design honest is one sentence: *reactivity is
upstream of invalidation*. Effects queue `Change` masks; the passes consume
them. A widget never observes a signal directly, which is why a bound label
and the a11y tree always agree about a write.

```rust
use alacer::core::flux::Flux;
use reactive_graph::traits::{Get as _, Set as _};

let flux = Flux::new();
let count = flux.signal(0_i32);
let doubled = flux.memo(move |_| count.get() * 2);
assert_eq!(doubled.get(), 0);
Flux::batch_of(|| {
    count.set(3);
    count.set(4);
});
assert_eq!(doubled.get(), 8);
```

Alacer adds batching (`Flux::batch_of`), the mask queue, the render-slot
binding (`RenderBinding`), and the causal capture the inspector reads.
`reactive_graph` provides the dependency graph, the owner tree, and the
scheduling primitives. Read
[architecture §5.1 (adopt `reactive_graph`, extend upstream)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#51-decision-adopt-reactive_graph-extend-upstream)
and
[§5.2 (what Alacer adds and gives upstream)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#52-what-alacer-adds-and-gives-upstream).
