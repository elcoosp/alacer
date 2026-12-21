#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The frame journal as a Chrome Trace (M262, ADR-0190): run a short app
//! headlessly, record a few frames, and write the JSON `chrome://tracing`
//! and Perfetto read.
//!
//! The pipeline emits a span per phase on the `alacer::pass` and
//! `alacer::frame` targets (the ten passes, the frame, the input drain,
//! the a11y sink's emit); the inspector's recorder keeps the frame ledger
//! those spans price. This demo installs the recorder, drives a queued
//! pointer event and one AT press, and exports the recorded journal with
//! [`alacer::inspect::chrome_trace`]:
//!
//! ```sh
//! cargo run -p alacer --example frame_trace
//! # open frame_trace.json in chrome://tracing or https://ui.perfetto.dev
//! ```
//!
//! The frames carry real wall times because the demo turns the pipeline's
//! timings on; with timings off the ledger's durations are honestly zero.

use alacer::core::events::PointerEvent;
use alacer::core::geom::Point;
use alacer::core::widget::Role;
use alacer::inspect::CausalRecorder;
use alacer::testing::TestHarness;
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};

fn main() {
    let mut harness = TestHarness::new(360.0, 200.0);
    let root = harness.mount(Column::new().padding(12.0).gap(8.0).boxed());
    let _ = harness.add_child(root, Label::new("The frame journal as a trace").boxed());
    let _ = harness.add_child(root, Button::new("Press").boxed());

    // The profile's ledger needs wall times; the recorder is the observer
    // the frame summaries stream into.
    harness.pipeline_mut().set_timings(true);
    let recorder = CausalRecorder::new("frame-trace");
    harness
        .pipeline_mut()
        .set_observer(Box::new(recorder.clone_handle()));

    // A few frames: the mount frame, a queued pointer event (the input
    // drain), and an AT press (the action pass).
    harness.settle();
    harness.queue_pointer(PointerEvent::Move {
        position: Point::new(20.0, 20.0),
    });
    harness.tick();
    harness.press(Role::Button, "Press");
    harness.tick();

    let frames = recorder.frames();
    let trace = alacer::inspect::chrome_trace(&frames);
    let json = trace.to_string();
    std::fs::write("frame_trace.json", &json).expect("the trace writes beside the example");
    println!(
        "wrote frame_trace.json: {} frames, {} bytes",
        frames.len(),
        json.len()
    );
    println!("open it in chrome://tracing or https://ui.perfetto.dev");
}
