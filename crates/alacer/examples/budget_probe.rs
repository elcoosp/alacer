//! The budget probe (M165, G23): a headless production-pipeline app that
//! reports its startup-to-first-frame time and then idles, so an external
//! sampler can read its resident set size.
//!
//! Run with `cargo run --release -p alacer --example budget_probe`. The
//! probe mounts a counter-shaped UI on the headless harness (the real pass
//! pipeline with the software raster, A4), settles it, prints
//! `startup_ms=<n>` (in-process: `main` entry → first idle frame), then
//! `pid=<n>` and `ready`, and idles for `ALACER_BUDGET_IDLE_MS` (default
//! 15 s) so `ps -o rss= -p <pid>` can sample the steady state.
//!
//! The numbers this probe prints are this host's, measured with the
//! software raster and no window: they are evidence for the M165 ledger,
//! never the declared benchmark rig's numbers (`benchmarks/rig.json`).

use std::time::Instant;

use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget as _, Button, Column, Label};

/// How long the probe idles by default once ready, in milliseconds.
const DEFAULT_IDLE_MS: u64 = 15_000;

fn main() {
    let started = Instant::now();

    // The counter-shaped app the cold-build budget also names: a column,
    // a label and a button, mounted once and settled.
    let mut harness = TestHarness::new(800.0, 600.0);
    let root = harness.mount(Column::new().gap(12.0).padding(16.0).boxed());
    let _title = harness.add_child(root, Label::new("The budget probe").boxed());
    let _action = harness.add_child(root, Button::new("Increment").boxed());
    harness.settle();

    let startup_ms = started.elapsed().as_secs_f64() * 1_000.0;
    println!("startup_ms={startup_ms:.3}");
    println!("pid={}", std::process::id());
    println!("ready");

    let idle_ms = std::env::var("ALACER_BUDGET_IDLE_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_IDLE_MS);
    std::thread::sleep(std::time::Duration::from_millis(idle_ms));
}
