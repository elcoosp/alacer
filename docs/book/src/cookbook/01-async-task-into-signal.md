# Async task into a signal

**Problem:** a fetch (network, disk, an expensive computation) finishes
later, and the UI must show the result without a second update path.

**Solution:** spawn the future on the app's executor and let
`Flux::spawn_local_into_signal` land its value in a signal inside one flux
batch. A view bound to that signal re-renders exactly once, like any other
write.

```rust
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::Context;

use alacer::core::flux::Flux;
use alacer::core::task::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};
use reactive_graph::traits::GetUntracked as _;

/// A manual executor: spawned tasks queue on this thread and run only when
/// the app polls them, so the recipe has no runtime and no wall clock.
#[derive(Clone, Copy, Default)]
struct Manual;

thread_local! {
    static QUEUE: RefCell<Vec<Pin<Box<dyn Future<Output = ()>>>>> =
        const { RefCell::new(Vec::new()) };
}

impl CustomExecutor for Manual {
    fn spawn(&self, future: PinnedFuture<()>) {
        QUEUE.with(|queue| queue.borrow_mut().push(future));
    }
    fn spawn_local(&self, future: PinnedLocalFuture<()>) {
        QUEUE.with(|queue| queue.borrow_mut().push(future));
    }
    fn poll_local(&self) {
        let tasks = QUEUE.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
        let mut cx = Context::from_waker(std::task::Waker::noop());
        let mut pending = Vec::new();
        for mut task in tasks {
            if task.as_mut().poll(&mut cx).is_pending() {
                pending.push(task);
            }
        }
        QUEUE.with(|queue| queue.borrow_mut().extend(pending));
    }
}

let _ = Executor::init_custom_executor(Manual);

let flux = Flux::new();
let rows = flux.spawn_local_into_signal(async { vec!["alpha", "beta"] });
Executor::poll_local();

let landed = rows.try_get_untracked().unwrap_or_default();
println!("rows: {}", landed.map_or(0, |rows| rows.len()));
// => rows: 2
```

**Gotchas**

- Install the executor once, before the first spawn. `spawn` and
  `spawn_local` are no-ops in release and panic in debug without one.
- `spawn_into_signal` requires a `Send` future (it may run on a worker
  thread); `spawn_local_into_signal` does not, but its future must run where
  the local executor is polled, which is the UI thread.
- The signal is `Option<T>`: `None` means "not landed yet", never an empty
  result. Render the two states explicitly.
- Do not hold a widget reference in the future. Land a value in a signal and
  let the binding do the rest.

**See also:** [`crates/alacer/examples/async_fetch.rs`](../../../../crates/alacer/examples/async_fetch.rs)
drives exactly this shape into a label, and
[`crates/alacer/src/task.rs`](../../../../crates/alacer/src/task.rs) is the
bridge's public surface (`spawn`, `spawn_local`, the two signal helpers).
