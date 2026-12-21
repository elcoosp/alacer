#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M298 exit criteria (ADR-0251): the sysmon example app driven headlessly.
//!
//! The suite mounts the same app module the example assembles behind its
//! window, through the real pipeline (A4):
//!
//! - the synthetic source is deterministic by seed (same stream twice, a
//!   different stream for another seed);
//! - the chart consumes samples: advancing rolls the history and the
//!   Canvas paints non-empty pixels;
//! - the virtualized table mounts a bounded window for 10,000 processes,
//!   never a row per process;
//! - the tray menu model builds, validates and maps its ids to actions;
//! - pausing stops the repaint: the advance is the honest no-op and the
//!   next frame is idle.

#[path = "../../alacer/examples/sysmon/app.rs"]
mod sysmon;

use alacer_core::widget::Role;
use alacer_testing::TestHarness;
use sysmon::{ProcessSource as _, SEED, SyntheticSource, TrayAction};

/// A harness with the app mounted over `rows` synthetic processes.
fn mounted(rows: usize) -> (TestHarness, sysmon::Sysmon) {
    let mut harness = TestHarness::new(640.0, 620.0);
    let app = sysmon::Sysmon::mount(
        harness.pipeline_mut(),
        Box::new(SyntheticSource::with_rows(SEED, rows)),
        None,
    );
    (harness, app)
}

/// Runs one advanced tick through the hook and settles the frame.
fn beat(harness: &mut TestHarness, app: &mut sysmon::Sysmon) {
    assert!(app.advance(), "a running tick advances");
    app.sync(harness.pipeline_mut());
    harness.settle();
}

#[test]
fn m298_synthetic_data_is_deterministic_by_seed() {
    let mut first = SyntheticSource::with_rows(7, 32);
    let mut second = SyntheticSource::with_rows(7, 32);
    for tick in 0..8 {
        assert_eq!(
            first.snapshot(),
            second.snapshot(),
            "the same seed replays the same stream at tick {tick}"
        );
    }
    let mut other = SyntheticSource::with_rows(8, 32);
    assert_ne!(
        first.snapshot(),
        other.snapshot(),
        "a different seed is a different stream"
    );
}

#[test]
fn m298_chart_consumes_samples_and_paints_pixels() {
    let (mut harness, mut app) = mounted(1_000);
    let before = app.model().lock().unwrap().cpu_history();
    beat(&mut harness, &mut app);
    let after = app.model().lock().unwrap().cpu_history();
    assert_ne!(before, after, "the tick rolled the history");

    for _ in 0..8 {
        beat(&mut harness, &mut app);
    }
    let report = harness.tick();
    let quads = report
        .scene
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, alacer_core::scene::Primitive::Quad(_)))
        .count();
    assert!(quads > 0, "the chart recorded quads");

    let pixmap = harness.pixels();
    let data = pixmap.data();
    assert!(!data.is_empty(), "the chart rendered a pixmap");
    let background = &data[0..4];
    assert!(
        data.chunks(4).any(|pixel| pixel != background),
        "the chart painted pixels other than the background"
    );
}

#[test]
fn m298_table_mounts_a_bounded_window_for_10k_processes() {
    let (mut harness, mut app) = mounted(10_000);
    beat(&mut harness, &mut app);

    let table = app.table();
    let window = table.window();
    assert!(window.len() < 100, "a window, not 10,000 rows");
    assert!(window.end() <= 10_000, "the window stays inside the set");
    assert_eq!(
        table.mounted(),
        window.indices().collect::<Vec<_>>(),
        "the mounted rows are exactly the window"
    );
    assert_eq!(
        harness.query(Role::TableRow).count(),
        window.len(),
        "one table row per mounted row, nothing else"
    );
    let live = harness.pipeline().arena().len();
    assert!(live < 200, "10,000 processes, {live} live nodes");

    // Scrolling mounts the next window: still bounded, still the window.
    table.scroll_by_rows(5_000);
    table.mount_window(harness.pipeline_mut().arena_mut(), app.table_node());
    harness.settle();
    let moved = table.window();
    assert!(moved.first() > 0, "the window slid");
    assert!(moved.len() < 100, "the window stayed bounded");
    assert!(moved.contains(5_000), "the scrolled-to row is mounted");
}

#[test]
fn m298_tray_menu_model_builds() {
    let menu = sysmon::tray_menu(false);
    assert_eq!(menu.len(), 4, "open, pause, separator, quit");
    assert_eq!(menu.ids().count(), 3, "three named items");
    assert!(menu.validate().is_ok(), "unique ids and non-empty labels");
    assert!(menu.find(sysmon::TRAY_PAUSE).is_some());
    assert!(menu.find(sysmon::TRAY_OPEN).is_some());
    assert!(menu.find(sysmon::TRAY_QUIT).is_some());
    assert_ne!(
        menu,
        sysmon::tray_menu(true),
        "the pause item says the state it is in"
    );

    let config = sysmon::tray_config(false);
    assert_eq!(config.icon().width(), 16);
    assert_eq!(config.icon().height(), 16);
    assert_eq!(config.icon().rgba().len(), 16 * 16 * 4);
    assert_eq!(config.tooltip_text(), Some("Alacer sysmon"));
    assert_eq!(config.title_text(), Some("sysmon"));

    assert_eq!(
        sysmon::tray_action(sysmon::TRAY_PAUSE),
        Some(TrayAction::TogglePause)
    );
    assert_eq!(
        sysmon::tray_action(sysmon::TRAY_QUIT),
        Some(TrayAction::Quit)
    );
    assert_eq!(
        sysmon::tray_action(sysmon::TRAY_OPEN),
        Some(TrayAction::Open)
    );
}

#[test]
fn m298_pausing_stops_the_repaint() {
    let (mut harness, mut app) = mounted(1_000);
    beat(&mut harness, &mut app);
    assert!(harness.tick().is_idle(), "the app settled to idle");

    assert!(app.set_paused(true), "the flag moved");
    let frame = app.model().lock().unwrap().frame();
    assert!(!app.advance(), "a paused tick is the honest no-op");
    app.sync(harness.pipeline_mut());
    assert!(harness.tick().is_idle(), "paused: no repaint queued");
    assert_eq!(
        app.model().lock().unwrap().frame(),
        frame,
        "paused: the model did not advance"
    );

    assert!(app.set_paused(false), "the flag moved back");
    assert!(app.advance(), "resumed: the tick advances");
    app.sync(harness.pipeline_mut());
    assert!(harness.tick().paint_ran, "resumed: the chart repaints");
    harness.settle();
}
