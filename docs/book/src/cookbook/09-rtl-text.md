# Right-to-left text

**Problem:** the app ships an Arabic or Hebrew locale, and rows, padding and
scroll origins must mirror.

**Solution:** declare the inline direction on the subtree and use logical
edges. `Style::direction` is `Some(Direction::Rtl)`, and `padding_start` /
`padding_end` resolve against it: start is the right edge in RTL, the left
edge in LTR. The text layer shapes its own bidi runs; the layout layer mirrors
the boxes.

```rust
use alacer::core::style::{Direction, Style};

let style = Style {
    padding: 8.0,
    padding_start: Some(16.0),
    direction: Some(Direction::Rtl),
    ..Style::row()
};

let rtl = style.padding_edges(Direction::Rtl);
assert_eq!(rtl.right, 16.0, "start is the right edge in RTL");
assert_eq!(rtl.left, 8.0, "the physical base fills the other edge");

let ltr = style.padding_edges(Direction::Ltr);
assert_eq!(ltr.left, 16.0, "start is the left edge in LTR");

println!("rtl start padding: {} px on the right", rtl.right);
// => rtl start padding: 16 px on the right
```

**Gotchas**

- Use the logical properties (`padding_start`, `margin_start`,
  `border_start`) for anything that must mirror. A hard-coded physical left
  is a bug in an RTL build.
- Direction is inherited: declare it once on the root of the mirrored
  subtree, not on every row.
- Bidi is per paragraph, not per widget: mixed Hebrew/English text keeps its
  runs inside one label. Never split a sentence to "fix" order.
- The direction is a layout input. It does not translate text; the message
  catalog does that.

**See also:** [`crates/alacer-core/src/style.rs`](../../../../crates/alacer-core/src/style.rs)
owns `Direction` and the edge resolution, and
[Layout](../concepts/layout.md) explains where the resolved edges land.
