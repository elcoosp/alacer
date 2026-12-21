# Examples gallery

Every example runs the real pipeline: `wgpu` (or `softbuffer` with
`ALACER_SOFTWARE=1`), the ten-pass contract, the scene journal, and
AccessKit. Headless CI builds every one and tests the same code paths through
the software backend.

The complete catalog with a contract note per example is
[`docs/examples.md`](https://github.com/elcoosp/alacer/blob/main/docs/examples.md).
A short tour:

| Example | Shows |
| --- | --- |
| [`counter`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/counter.rs) | the M0 canon: one signal, one bound label, one button |
| [`counter_view`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/counter_view.rs) | the same counter in `rsx!` |
| [`gallery`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/gallery.rs) | the whole widget vocabulary in one window |
| [`todo`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/todo.rs) | the todo canon: keyed rows, filters, a11y state |
| [`data_table`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/data_table.rs) | a navigable, sortable AccessKit table |
| [`dashboard`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/dashboard.rs) | the launch demo: compose animation, filter, theme, headless beat |
| [`text_input`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/text_input.rs) | the editing contract: selection, words, clipboard, undo |
| [`inspector_demo`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/inspector_demo.rs) | counter + the Causality inspector |
| [`animation`](https://github.com/elcoosp/alacer/blob/main/crates/alacer/examples/animation.rs) | the timeline over the clock and invalidation seams |

Run any of them:

```sh
cargo run -p alacer --example gallery
ALACER_SOFTWARE=1 cargo run -p alacer --example counter
```

The three tutorials in this book are built from the `counter`, `todo`, and
`dashboard` examples.
