#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M180 exit criteria (§5, ADR-0181): the main-thread contract is stated,
//! asserted where it can be checked cheaply, and the one boundary that
//! crosses threads behaves.
//!
//! Three facts are pinned:
//!
//! 1. the debug ownership check holds on the owning thread and refuses a
//!    worker thread (and is a no-op in release);
//! 2. the inspector's exception boundary carries frames from a worker into
//!    the main thread's drain with no loss and no reorder;
//! 3. `docs/production/threading.md`'s asserted-door table is exactly the
//!    set of doors the source asserts, so the document cannot drift from
//!    the code.

use alacer_core::inspect::{FrameSummary, InspectEvent, InspectObserver};
use alacer_core::passes::DegradationStep;
use alacer_core::threading::ThreadOwner;
use alacer_core::{Damage, NodeId, Size, TreeSnapshot};
use alacer_inspect::{CausalRecorder, RecorderHandle, WireEvent};
use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget, Button, Column};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The two owner-bearing source files the contract table covers.
const ASSERTING_SOURCES: [&str; 2] = [
    "crates/alacer-core/src/arena.rs",
    "crates/alacer-core/src/passes.rs",
];
/// The contract document.
const CONTRACT: &str = "docs/production/threading.md";

/// Every `assert_current("<door>")` literal in one source file.
fn asserted_doors(source: &str) -> BTreeSet<String> {
    const NEEDLE: &str = "assert_current(\"";
    source
        .match_indices(NEEDLE)
        .filter_map(|(at, _)| {
            let rest = &source[at + NEEDLE.len()..];
            let end = rest.find('"')?;
            Some(rest[..end].to_string())
        })
        .collect()
}

/// The door rows of the contract's asserted-door table: a table line whose
/// first cell is a backticked `Type::door` name.
fn documented_doors(doc: &str) -> BTreeSet<String> {
    doc.lines()
        .filter(|line| line.starts_with("| `"))
        .filter_map(|line| {
            let start = line.find('`')? + 1;
            let end = line[start..].find('`')? + start;
            let name = &line[start..end];
            name.contains("::").then(|| name.to_string())
        })
        .collect()
}

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

/// One frame summary carrying only its number.
fn frame(number: u64) -> FrameSummary {
    FrameSummary {
        number,
        layout_ran: false,
        paint_ran: false,
        a11y_ran: false,
        focus_changed: false,
        degradation_step: DegradationStep::None,
        damage: Damage::NONE,
        viewport: Size::new(320.0, 200.0),
        a11y_updated: 0,
        a11y_removed: 0,
        total_nanos: 0,
        passes: Vec::new(),
        dirty: Vec::new(),
        dirty_truncated: 0,
    }
}

/// The owner answers its own thread, and a worker reaching the same door is
/// refused in debug builds (in release the check is compiled out).
#[test]
fn the_ownership_check_holds_on_its_thread_and_refuses_a_worker() {
    let owner = ThreadOwner::new();
    owner.assert_current("ThreadOwner::assert_current");

    let outcome = std::thread::spawn(move || {
        std::panic::catch_unwind(move || owner.assert_current("Arena::set_root"))
    })
    .join()
    .expect("the worker only catches the panic");

    if cfg!(debug_assertions) {
        let payload = outcome.expect_err("a worker thread reaching a main-thread door panics");
        let message = payload.downcast_ref::<String>().map_or("", String::as_str);
        assert!(
            message.contains("Arena::set_root"),
            "the panic names the door: {message}"
        );
        assert!(
            message.contains("main-thread-only"),
            "the panic names the contract: {message}"
        );
    } else {
        assert!(outcome.is_ok(), "the release check is a no-op");
    }
}

/// The owning thread runs the checked doors without tripping them: a real
/// harness mount, child add, tick, and key dispatch.
#[test]
fn the_owning_thread_passes_the_checked_doors() {
    let mut harness = TestHarness::new(320.0, 200.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(root, Button::new("Save").boxed());
    let report = harness.tick();
    assert!(!report.passes.is_empty(), "the tick ran its ledger");
    let _ = harness.press_key(alacer_core::events::Key::Tab);
    let _ = harness.tick();
}

/// The inspector exception boundary: a worker observes a numbered frame
/// sequence through the recorder's mutex, the main thread drains it, and
/// every frame arrives exactly once in the order the worker sent it.
#[test]
fn the_inspector_boundary_carries_worker_frames_without_loss_or_reorder() {
    const FRAMES: u64 = 64;
    let recorder = CausalRecorder::new("m180");
    let mut handle = recorder.clone_handle();
    let worker = std::thread::spawn(move || {
        for number in 0..FRAMES {
            // The documented exception: observing is not main-thread-only.
            handle.observe(InspectEvent::Frame(frame(number)));
        }
    });
    worker
        .join()
        .expect("the worker observes without panicking");

    assert_eq!(
        recorder.frames_seen(),
        FRAMES,
        "every observed frame counted once"
    );
    let drained: Vec<u64> = recorder
        .take_broadcast()
        .iter()
        .filter_map(|event| match event {
            WireEvent::Frame { number, .. } => Some(*number),
            _ => None,
        })
        .collect();
    assert_eq!(
        drained,
        (0..FRAMES).collect::<Vec<_>>(),
        "the drain sees every frame once, in push order"
    );
    let ringed: Vec<u64> = recorder.frames().iter().map(|f| f.summary.number).collect();
    assert_eq!(
        ringed,
        (0..FRAMES).collect::<Vec<_>>(),
        "the frame ring agrees with the broadcast"
    );
}

/// The types that cross threads are `Send + Sync`; the owner types are not,
/// which the compiler enforces (`!Send` cannot be asserted positively here).
#[test]
fn the_crossing_types_are_send_and_sync() {
    assert_send::<CausalRecorder>();
    assert_sync::<CausalRecorder>();
    assert_send::<RecorderHandle>();
    assert_sync::<RecorderHandle>();
    assert_send::<ThreadOwner>();
    assert_sync::<ThreadOwner>();
    assert_send::<NodeId>();
    assert_sync::<NodeId>();
    assert_send::<WireEvent>();
    assert_sync::<WireEvent>();
    assert_send::<TreeSnapshot>();
    assert_sync::<TreeSnapshot>();
}

/// The contract document's table and the source cannot drift apart: every
/// documented door is asserted, and every asserted door is documented.
#[test]
fn the_contract_table_matches_the_asserted_doors() {
    let documented = documented_doors(&read(CONTRACT));
    assert!(
        !documented.is_empty(),
        "{CONTRACT} carries the asserted-door table"
    );
    let asserted: BTreeSet<String> = ASSERTING_SOURCES
        .iter()
        .flat_map(|source| asserted_doors(&read(source)))
        .collect();

    let undocumented: Vec<&String> = asserted.difference(&documented).collect();
    let unasserted: Vec<&String> = documented.difference(&asserted).collect();
    assert!(
        undocumented.is_empty(),
        "asserted but not in {CONTRACT}: {undocumented:?}"
    );
    assert!(
        unasserted.is_empty(),
        "documented but not asserted: {unasserted:?}"
    );
}
