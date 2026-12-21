# A virtualized list

**Problem:** a list has 100,000 rows, and mounting all of them would cost the
arena 100,000 widgets and the a11y tree 100,000 nodes.

**Solution:** `VirtualList` declares the row count and mounts only the window
the viewport names. The builder runs for mounted rows only, and the handle's
`mount_window` keeps the window in sync after a scroll. Scroll to the middle
and back: the node count never moves.

```rust
use alacer::widgets::{Label, VirtualList};

let list = VirtualList::new(100_000, 26.0, 520.0, |index| {
    Box::new(Label::new(format!("Row {index}")))
})
// No overscan, so the window is exactly the rows the viewport shows.
.overscan(0);
let handle = list.handle();
let window = handle.window();

assert_eq!(handle.rows(), 100_000);
assert_eq!(window.first(), 0);
assert!(
    window.len() >= 20,
    "the window covers the 520 px viewport (at least 20 rows of 26 px)"
);

println!("declared rows: {}", handle.rows());
// => declared rows: 100000
```

**Gotchas**

- The widget keeps the window's arithmetic; the app owns the tree. After a
  scroll or a jump, call `mount_window` from the patch hook before the next
  frame.
- Use `scroll_to_index` for a jump, not a raw offset, so the row is placed
  inside the window rather than at its edge.
- Overscan trades a few extra rows for smoother scrolling. Three is a good
  default.
- Off-screen rows still carry set-size and position-in-set through the a11y
  tier: a screen reader knows the list is 100,000 rows long even when twenty
  are mounted.
- Row height is uniform in this windowed list. If your rows vary, the window
  arithmetic is the wrong tool today.

**See also:** [`crates/alacer-widgets/src/virtual_list.rs`](../../../../crates/alacer-widgets/src/virtual_list.rs)
is the widget, and [`crates/alacer/examples/virtual_list.rs`](../../../../crates/alacer/examples/virtual_list.rs)
runs the 100k-row window with jump buttons.
