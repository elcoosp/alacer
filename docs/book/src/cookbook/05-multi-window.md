# Multi-window

**Problem:** an app wants more than one window (a main editor and a detached
preview, say).

**Solution:** today the honest answer is **one window**. `AppBuilder` opens
exactly one window described by `WindowConfig`; the roadmap's M213 is the row
that adds N windows with a per-window pipeline and a shared flux. Until it
lands, configure the one window fully and use in-app panes for the second
surface.

```rust
use alacer::WindowConfig;

let main = WindowConfig::default()
    .with_title("Main")
    .with_size((800.0, 600.0))
    .with_min_size((480.0, 320.0));

assert_eq!(main.title(), "Main");
assert_eq!(main.size(), (800.0, 600.0));
assert_eq!(main.min_size(), Some((480.0, 320.0)));
println!("main window: {}x{}", main.size().0, main.size().1);
// => main window: 800x600
```

**Gotchas**

- `AppBuilder::window` takes one config. There is no door that opens a
  second window yet; M213 is the row that adds it (see [`docs/roadmap-production.md`](../../../../docs/roadmap-production.md)).
- Sizes and positions are logical pixels; the platform scales them per
  monitor.
- For a second surface today, use a `SplitPane` or a `TabPanel` inside the
  one window.
- A detached-window design is still worth writing down: M213's per-window
  pipeline plus the shared flux is the shape it will have.

**See also:** [`crates/alacer-platform/src/lib.rs`](../../../../crates/alacer-platform/src/lib.rs)
owns `WindowConfig`, and [`crates/alacer/examples/window_config.rs`](../../../../crates/alacer/examples/window_config.rs)
chains every attribute.
