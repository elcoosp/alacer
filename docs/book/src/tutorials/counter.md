# Counter

**Goal:** build the smallest complete Alacer app — one signal, one bound
label, one button — and watch a click travel from the handler to the pixels.
It is the framework's canon, and the same program as
`crates/alacer/examples/counter.rs`.

Run it:

```sh
cargo run -p alacer --example counter
```

## The code

A marked subset of `crates/alacer/examples/counter.rs`: the module doc
comment is omitted, the code is otherwise verbatim.

```rust
#![allow(deprecated)]

use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use alacer_core::flux::RenderBinding;
use reactive_graph::traits::{GetUntracked as _, Set as _};

fn main() {
    let mut pipeline = pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());

    let count = pipeline.flux().signal(0_i32);
    let binding = RenderBinding::new("Clicked 0 times".to_string());
    let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
    let _ = pipeline.add_child(
        root,
        Button::new("Increment")
            .on_click(move || {
                // One write batch per click: the ADR-6 contract at the seam.
                alacer_core::flux::Flux::batch_of(|| {
                    let current = count.try_get_untracked().unwrap_or_default();
                    count.set(current + 1);
                });
            })
            .boxed(),
    );

    pipeline.flux_mut().bind_value(
        count,
        label,
        &binding,
        alacer_core::Change::LAYOUT.union(alacer_core::Change::PAINT),
        |n: &i32| format!("Clicked {n} times"),
    );

    if let Err(error) =
        alacer::run_window(pipeline, "Alacer counter", (360.0, 200.0), backend_choice())
    {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
```

## What happened in the pipeline

- **The click is one write batch.** `Flux::batch_of` collapses the read and
  the write into one drain, and the scheduling contract (ADR-6) guarantees
  one layout + paint cycle for the batch, not one per write.
- **The binding is the bridge.** `Label::bound` reads a `RenderBinding`; the
  flux bridge writes it and queues the masks the app named.
- **The masks are the app's choice.** `LAYOUT | PAINT` because the text can
  change both the label's size and its pixels. The masks are a promise: the
  framework does exactly what they name and nothing else. A value that
  changes nothing queues nothing.
- **The window is the last line.** `run_window` mounts the pipeline on the
  chosen backend and runs the event loop; `ALACER_SOFTWARE=1` picks the
  software path for machines with no GPU.

## Exercise

Start the signal at `10` instead of `0`, and add a second label bound to the
same signal with `Change::PAINT` alone. Click a few times: the first label
re-measures, the second only repaints. Explain why both are correct.

Next: [Todo](todo.md), or read the [pass contract](../concepts/pass-contract.md)
to see what a tick does with those masks.
