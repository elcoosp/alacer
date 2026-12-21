# Testing an app

**Problem:** you want a test that clicks the real button and reads the real
state, not a mock tree.

**Solution:** `TestHarness` runs the real ten-pass pipeline with a software
rasterizer: mount widgets, dispatch real pointer and key events, then read the
a11y tree or the pixels. It is axiom A4 in a struct, which is why a headless
test can trust what it sees.

```rust
use alacer::core::flux::Flux;
use alacer::testing::TestHarness;
use alacer::widgets::{BoxedWidget as _, Button, Column};
use reactive_graph::traits::{GetUntracked as _, Set as _};

let mut harness = TestHarness::new(320.0, 200.0);
let root = harness.mount(Column::new().padding(8.0).boxed());

// The signal lives in the harness's flux, so it outlives every frame.
let clicks = harness.pipeline().flux().signal(0_i32);
let button = harness.add_child(
    root,
    Button::new("Increment")
        .on_click(move || {
            Flux::batch_of(|| {
                let next = clicks.try_get_untracked().unwrap_or_default() + 1;
                clicks.set(next);
            });
        })
        .boxed(),
);
harness.settle();

let center = harness.bounds(button).center();
harness.click(center);

assert_eq!(clicks.try_get_untracked(), Some(1));
println!("clicks: {}", clicks.try_get_untracked().unwrap_or_default());
// => clicks: 1
```

**Gotchas**

- `click`, `drag`, `key` and `type_text` dispatch through the same routes the
  window does. Do not poke widget state directly unless the test is about the
  mutate seam itself.
- Call `settle()` between interactions. It ticks until no pass has work, which
  is the idle contract, not a fixed frame count.
- For a layout coordinate, read `harness.bounds(node).center()` instead of
  hard-coding a pixel.
- Snapshots are reviewed artifacts. `BLESS=1` regenerates them, and blessing is
  a code review, never a silent overwrite.
- Keep app state in a signal you own, outside the harness's tree, so the test
  can assert it after the click.

**See also:** [Testing as a product](../testing.md) is the guide, and
[`crates/alacer-testing/src/lib.rs`](../../../../crates/alacer-testing/src/lib.rs)
is the harness's API.
