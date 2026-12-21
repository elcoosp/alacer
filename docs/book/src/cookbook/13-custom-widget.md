# A custom widget

**Problem:** the app needs a control the widget canon does not ship (a star
rating, a color chip, a domain-specific gauge).

**Solution:** implement `Widget`. Only three methods are required: `role`,
`label`, and the `Any` hatch `as_any_mut`. Every other hook is defaulted and
honest when you skip it: the widget is reachable, named, and refuses asks it
does not answer. Override a hook only when you mean it.

```rust
use alacer::core::widget::{LabelSource, Role, Widget};
use alacer::testing::TestHarness;

/// A five-star rating: a value-bearing control with a fixed name.
struct Rating {
    stars: u8,
}

impl Widget for Rating {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn role(&self) -> Role {
        Role::Slider
    }
    fn label(&self) -> LabelSource {
        LabelSource::text("Rating")
    }
    fn value(&self) -> Option<String> {
        Some(self.stars.to_string())
    }
}

let mut harness = TestHarness::new(240.0, 120.0);
harness.mount(Box::new(Rating { stars: 4 }));
harness.settle();

let node = harness.expect_a11y(Role::Slider, "Rating");
assert_eq!(node.value.as_deref(), Some("4"));
println!("announced: Rating, 4");
// => announced: Rating, 4
```

**Gotchas**

- Mutate only yourself. Handlers get `&mut self` and an `EventCtx`; they never
  reach into other widgets, because the pass system owns the tree.
- Refuse honestly: `EventResponse::Ignored` for an event you did not consume,
  `false` from `on_a11y_action` for an ask you do not answer.
- If you answer an a11y ask, also advertise it through `a11y_actions`, so the
  AT knows the door exists.
- The `Widget` derive covers only `role`, `label` and the `Any` hatch. If you
  need a hook, write the impl by hand; the two cannot be combined.

**See also:** [the custom-widget contract](../../../../docs/production/custom-widgets.md)
and [`crates/alacer/examples/derive_widget.rs`](../../../../crates/alacer/examples/derive_widget.rs)
for the derive's whole surface.
