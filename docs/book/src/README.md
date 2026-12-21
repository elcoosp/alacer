# The Alacer Book

Alacer is a retained-mode Rust GUI framework where reactivity, layout,
paint, and accessibility consume **one shared invalidation currency**: the
per-node `Change` masks. Widgets live in a retained arena; every write
queues masks that the layout, paint, and AccessKit passes consume
independently. A click repaints one label, not a window.

This book is the user-facing guide. It is deliberately not the
specification:

- **The book teaches.** It walks you from a first window through the
  concepts, the widget vocabulary, accessibility, performance, testing, and
  the inspector, then builds three small apps with you.
- **The specification argues.** [`docs/architecture.md`](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md)
  is the design document: every decision with its evidence, its alternatives,
  and its kill-switch. Where this book mentions a design fact, it links the
  architecture section that argues it instead of copying the argument here.

## How to read it

1. [Installation](getting-started/installation.md) and
   [Your first app](getting-started/first-app.md) get a window on screen.
2. The [concepts](concepts/invalidation-currency.md) chapters explain the
   machinery in the order a frame runs through it.
3. [Accessibility](accessibility.md), [Performance](performance.md),
   [Testing](testing.md), and [The inspector](inspector.md) cover the
   cross-cutting contracts.
4. The [tutorials](tutorials/counter.md) build a counter, a todo list, and a
   dashboard.
5. [Migrating](migration/from-egui.md) helps if you are coming from egui or
   iced, and the [reference](reference/spec.md) keeps the spec, the glossary,
   and the examples gallery one click away.

> [!TIP]
> Every tutorial's code is also a real example in the repository. Run any of
> them with `cargo run -p alacer --example <name>`, and set
> `ALACER_SOFTWARE=1` when there is no GPU driver.
