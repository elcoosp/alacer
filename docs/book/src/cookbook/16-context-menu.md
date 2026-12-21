# A context menu

**Problem:** right-clicking (or pressing the Menu key) on a row should offer
that row's actions.

**Solution:** the menu tier exists (`Menu`, `MenuItem`, `MenuBar`), but the
context-menu routing does not yet: right-click and Menu-key dispatch, popup
positioning, and the optional native menu are M265, still pending in the
roadmap. Today you mount a `Menu` yourself and open it from a button, which is
the shape [`crates/alacer/examples/menu_bar.rs`](../../../../crates/alacer/examples/menu_bar.rs)
shows.

```rust,ignore
// ignore: right-click and Menu-key routing are M265 (pending); there is no context-menu element yet.
use alacer::prelude::*;

let _popup = rsx! {
    menu { name: "Row actions",
        menu_item { text: "Rename" }
        menu_item { text: "Delete" }
    }
};
```

**Gotchas**

- Do not fake a context menu with a hidden panel: the keyboard path (Menu key,
  Escape to close, focus return) is exactly what M265 owns.
- The menu tier's entries are ordinary controls: activation is one funnel
  (click, Enter while focused, the AT's default action).
- Presence is the app's wiring. The list is mounted while it is open and gone
  when it closes; there is no second `visible` flag.
- Check [`docs/roadmap-production.md`](../../../../docs/roadmap-production.md)
  for M265's status before promising this in an app.

**See also:** [`crates/alacer-widgets/src/menu.rs`](../../../../crates/alacer-widgets/src/menu.rs)
is the tier you can use today, and
[`crates/alacer/examples/menu_bar.rs`](../../../../crates/alacer/examples/menu_bar.rs)
mounts a summoned menu from a button.
