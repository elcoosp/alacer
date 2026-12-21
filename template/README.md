# {{project-name}}

A minimal Alacer app with hot reload prewired.

Generated from `template/` in the Alacer repository. The dependency is the
local checkout by path (`alacer_path`, the checkout root, default `..`), and
the `hot-reload` feature is already enabled.

## Run

```sh
cargo run
```

Click **Increment**, edit a view function in `src/main.rs`, then click
**Simulate patch**. The layout swaps in place and the counter keeps its
value: state lives in the flux, and only the view generation is replaced.

## What to edit

`view` is the generation a patch swaps. Its two arms are the shipped and the
patched layout. Keep durable state in signals or `RenderBinding`s; a local in
the closure does not survive the patch.

## Real binary patches

The `hot-reload` feature wraps the generation in `subsecond::call`, so a
subsecond-aware patcher can patch the running binary. This template does not
ship a watcher or dev server: the patch control simulates the swap, and the
workflow document (`docs/production/hot-reload.md` in the Alacer repository)
covers the supported cargo workflow.
