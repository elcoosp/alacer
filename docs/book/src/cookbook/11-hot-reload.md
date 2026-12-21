# Hot reload

**Problem:** while iterating on a view, restarting the app loses the state you
were testing.

**Solution:** the view *generation* is the only thing a patch replaces. State
lives outside it (signals in the flux, retained widget state in the arena), so
`mount_hot` can re-run the generation and the reconciler patches in place.
`register_patch_handler` turns a binary patch into one channel wake, and the
loop answers with exactly one scoped regenerate.

```rust
use alacer::hot::{mount_hot, register_patch_handler};
use alacer::platform::PatchChannel;
use alacer::prelude::*;

let mut pipeline = alacer::pipeline_default();
let channel = PatchChannel::new();
register_patch_handler(&channel);

let mut generation = 0_u32;
let _view = mount_hot(&mut pipeline, move || {
    generation += 1;
    rsx! {
        column { padding: 16.0,
            label { text: format!("generation {generation}") }
        }
    }
});

println!("patch channel wired");
// => patch channel wired
```

**Gotchas**

- Keep app state out of the closure. A signal or a `RenderBinding` survives a
  patch; a local captured by value is recreated.
- A patch is a scoped re-render, not a restart: one reconcile, then one
  layout + paint.
- The `hot-reload` feature wraps the generation in `subsecond::call`. Without
  it the wrapper is the documented degenerate direct call, so the same code
  runs.
- This repository ships no file watcher or dev server. The supported local
  workflow is running the example and using its patch control; `dx serve`
  is an external, unverified tool.

**See also:** [`crates/alacer/src/hot.rs`](../../../../crates/alacer/src/hot.rs)
is the runtime, [`crates/alacer/examples/hot_reload.rs`](../../../../crates/alacer/examples/hot_reload.rs)
is the runnable demo, and [the hot-reload guide](../../../../docs/production/hot-reload.md)
is the long form.
