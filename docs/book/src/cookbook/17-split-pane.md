# A split pane

**Problem:** an editor beside a preview, with a divider the user can drag and
the keyboard can move.

**Solution:** `SplitPane` owns two panes sharing one extent. The `Splitter`
between them is a focusable control (role `splitter`) carrying the ratio; the
handle exposes the ratio and both panes' minimums re-normalize it so a pane
never collapses past its floor.

```rust
use alacer::widgets::{Orientation, SplitPane};

let pane = SplitPane::new(Orientation::Horizontal)
    .ratio(0.35)
    .first_min(120.0)
    .second_min(160.0);
let handle = pane.handle();

assert!((handle.ratio() - 0.35).abs() < f32::EPSILON);
println!("ratio: {:.2}", handle.ratio());
// => ratio: 0.35
```

**Gotchas**

- Mount your content inside `SplitPaneChild::first(handle)` /
  `second(handle)`, and the `Splitter` in one of them. The panes are ordinary
  containers; each child keeps its own role.
- The minimums are walls, not clamps on the initial ratio: a drag or key step
  that crosses one lands on the re-normalized value.
- The divider is keyboard-operable (arrows step, Shift takes the large step,
  Home/End are the walls). Do not add a second resize path.
- The ratio is shared state: read it from the handle, never from the painted
  pixels.

**See also:** [`crates/alacer-widgets/src/split.rs`](../../../../crates/alacer-widgets/src/split.rs)
is the widget, and [`crates/alacer/examples/split_pane.rs`](../../../../crates/alacer/examples/split_pane.rs)
drives the drag and the keys against the real pipeline.
