# Custom widgets: the extension contract (M188, ADR-0193)

The `Widget` trait (`alacer-core::widget::Widget`) is the framework's one
extension point: the widget canon in `alacer-widgets` implements it, and an
application implements it for its own controls. M188 freezes its shape for
1.0. This page is the contract: what you must implement, what the derive
covers, and what the framework guarantees.

## The shape: three required methods, fifty defaulted hooks

A `Widget` is a `'static` retained value. The required set is deliberately
small:

- `role() -> Role` — the semantic role the a11y tree announces.
- `label() -> LabelSource` — the accessible name source.
- `as_any_mut() -> &mut dyn Any` — the patch hatch; implement it as
  `{ self }`.

Every other method is a **defaulted hook - overriding is optional**. The
complete table, with each method's stability, lives on the trait itself
(`crates/alacer-core/src/widget.rs`, "Method set"). The defaults are honest
absences, not placeholders: a widget that overrides nothing is still
reachable, named, and refuses every ask it does not answer.

## Implementing `Widget` by hand

```rust
use alacer_core::{LabelSource, Role, Widget};
use alacer_core::events::{EventCtx, KeyEvent, EventResponse};

struct Rating {
    stars: u8,
}

impl Widget for Rating {
    fn role(&self) -> Role {
        Role::Slider
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("Rating")
    }

    fn value(&self) -> Option<String> {
        Some(self.stars.to_string())
    }

    fn on_key_event(&mut self, _ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        // Mutate your own state; request masks through `ctx`.
        let _ = event;
        EventResponse::Ignored
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
```

The hand-written impl owns every hook it overrides. Two rules matter:

- **Mutate only yourself.** Handlers receive `&mut self` and an `EventCtx`;
  never reach into other widgets (the pass system owns the tree).
- **Refuse honestly.** Return `EventResponse::Ignored` for an event you do
  not consume, and `false` from `on_a11y_action` for an ask you do not
  answer. Refusal is observable; a munged answer is a lie to the AT.

## Using `#[derive(Widget)]`

The derive generates the required pair plus the `Any` upcast:

```rust
use alacer_macro::Widget;

#[derive(Widget)]
#[widget(role = "button", label = "Save")]
struct SaveButton;

#[derive(Widget)]
#[widget(role = "container", label = from_children)]
struct Panel;
```

It is deliberately narrow: it generates `role`, `label` and `as_any_mut`
only, and every other method rides the trait's default. If you need a hook,
implement `Widget` by hand — one impl per type, so the derive and a hand
impl cannot be combined.

The derive takes exactly two entries:

| Attribute | Form | Required | Meaning |
| --- | --- | --- | --- |
| `role` | `role = "<Role::name word>"` | yes | The semantic role. The vocabulary is `Role::name`'s own (`button`, `container`, `text_input`, `scroll_area`, …). `live_region` is refused: the pipeline builds that node itself (ADR-0024). |
| `label` | `label = "<text>"` or `label = from_children` | yes | The accessible name. A string becomes `LabelSource::text`; `from_children` becomes `LabelSource::FromChildren` for containers that aggregate their descendants' names. |

An unknown entry is a compile error that names the entry and the accepted
surface:

```text
error: unknown `#[widget]` entry `paint`; help: the attribute takes `role` and `label`
```

The surface is frozen: `role` and `label` are the whole of it at 1.0. The
compile-fail case is `crates/alacer-macro/tests/ui/widget_unknown_attribute.rs`.

## What is guaranteed

- **The required pair stays required.** A widget that cannot be named does
  not compile; the derive cannot be used without both entries.
- **The defaulted hooks stay defaulted.** Adding an override is always
  optional, and every default is the honest absence documented beside it.
- **The method set is frozen at 1.0.** No hook is removed or made required
  without a semver-breaking release; the trait's table is the record.
- **The attribute surface is frozen.** `role` and `label` are the accepted
  entries; a new one is a documented, tested change.

## What is not guaranteed

- **The role vocabulary is a value set, not a closed set of widgets.** The
  derive can name any `Role`, but naming a role does not give a control that
  role's doors: `on_a11y_action`, `selection`, `value` and the rest still
  ride their defaults unless you override them.
- **Defaulted hooks are not a11y properties until overridden.** The tree
  only carries what a widget answers; a role that requires a name gets one
  from `label`, but a value control with no `value()` announces no value.
- **The derive does not generate event handling, layout or painting.** A
  derived widget is a named, reachable, inert control until you add the
  behavior (by hand-written impl or by composing existing widgets).
- **`as_any_mut` is a downcast hatch, not a type-erased API.** It is exactly
  `{ self }`; patchers downcast to the concrete type and must know it.
