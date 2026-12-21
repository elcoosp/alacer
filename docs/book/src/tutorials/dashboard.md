# Dashboard

**Goal:** drive a real pipeline frame by frame, headlessly: theme a window,
bind a widget to a signal, and run the pass contract without a display.
The dashboard is the launch demo: a live CPU/memory chart, a filter field, a
theme toggle, and a headless beat that drives the same pipeline for 120
deterministic frames. The full program is
`crates/alacer/examples/dashboard.rs` (564 lines of compose-tier animation);
this chapter extracts the parts a first dashboard needs and runs them
headlessly.

Run the full example:

```sh
cargo run -p alacer --example dashboard
cargo run -p alacer --example dashboard -- --headless
```

## The code

A marked subset of `crates/alacer/examples/dashboard.rs`: one theme seam, one
bound progress bar, and the headless beat, without the chart, the service
list, or the patch-channel driver. The `// =>` line is the block's expected
output, asserted by `scripts/check_book_links.py`.

```rust
use alacer::core::color::Color;
use alacer::core::flux::{Flux, RenderBinding};
use alacer::core::geom::Size;
use alacer::core::theme::{Palette, ThemeSeam};
use alacer::pipeline_default;
use alacer::prelude::*;
use alacer::widgets::{BoxedWidget as _, Column, Progress};
use reactive_graph::traits::Set as _;

/// The midnight palette: every visible role is the theme's, and a swap
/// repaints every role that did not override it.
struct Midnight;

impl ThemeSeam for Midnight {
    fn palette(&self) -> Palette {
        Palette {
            surface: Color::rgb(12, 14, 20),
            panel: Color::rgb(22, 26, 36),
            accent: Color::rgb(240, 180, 41),
            ..Palette::CANON
        }
    }

    fn name(&self) -> &'static str {
        "midnight"
    }
}

fn main() {
    let mut pipeline = pipeline_default();
    // One theme write broadcasts PAINT; every un-overridden role repaints.
    pipeline.set_theme(Box::new(Midnight));

    let root = pipeline.mount_root(Column::new().gap(8.0).padding(16.0).boxed());
    let cpu = pipeline.flux().signal(0.42_f32);
    let cpu_binding = RenderBinding::new(0.42_f32);
    let bar = pipeline.add_child(
        root,
        Progress::bound("CPU", 0.0, 1.0, cpu_binding.clone()).boxed(),
    );
    pipeline.flux_mut().bind_value(
        cpu,
        bar,
        &cpu_binding,
        Change::PAINT,
        |value: &f32| *value,
    );

    // The headless beat: no window, no sleeps, the real pass pipeline.
    for sample in [0.42_f32, 0.55, 0.61, 0.58] {
        Flux::batch_of(|| cpu.set(sample));
        pipeline
            .tick(Size::new(480.0, 540.0))
            .expect("the headless frame");
    }
    println!("four dashboard frames driven");
    // => four dashboard frames driven
}
```

## What happened in the pipeline

- **The theme seam is one door.** `set_theme` installs a `ThemeSeam`; the
  paint pass resolves it once per frame, and roles that did not override a
  color follow it.
- **The binding prices the write.** `bind_value` names `PAINT` because only
  the bar's fill changes; the label's geometry does not.
- **The frame is data.** `tick` runs the whole pass contract and returns a
  `FrameReport`; `--headless` in the real example asserts beats on exactly
  this shape. Nothing here needs a window or a GPU: the same pipeline the
  window would drive runs to completion on a `Size`.

## Exercise

Change the sample sequence and print the `FrameReport`'s pass fields after
each tick. Which pass still ran when a sample repeated the previous value,
and which one went idle? (The answer is the masks: an unchanged write queues
nothing.)

Next: [Shipping](shipping.md), or [paint and the scene journal](../concepts/paint-and-journal.md)
for what the paint pass writes.
