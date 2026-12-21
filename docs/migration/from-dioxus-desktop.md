# Migrating from Dioxus desktop to Alacer

> Scope note (honesty rule): this guide maps **Dioxus 0.6-era desktop**
> concepts (components, hooks, `rsx!`, `dx serve`) onto Alacer **0.17.0** as
> frozen by M181/M182/M188 — the curated [`alacer::prelude`], the
> `AppBuilder`/`WindowConfig` shell, the `Widget` trait, and the
> `#[non_exhaustive]` enums. Dioxus moves fast and its desktop renderer has
> changed across releases: check your version, treat the *concepts* as the
> durable part.
>
> Code fences here follow the book's convention: an Alacer fence must
> compile; a Dioxus fence is `rust,ignore` with the reason on its first line
> (Dioxus is not a workspace dependency).

Dioxus and Alacer share a surprising amount of ancestry: `rsx!` as a
proc-macro DSL, `Copy` signal handles over generational arenas,
`subsecond` for hot patching. What differs is the runtime shape. Dioxus is a
virtual-DOM component framework that also targets the web and a server;
Alacer is a retained-mode native GUI framework whose one invalidation
currency is the `Change` mask.

## Mental model

| Dioxus desktop | Alacer |
| --- | --- |
| A component tree; each component re-runs when its hooks' dependencies change | A retained widget arena; views reconcile in place, widgets are not rebuilt |
| Hooks (`use_signal`, `use_memo`, `use_resource`, `use_effect`) with hooks-order rules | No hook system: signals are created and closed over explicitly; no order rules |
| `Signal<T>` (`Copy`) | `FluxRwSignal<T>` (`Copy`), from `pipeline.flux().signal(v)` |
| Virtual DOM diff decides what to patch | The per-node `Change` mask (`LAYOUT \| PAINT \| A11Y \| FOCUS \| STRUCTURE`) decides which passes run |
| Desktop host is a WebView around your RSX | Native window (winit) drawing through wgpu or softbuffer |
| `dioxus::launch(App)` | `AppBuilder::new(pipeline).window(WindowConfig…).run()` |

## Components and views

Dioxus components are functions with the `#[component]` attribute; Alacer
view functions are plain functions returning `ViewNode`.

Dioxus:

```rust,ignore
// ignore: `dioxus` is not a dependency of the Alacer workspace; this is the Dioxus side of the mapping.
use dioxus::prelude::*;

#[component]
fn Greeting(name: String) -> Element {
    rsx! {
        div { class: "card",
            h1 { "Hello, {name}" }
            button { onclick: move |_| {}, "Wave" }
        }
    }
}
```

Alacer:

```rust
use alacer::prelude::*;

fn greeting(name: String) -> ViewNode {
    rsx! {
        column { gap: 8.0,
            label { text: name }
            button { text: "Wave", on_click: || {} }
        }
    }
}
```

There is no `Element` type and no props builder: the function's arguments
*are* the props, and `ViewNode` is the tree the registry mounts. A view
function is cheap and re-runnable; reconciliation patches the mounted tree
(keyed LIS for lists) instead of rebuilding it.

## State: hooks become signals

Dioxus's hooks live in the component's scope and are re-created in order on
every run. Alacer creates signals once, hands out `Copy` handles, and
writes them from handlers.

Dioxus:

```rust,ignore
// ignore: `dioxus` is not a dependency of the Alacer workspace; this is the Dioxus side of the mapping.
use dioxus::prelude::*;

#[component]
fn Counter() -> Element {
    let mut count = use_signal(|| 0);
    rsx! {
        button { onclick: move |_| count += 1, "Clicked {count} times" }
    }
}
```

Alacer:

```rust
use alacer::prelude::*;
use reactive_graph::traits::{GetUntracked as _, Set as _};

fn counter_view(count: FluxRwSignal<i32>, binding: RenderBinding<String>) -> ViewNode {
    rsx! {
        column { gap: 8.0,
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

`Flux::batch_of` is the scheduling contract (ADR-6): N writes in one
interaction coalesce into one effect rerun and one frame. There is no
`use_effect` vocabulary to order; if you need a side effect, run it in the
handler or your executor and land its result in a signal.

## Props and events

| Dioxus | Alacer |
| --- | --- |
| `#[derive(Props)] struct …` + `#[component]` | plain function arguments, or your own struct passed by reference |
| `onclick: move \|event\| …` | `on_click: move \|\| …` — no event object; pointer detail is a custom `Widget::on_pointer_event` |
| `oninput: move \|event\| …` | `TextInput::on_changed(\|v: &str\| …)` |
| `class: "…"`, inline `style` | style properties (`gap`, `padding`, `grow`, `align`, colors) |
| `div { }` / `span { }` | `column { }` / `row { }` / `panel { }` |

## Async: resources and server functions

Dioxus's `use_resource` and `#[server]` are runtime features: the desktop and
web targets share the app, and the server function runs wherever the server
target runs. Alacer is a native desktop application only. It ships no server
runtime, no web target and no public spawn bridge yet (M272); you own the
executor and land its result in a signal on the UI thread.

Dioxus:

```rust,ignore
// ignore: `dioxus` is not a dependency of the Alacer workspace; this is the Dioxus side of the mapping.
#[server]
async fn load_todos() -> Result<Vec<Todo>, ServerFnError> {
    // runs on the server target
    todo!()
}
```

Alacer:

```rust
use alacer::prelude::*;
use reactive_graph::traits::Set as _;

fn land_loaded_todos(todos: FluxRwSignal<Vec<String>>, loaded: Vec<String>) {
    // Your executor fetched them; the UI thread only lands the result.
    Flux::batch_of(|| todos.set(loaded));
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
                .with_title("Dioxus port")
                .with_size((640.0, 480.0)),
        )
        .run();
}
```

`run_window` still exists but is a deprecated shim over exactly this builder.
Multi-window is pending (M213): the first `WindowConfig` opens, later ones
are held.

## Hot reload

Both ecosystems use `subsecond`, but the workflows differ:

- Dioxus: `dx serve` is a dev server and watcher that rebuilds and hot-patches.
  Alacer ships **no** `dx serve`-style watcher or dev server.
- Alacer: the `hot-reload` feature wraps the view generation in
  `subsecond::call`; a patch swaps the generation and fires the patch channel
  for one scoped re-render, keeping signal and widget state
  (`docs/production/hot-reload.md`). The `dx serve --hotpatch` path is an
  external tool this repository does not ship, wrap or test.

## What does not map

- **Web and server targets, SSR and hydration.** Dioxus can compile one app to
  desktop, web and a server; Alacer has one target, a native desktop window.
  No `dioxus-web`, no `ssr` feature, no hydration, no server functions.
- **The WebView desktop host.** Dioxus desktop hosts RSX in a webview;
  Alacer owns a winit window and records a scene journal, presented by wgpu
  or softbuffer. Web CSS and browser accessibility semantics do not carry
  over; Alacer styles are its own property set.
- **The hook system.** No `use_signal`/`use_memo`/`use_resource`/
  `use_context` in the shipped surface, and therefore no hooks-order rules
  or hook panics. Signals and context are ordinary values you pass.
- **Hot-reload workflow.** No `dx serve`, asset pipeline, or dev server; the
  patch channel plus `subsecond` is what ships.
- **Component re-render semantics.** A Dioxus component re-runs; an Alacer
  view function produces a `ViewNode` that reconciles. There is no
  component-level memoization boundary to tune.
- **The asset macro and router.** `asset!` and the Dioxus router have no
  Alacer counterpart; use your own paths and view switching.
- **Accessibility model.** On the web target Dioxus emits ordinary DOM/ARIA;
  Alacer requires `Widget::role()` and `Widget::label()` and builds an
  AccessKit tree from them, with a11y queries as the test API.

## Testing

Dioxus desktop tests typically mount components and assert on rendered output.
Alacer's `TestHarness` runs the real pipeline headlessly (software raster, the
a11y tree), so you query by role and name and press through the AccessKit
default action:

```rust
use alacer::testing::TestHarness;
use alacer::widgets::{BoxedWidget as _, Button, Column};
use alacer_core::Role;

fn main() {
    let mut harness = TestHarness::new(320.0, 240.0);
    let root = harness.mount(Column::new().gap(8.0).boxed());
    let _ = harness.add_child(root, Button::new("Wave").boxed());
    harness.tick();

    assert!(harness.query(Role::Button).named("Wave").exists());
    harness.press(Role::Button, "Wave");
}
```
