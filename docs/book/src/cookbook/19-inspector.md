# The inspector

**Problem:** a frame does work you did not expect: a node repaints, an edge
fires, a signal changes, and you want to see who caused it.

**Solution:** the Causality inspector observes the same pipeline the app runs
and streams bounded records. In-process, install a `CausalRecorder` (the wire
half) or a `TrailLog` (the in-process half), or both through a `Tee` in the one
observer slot, then turn causal capture on.

```rust
use alacer::core::inspect::Tee;
use alacer::core::trail::TrailLog;
use alacer::inspect::CausalRecorder;
use alacer::testing::TestHarness;
use alacer::widgets::{BoxedWidget as _, Label};

let mut harness = TestHarness::new(240.0, 120.0);
harness.mount(Label::new("hello").boxed());
harness.settle();

let recorder = CausalRecorder::new("recipe");
let trail = TrailLog::new();
harness.pipeline_mut().set_observer(Box::new(Tee::new(
    Box::new(recorder.clone_handle()),
    Box::new(trail.clone()),
)));
harness.pipeline_mut().flux().set_causal_capture(true);
harness.tick();

let facts = trail.drain();
println!("inspector facts: {}", facts.len());
```

**Gotchas**

- Overhead is opt-in: without an observer nothing records, and every buffer is
  bounded.
- One observer slot. Use `Tee` to fan the stream out instead of installing a
  second observer.
- Causal capture is what records *who wrote this signal*, with the origin tag
  the writer declared. Without it you see frames, not causes.
- The WS server is for a browser client; the trail is for a test. Both read
  the same records.
- Records carry ids and names, never colors or secrets.

**See also:** [the Causality inspector](../inspector.md) is the guide, and
[`crates/alacer/examples/inspector_demo.rs`](../../../../crates/alacer/examples/inspector_demo.rs)
opens the WS server with the embedded client.
