# Migrating from Slint to Alacer

> Scope note (honesty rule): this guide maps **Slint 1.x** concepts (the
> `.slint` declarative language, properties, callbacks, `slint-build`) onto
> Alacer **0.17.0** as frozen by M181/M182/M188 — the curated
> [`alacer::prelude`], the `AppBuilder`/`WindowConfig` shell, the `Widget`
> trait, and the `#[non_exhaustive]` enums. Slint moves; check your version,
> treat the *concepts* as the durable part.
>
> Code fences here follow the book's convention: an Alacer `rust` fence must
> compile; the Slint side is a `slint` fence (not Rust, so not compiled).

Slint and Alacer are both retained-mode, both compile a declarative
description ahead of time, and both care about partial redraw. The split is
the language: Slint is a two-language framework (a UI language plus Rust
glue), Alacer is one Rust surface (`rsx!` is a proc macro, not a compiler for
a separate DSL).

## Mental model

| Slint | Alacer |
| --- | --- |
| `.slint` UI language compiled by `slint-build` | `rsx!` proc macro in ordinary Rust |
| `property <int> count: 0;` with automatic dependency bindings | `FluxRwSignal<i32>`; explicit writes, `RenderBinding` for formatted slots |
| `callback clicked();` invoked from the UI | `on_click: move \|\| …` closure prop |
| `slint::include_modules!()` glue | no generated module: the element registry mounts `ViewNode` |
| `.slint` runtime interpreter (`slint-viewer`, tooling) | no interpreter; `rsx!` compiles to Rust |
| Rust struct + `ComponentHandle` | `AppBuilder` + pipeline |

## Components and layouts

Slint:

```slint
export component Counter inherits Window {
    in-out property <int> count: 0;
    callback increment();

    VerticalLayout {
        padding: 16px;
        spacing: 12px;
        Text { text: "Clicked \{count\} times"; }
        Button { text: "Increment"; clicked => { root.increment(); } }
    }
}
```

Alacer:

```rust
use alacer::prelude::*;
use reactive_graph::traits::{GetUntracked as _, Set as _};

fn counter_view(count: FluxRwSignal<i32>, binding: RenderBinding<String>) -> ViewNode {
    rsx! {
        column { gap: 12.0, padding: 16.0,
            label { binding: binding }
            button {
                text: "Increment",
                on_click: move || {
                    Flux::batch_of(|| count.set(count.get_untracked() + 1));
                }
            }
        }
    }
}
```

Slint's dependency tracker re-evaluates a property binding when its inputs
change. Alacer does not auto-derive bindings: you write the signal in a
handler and connect the widget slot with `bind_value` (or pass a
`RenderBinding`), declaring which `Change` masks the update means.

## Properties, callbacks and models

| Slint | Alacer |
| --- | --- |
| `property <int> x: 0;` | `pipeline.flux().signal(0_i32)` |
| `x: other + 1;` (auto binding) | explicit `set` in a handler, then `bind_value` with masks |
| `callback save();` | a closure prop (`on_click`, `on_changed`) or a function argument |
| `for item in model: Text { text: item; }` | `for item in items.iter() { label { key: item.id, text: item.name } }` |
| `if cond : Text { … }` | `if cond { … } else { … }` (the grammar requires `else`) |
| `HorizontalLayout` / `VerticalLayout` / `GridLayout` | `Row` / `Column` / `Table` |
| `spacing`, `padding` | `.gap()`, `.padding()` |
| global singleton | an ordinary `static`/`Rc` handle you pass |

Repeaters map onto the keyed `for` production:

```rust
use alacer::prelude::*;

fn todo_list(items: &[String]) -> ViewNode {
    rsx! {
        column { gap: 4.0,
            for (index, item) in items.iter().enumerate() {
                label { key: index as u64, text: item.clone() }
            }
        }
    }
}
```

## The app shell

```rust
use alacer::widgets::Column;
use alacer::{pipeline_default, AppBuilder, WindowConfig};

fn main() {
    let pipeline = pipeline_default();
    let _ = AppBuilder::new(pipeline)
        .widget(Column::new().gap(8.0).boxed())
        .window(
            WindowConfig::default()
                .with_title("Slint port")
                .with_size((640.0, 480.0)),
        )
        .run();
}
```

## What does not map

- **The `.slint` language and its compiler.** Slint ships a large compiler
  for its own DSL plus an LSP; Alacer deliberately has no external DSL
  (architecture §15). `rsx!` is a Rust proc macro, so Slint's language
  features (states, transitions, `@children`, `@linear-gradient`, imports,
  `global` singletons, `export`) have no syntax here. You express the same
  tree with Rust control flow and widget props.
- **The embedded interpreter.** Slint can interpret `.slint` at runtime for
  tooling and live preview (`slint-viewer`); Alacer has no interpreter and
  no `.slint` loader. The view is Rust that must be compiled.
- **Two-language ownership split.** In Slint the UI language owns layout and
  bindings and Rust owns logic. In Alacer everything is Rust: there is no
  generated `include_modules!` type, no `ComponentHandle`, no property
  getter/setter surface.
- **The renderer and target matrix.** Slint targets desktop, embedded and
  microcontrollers with its own Skia/software renderers. Alacer targets
  desktop OSes through winit with wgpu or softbuffer; no MCU target, no
  Slint renderer.
- **Licensing and embedding.** Slint's runtime is GPL/commercial
  under its own license; Alacer is Apache-2.0/MIT. You cannot
  embed the Slint runtime and Alacer in one process and expect the two UI
  trees to share state or accessibility.
- **Accessibility model.** Slint derives accessibility from its declarative
  element tree and `accessible-*` properties. Alacer makes `Widget::role()`
  and `Widget::label()` required Rust trait methods and builds an AccessKit
  tree from them; there is no `accessible-label` property to set from a DSL.
- **Live preview and hot reload.** Slint's `slint-viewer` live preview has no
  counterpart; Alacer's hot reload is the `hot-reload` feature over
  `subsecond`, patching the view generation while state survives
  (`docs/production/hot-reload.md`).

## Testing

Slint has its own testing crate and interpreter-backed harness. Alacer's
`TestHarness` runs the real pipeline headlessly and exposes the a11y tree as
the query API:

```rust
use alacer::testing::TestHarness;
use alacer::widgets::{BoxedWidget as _, Button, Column};
use alacer_core::Role;

fn main() {
    let mut harness = TestHarness::new(320.0, 240.0);
    let root = harness.mount(Column::new().gap(12.0).boxed());
    let _ = harness.add_child(root, Button::new("Increment").boxed());
    harness.tick();

    assert!(harness.query(Role::Button).named("Increment").exists());
    harness.press(Role::Button, "Increment");
    harness.snapshot("counter");
}
```
