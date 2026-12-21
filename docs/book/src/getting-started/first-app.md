# Your first app

This is the smallest complete Alacer program: one signal, one bound label,
one button. It is the `counter` example without the window, so it runs
anywhere and prints what it mounted.

```rust
use alacer::core::flux::{Flux, RenderBinding};
use alacer::pipeline_default;
use alacer::prelude::*;
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use reactive_graph::traits::{GetUntracked as _, Set as _};

fn main() {
    let mut pipeline = pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());

    let count = pipeline.flux().signal(0_i32);
    let text = RenderBinding::new("Clicked 0 times".to_string());
    let label = pipeline.add_child(root, Label::bound(text.clone()).boxed());
    let _ = pipeline.add_child(
        root,
        Button::new("Increment")
            .on_click(move || {
                Flux::batch_of(|| {
                    let current = count.try_get_untracked().unwrap_or_default();
                    count.set(current + 1);
                });
            })
            .boxed(),
    );

    pipeline.flux_mut().bind_value(
        count,
        label,
        &text,
        Change::LAYOUT.union(Change::PAINT),
        |n: &i32| format!("Clicked {n} times"),
    );

    println!("mounted the counter at {root}");
}
```

Three things are worth noticing:

1. **Writes are batched.** The click handler wraps its work in
   `Flux::batch_of`, so a burst of writes drains as one batch and queues one
   union of masks.
2. **Masks are explicit.** `bind_value` names the masks the bound label pays
   (`LAYOUT | PAINT`) every time the mapped text changes.
3. **The pipeline owns the tree.** `mount_root` and `add_child` return
   `NodeId`s; widgets are mutated in place, never rebuilt per frame.

To open a real window instead of printing, keep the same code and end with
`alacer::run_window(pipeline, "Alacer counter", (360.0, 200.0), backend)`
(see `crates/alacer/examples/counter.rs`). The concepts start with
[the invalidation currency](../concepts/invalidation-currency.md).
