# From egui

egui is immediate mode: you rebuild the UI every frame and it keeps a
`Memory` map behind your back. Alacer is retained mode: widgets live in an
arena, and state lives in `reactive_graph` signals you own explicitly.

The mapping that matters most:

| egui | Alacer |
| --- | --- |
| `ui.add(Button::new("Save"))` | a `Button` widget in the retained tree |
| `ctx.memory(...)` / widget state maps | your own signal, or the widget's own field |
| `Ui::label` | `Label`, `Label::bound` for reactive text |
| `egui::Context` repaint request | `Change` masks queued by the write |
| `Id` + `IdTypeMap` | id-path prefix hash (one identity, four consumers) |
| `ScrollArea` | `List` (translation-only scrolling) |

The long-form guide with per-`Memory`-ism notes is
[`docs/migration/from-egui.md`](https://github.com/elcoosp/alacer/blob/main/docs/migration/from-egui.md).
Two habits transfer well: keep state out of the view, and let a write drive
the frame. Two do not: there is no per-frame rebuild to lean on, and no
hidden memory map to stash things in.

Start with [your first app](../getting-started/first-app.md) and then read
[the invalidation currency](../concepts/invalidation-currency.md).
