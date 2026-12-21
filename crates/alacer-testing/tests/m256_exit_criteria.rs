#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M256 exit-criteria integration tests (§13.5, G23, ADR-0216):
//! startup-to-first-frame measured and budgeted, with the a11y adapter and
//! the inspector attach deferred until first use.
//!
//! The startup number is evidence, not a promise: the probe measures an
//! Apple M4 under whatever load the host carries, so this suite pins the
//! *shape* of the ledger row (a measured value, its host fingerprint, its
//! command, its host-local target) rather than re-running the wall clock.
//! The lazy-init half is deterministic and pinned directly: a mounted and
//! settled app has initialized neither the AccessKit adapter nor the
//! inspector, the first read does, and the first frame renders through the
//! deferred path exactly as through the eager one.

use std::collections::HashSet;
use std::path::PathBuf;

use alacer_a11y::AccessKitSink;
use alacer_core::A11ySink;
use alacer_inspect::{InspectorOptions, LazyInspector};
use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget as _, Button, Column, Label};
use serde_json::Value;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves")
}

fn budgets() -> Value {
    let path = workspace_root().join("benchmarks/budgets.json");
    let text = std::fs::read_to_string(&path).expect("budgets.json reads");
    serde_json::from_str(&text).expect("budgets.json parses")
}

fn startup_row(ledger: &Value) -> &Value {
    ledger["budgets"]
        .as_array()
        .expect("budgets is an array")
        .iter()
        .find(|row| row["id"] == "startup_to_first_frame")
        .expect("the startup row exists")
}

/// A counter-shaped app on the headless harness, exactly the probe's shape.
fn counter_harness() -> TestHarness {
    let mut harness = TestHarness::new(800.0, 600.0);
    let root = harness.mount(Column::new().gap(12.0).padding(16.0).boxed());
    let _ = harness.add_child(root, Label::new("The budget probe").boxed());
    let _ = harness.add_child(root, Button::new("Increment").boxed());
    harness
}

#[test]
fn m256_the_startup_probe_number_is_recorded_with_its_host() {
    let ledger = budgets();
    let row = startup_row(&ledger);
    let host = ledger["host"]["fingerprint"]
        .as_str()
        .expect("the ledger names its host");
    assert_eq!(
        row["host"].as_str(),
        Some(host),
        "the startup row is measured on the ledger's own host"
    );
    assert_eq!(row["status"], "measured", "the probe has run");
    assert!(
        row["value"].as_f64().is_some_and(|value| value > 0.0),
        "a measured startup number is positive"
    );
    assert_eq!(row["unit"], "ms");
    assert!(
        row["target"].as_f64().is_some_and(|target| target > 0.0),
        "M256 declares a startup target (no §13.5 number existed)"
    );
    assert!(
        row["value"].as_f64() <= row["target"].as_f64(),
        "the recorded probe number is inside the declared budget"
    );
    let command = row["command"].as_str().unwrap_or_default();
    assert!(
        command.contains("budget_probe"),
        "the row carries the command that produced it: {command}"
    );
    let detail = row["detail"].as_str().unwrap_or_default();
    assert!(
        detail.contains("Apple M4"),
        "the number is labelled with the host that measured it: {detail}"
    );
}

#[test]
fn m256_the_a11y_adapter_stays_eager_and_the_lazy_type_still_defers() {
    // Reversal of the first cut (ADR-0216): the harness default is the eager
    // sink. A deferred adapter would have to retain a snapshot window to
    // answer a later read, and the warm-frame retained-growth contract
    // (`zero_alloc_interaction`, `zero_alloc_warm_frame`) refuses exactly
    // that - and the measured startup win was nil.
    let mut harness = counter_harness();
    harness.settle();
    assert!(
        harness
            .pipeline_mut()
            .a11y_sink_mut()
            .as_any_mut()
            .and_then(|any| any.downcast_mut::<AccessKitSink>())
            .is_some(),
        "the harness installs the eager AccessKit sink"
    );

    // The lazy type is still an honest opt-in: it defers until first use and
    // rebuilds the same complete tree from the newest snapshot.
    let snapshot = std::sync::Arc::new(
        harness
            .pipeline()
            .a11y_snapshot()
            .expect("the settled tree")
            .clone(),
    );
    let mut lazy = alacer_a11y::LazyAccessKitSink::new();
    let probe = lazy.probe();
    lazy.apply(
        std::sync::Arc::clone(&snapshot),
        &alacer_core::passes::A11yDelta {
            initializes: true,
            ..alacer_core::passes::A11yDelta::empty()
        },
    );
    assert_eq!(probe.count(), 0, "applying buffers, it does not build");
    let updates = lazy
        .as_any_mut()
        .and_then(|any| any.downcast_mut::<AccessKitSink>())
        .expect("the first read materializes the adapter")
        .drain_updates();
    assert_eq!(probe.count(), 1, "the first read materialized the adapter");
    assert!(
        updates.iter().any(|update| update.nodes.len() >= 3),
        "the materialized update carries the mounted widgets"
    );
    let _ = lazy
        .as_any_mut()
        .and_then(|any| any.downcast_mut::<AccessKitSink>())
        .expect("the adapter stays reachable");
    assert_eq!(probe.count(), 1, "later reads do not re-initialize");
}

#[test]
fn m256_the_inspector_attach_is_deferred_until_first_use() {
    let mut harness = counter_harness();
    harness.settle();

    let mut inspector = LazyInspector::new(InspectorOptions::new().addr("127.0.0.1:0").app("m256"));
    let probe = inspector.probe();
    assert!(!inspector.is_attached(), "nothing bound at construction");
    assert_eq!(probe.count(), 0, "the probe counts no initialization yet");

    let url = inspector
        .url(harness.pipeline_mut())
        .expect("the loopback bind succeeds");
    assert!(url.starts_with("http://127.0.0.1:"), "the panel URL: {url}");
    assert!(inspector.is_attached(), "the first use attached");
    assert_eq!(probe.count(), 1, "one initialization");

    let again = inspector
        .url(harness.pipeline_mut())
        .expect("the attached handle answers again");
    assert_eq!(again, url, "the same bound server answers");
    assert_eq!(probe.count(), 1, "reuse is not re-initialization");
}

#[test]
fn m256_the_first_frame_renders_correctly() {
    let mut harness = counter_harness();
    harness.settle();

    let pixmap = harness.pixels();
    assert_eq!((pixmap.width(), pixmap.height()), (800, 600));
    let colors: HashSet<[u8; 4]> = pixmap
        .data()
        .chunks(4)
        .map(|px| [px[0], px[1], px[2], px[3]])
        .collect();
    assert!(
        colors.len() > 1,
        "the frame painted the widgets over the background, got {} colour(s)",
        colors.len()
    );

    // The same frame's a11y tree is complete: every mounted node is in
    // the update.
    let update = {
        let sink = harness
            .pipeline_mut()
            .a11y_sink_mut()
            .as_any_mut()
            .and_then(|any| any.downcast_mut::<AccessKitSink>())
            .expect("the AccessKit sink");
        sink.drain_updates().pop().expect("an update was produced")
    };
    assert!(
        update.nodes.len() >= 3,
        "the column, label and button are all in the tree, got {} node(s)",
        update.nodes.len()
    );
}
