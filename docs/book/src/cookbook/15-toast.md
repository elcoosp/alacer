# A toast

**Problem:** an action succeeds (or fails), and the app wants a transient message
that announces itself, ages out, and leaves the tree.

**Solution:** a toast is a lifecycle, not a label. `ToastHost` owns the region,
its handle shows a `Toast` with a duration, and the timeline ages it out. The
region announces it once with a politeness the severity decides: an error
interrupts, everything else waits.

```rust
use alacer::widgets::{Toast, ToastHost};

let host = ToastHost::new();
let toasts = host.handle();

let saved = toasts.show(Toast::success("Saved"));
assert!(toasts.contains(saved.id));
assert_eq!(toasts.latest_text().as_deref(), Some("Saved"));

// The same fact again is deduplicated: one toast, an empty mask.
let duplicate = toasts.show(Toast::success("Saved"));
assert_eq!(duplicate.id, saved.id);
assert!(duplicate.change.is_empty());
assert_eq!(toasts.len(), 1);

println!("toast: {}", toasts.latest_text().unwrap_or_default());
// => toast: Saved
```

**Gotchas**

- `show` answers the mask the app must request on the region. A widget never
  touches the pipeline; you request the change.
- Deduplication is by content: showing the same toast twice keeps one and
  returns an empty mask (the idle frame).
- The duration is driven by the timeline, so a headless test advances a
  `ManualClock` instead of sleeping.
- An error is assertive on purpose. Do not raise every message to that
  politeness; it interrupts a screen reader mid-sentence.

**See also:** [`crates/alacer-widgets/src/toast.rs`](../../../../crates/alacer-widgets/src/toast.rs)
is the host and the toast, and
[`crates/alacer/examples/toast.rs`](../../../../crates/alacer/examples/toast.rs)
drives the lifecycle with a manual clock.
