# Hot reload

Alacer's hot reload is **cargo-first**: you run the `hot_reload` example with
the `hot-reload` feature, edit the view function, and watch the patch
re-render the window without losing application state. A `dx serve`-style
file watcher and dev server is **not shipped**: this repository has none. The
dioxus CLI's `dx serve --hotpatch` is an external tool that understands
`subsecond` binaries; this project does not ship, wrap or test it. If you
have it installed you may point it at a binary built here, but that path is
unsupported and unverified by this repository. The supported workflow is the
one below, and it is what CI exercises.

## What a patch is

`subsecond` patches a running binary by rewriting jump-table entries: the
caller keeps its address, and the callee's code is replaced. Alacer wraps
exactly one thing in `subsecond::call` — the **view generation** (see
`crates/alacer/src/hot.rs`). Everything else in the process is ordinary
code that the patch never replaces.

Three integration points make that safe:

1. **State lives outside the patched code.** Signals live in the flux's
   reactive owner, dynamic values in `RenderBinding` slots, and retained
   widget state in the arena. The view function is the only thing a patch
   replaces.
2. **The generation is wrapped in `subsecond::call`**, the detour point a
   jump-table patch swaps. Without a patch loaded this is subsecond's
   documented degenerate mode: a direct call.
3. **A patch re-renders scoped, once.** The patch handler fires the
   `PatchChannel`; the loop answers with exactly one `HotView::regenerate`.
   The reconciler patches in place and queues masks, so the next tick is one
   layout+paint cycle.

## The local workflow

Build and run the example from the repository root:

```sh
cargo run -p alacer --features hot-reload --example hot_reload
```

The window opens with a counter, an **Increment** button and a **Simulate
patch** button. Then:

1. Click **Increment** a few times.
2. Edit a view function in `crates/alacer/examples/hot_reload.rs` (for
   example the patched generation's label text).
3. Click **Simulate patch** (or apply a real binary patch with a
   subsecond-aware patcher).
4. Watch the layout change in place. The counter keeps its value.

The "simulate patch" control swaps the generation closure and fires the
patch channel directly: it takes the same path a real binary patch takes
(swap the generation, fire the channel, one scoped regenerate) without
needing a patcher. The headless proof of the same contract runs without a
window:

```sh
cargo run -p alacer --features hot-reload --example hot_reload -- --headless
```

The framework's half of the contract is pinned by the hot-patch suite:

```sh
cargo test -p alacer --features hot-reload --test hot_reload_subsecond
```

```sh
cargo test -p alacer --features hot-reload --test hot_patch_ci_simulation
```

`hot_patch_ci_simulation` is the binary-patch simulation: it consumes a
before-binary and an after-binary through `ALACER_HOT_PATCH_BEFORE_BIN` and
`ALACER_HOT_PATCH_AFTER_BIN`, and asserts the patch was detected and state
was preserved. The CI hot-patch job builds both binaries from the example
(the second after a source edit), then runs it.

## The template

`template/` is a cargo-generate template prewired for hot reload. It is a
single-binary app that depends on the local checkout by **path** (the
`alacer_path` template variable points at the checkout root, default `..`)
with the `hot-reload` feature already enabled, plus `alacer-view` (what
`rsx!` expands to) and `reactive_graph` (the signal traits the view uses).
Generate it from the repository root so the default path resolves:

```sh
cargo generate --path template --name my-hot-app
```

To generate elsewhere, pass the checkout's path explicitly:

```sh
cargo generate --path template --name my-hot-app --destination /tmp --define alacer_path=/path/to/the/alacer/checkout
```

Inside the generated app, run it with `cargo run`; the hot-reload feature is
already on. Edit the view function and use the app's patch control exactly
as with the example.

## What survives a patch

Because only the view function is replaced:

- **Signal values** (the flux's reactive state) survive.
- **Bound values** in `RenderBinding` slots survive, and their bindings keep
  driving the same widgets.
- **Retained widget state in the arena** survives: the state a widget owns
  (text contents, selection, scroll position, focus) is keyed by node
  identity, not by the closure that built it.

## What does not survive

- **Locals and captured values in the old view closure.** They belong to the
  replaced code. Keep durable state in signals or bindings, never in a local
  the next generation cannot see.
- **Structural identity changes.** The reconciler matches keyed children; an
  unkeyed node that changes shape can be removed and recreated, which drops
  its retained state. Key the rows you want to survive.
- **Changes outside the view function.** Editing `main`, the signal types,
  the data model, a dependency or a non-view helper needs a rebuild and a
  restart; a patch replaces the wrapped generation only.
- **A changed state layout.** A patch that expects a new signal or a
  different type cannot conjure it in the running process.

## Troubleshooting

| Symptom | Likely cause | Fix |
| --- | --- | --- |
| The window never opens under `cargo run` | No display, or GPU unavailable (VM/CI) | Set `ALACER_SOFTWARE=1` to force the softbuffer backend |
| The patch button does nothing | The patch handler was not registered, or the channel was not wired to the app | Call `alacer::hot::register_patch_handler` and pass the channel with `with_patch_channel` |
| A real patch is never detected | The binary was built without the `hot-reload` feature | Rebuild with `--features hot-reload`; the wiring is feature-gated |
| The UI does not change after an edit | The edit is outside the wrapped view generation | Move the change into the view function, or restart for changes elsewhere |
| The counter or a field resets after a patch | The patched tree changed an unkeyed node's identity | Add stable `key`s to the children that must survive |
| `hot_patch_ci_simulation` fails on a missing binary | The before/after binaries were not built or the env vars are unset | Build both with `--features hot-reload` and set `ALACER_HOT_PATCH_BEFORE_BIN` / `ALACER_HOT_PATCH_AFTER_BIN` |
| A patch loads but the process crashes | The patch changed state layout, types or non-view code | Restart with a full rebuild; patches replace the view generation only |
