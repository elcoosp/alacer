# Drag to reorder

**Problem:** dragging a row should move it in the list.

**Solution:** there is no reorder widget, but the pieces are real. Pointer
capture (ADR-0025) keeps routing a gesture to the row it started on even when
the pointer leaves it, so the release always comes back. The app owns the
order: the row mutates its own model on release, and the view re-renders from
that model.

```rust
use std::cell::RefCell;
use std::rc::Rc;

use alacer::core::events::{EventCtx, PointerEvent};
use alacer::core::geom::Point;
use alacer::core::style::{Size2, Style};
use alacer::core::widget::{EventResponse, LabelSource, Role, Widget};
use alacer::testing::TestHarness;

/// One draggable row: on release it moves its own label to the end of the
/// shared order. Capture is what delivers the release even outside the row.
struct DragRow {
    item: &'static str,
    order: Rc<RefCell<Vec<&'static str>>>,
}

impl Widget for DragRow {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn role(&self) -> Role {
        Role::ListItem
    }
    fn label(&self) -> LabelSource {
        LabelSource::text(self.item)
    }
    fn style(&self) -> Style {
        Style {
            size: Size2 {
                width: Some(240.0),
                height: Some(120.0),
            },
            ..Style::default()
        }
    }
    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        if matches!(event, PointerEvent::Up { .. }) {
            let mut order = self.order.borrow_mut();
            if let Some(index) = order.iter().position(|item| *item == self.item) {
                let item = order.remove(index);
                order.push(item);
            }
        }
        EventResponse::Handled
    }
}

let order = Rc::new(RefCell::new(vec!["alpha", "beta", "gamma"]));
let mut harness = TestHarness::new(240.0, 120.0);
let row = harness.mount(Box::new(DragRow {
    item: "alpha",
    order: Rc::clone(&order),
}));
harness.settle();

let from = harness.bounds(row).center();
harness.drag(from, Point::new(from.x + 20.0, from.y));

assert_eq!(*order.borrow(), vec!["beta", "gamma", "alpha"]);
println!("order: {}", order.borrow().join(", "));
// => order: beta, gamma, alpha
```

**Gotchas**

- Reorder your model on release, not on every move. The gesture's phases are
  the story: a start value, then the landed one.
- Capture is for the pointer, not the wheel: a wheel scroll follows the hover,
  so it will not arrive at a captured row.
- Do not rebuild the row tree mid-gesture. Write the model and let the
  reconciler patch after the release.
- A real list wants an insertion indicator and an a11y alternative (move up /
  move down actions). A drag is never the only door.

**See also:** [`crates/alacer/examples/drag_capture.rs`](../../../../crates/alacer/examples/drag_capture.rs)
shows capture delivering events past the widget's edge, and
[`crates/alacer/examples/drag_gesture.rs`](../../../../crates/alacer/examples/drag_gesture.rs)
shows the gesture as one causal record per phase.
