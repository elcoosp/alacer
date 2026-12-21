# Accessibility for app authors

Accessibility in Alacer is a type contract first: `role()` and `label()`
have no defaults, so a widget you write cannot exist unnamed or unroled.
The rest is the tree you fill in.

Read the full guide, with the checklist and the WCAG criteria one by one,
at [`docs/production/a11y-guide.md`](../../../production/a11y-guide.md).
The framework-level mapping is
[`docs/production/a11y/wcag.md`](../../../production/a11y/wcag.md).

## The split

- **The framework gives you** the role vocabulary, name sources, the value
  and state tiers, the action vocabulary with advertisement, live regions,
  language, one incremental snapshot per frame, and the AccessKit sink.
- **You give the framework** the facts only your app knows: the right role,
  a name for every control, the state you paint, the asks you answer, the
  language of your text, the announcement for a change that owns no widget,
  and a keyboard path for every pointer one.
- **The framework refuses** to guess a fact you did not declare, to rewrite
  widgets you did not ask it to, to run a screen reader in CI, or to judge
  pixels you paint yourself.

## A first test

The official query API is the a11y tree, and the walker is the first gate:

```rust
use alacer::testing::TestHarness;
use alacer::widgets::{BoxedWidget as _, Button, Column};

let mut harness = TestHarness::new(320.0, 240.0);
let root = harness.mount(Column::new().boxed());
harness.add_child(root, Button::new("Save").boxed());
harness.settle();
harness.assert_all_named();
assert!(harness.query(alacer::core::widget::Role::Button).named("Save").exists());
```

## Before you ship

The copy-pasteable checklist lives in the guide's §5. Each line names the
API or test that proves it; the M289 exit suite
(`crates/alacer-testing/tests/m289_exit_criteria.rs`) checks that every
named proof exists in the source.
