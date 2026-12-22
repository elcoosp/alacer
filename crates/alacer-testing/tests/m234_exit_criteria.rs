#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M234 exit criteria (ADR-0244): Windows DPI awareness.
//!
//! - the `ScaleFactorChanged` handler carries the `WM_DPICHANGED` facts: it
//!   binds the `inner_size_writer`, honors the OS suggested rect by dropping
//!   it, applies the new factor to the window, and drives the resize path;
//! - the event loop keeps winit's DPI-aware default (per-monitor-v2 on
//!   Windows) and never opts out;
//! - the scale path holds at 1.0, 1.5 and 2.0: layout and a11y stay logical,
//!   the present extent is `viewport × scale`, and a physical pointer hits
//!   the same node;
//! - logical damage scales to covering physical damage at every factor;
//! - the record labels the live Windows leg UNVERIFIED with the exact ask.

use std::fs;
use std::path::{Path, PathBuf};

use alacer_core::Role;
use alacer_core::damage::{Damage, DamageBuilder};
use alacer_core::geom::{Point, Rect, ScaleFactor, Size};
use alacer_core::passes::{HitAnswer, PassPipeline};
use alacer_macro::rsx;
use alacer_testing::TestHarness;
use alacer_view::{ViewNode, ViewRoot};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The fixed small scene the snapshots share: the M1 hello frame, so the
/// 1.0 frame is the existing blessed PNG and 2.0 reuses M205's.
const VIEWPORT: (f32, f32) = (240.0, 320.0);

fn mount(view: &ViewNode, pipeline: &mut PassPipeline) -> ViewRoot {
    ViewRoot::mount(view, pipeline, alacer_widgets::default_registry())
}

fn hello_scene(harness: &mut TestHarness) {
    let view = rsx! { column { padding: 20.0, label { text: "Hello, Alacer" } } };
    let _root = mount(&view, harness.pipeline_mut());
}

fn landed(answer: &HitAnswer<'_>) -> Option<u64> {
    match answer {
        HitAnswer::Landed { node, .. } => Some(node.id),
        HitAnswer::Missed(_) => None,
    }
}

// ----------------------------------------------------------------------
// 1. The handler carries the WM_DPICHANGED suggested-rect logic.
// ----------------------------------------------------------------------

#[test]
fn the_scale_handler_honors_the_os_suggested_rect() {
    let source = read("crates/alacer-platform/src/lib.rs");
    let start = source
        .find("// A scale change is a resize")
        .expect("the ScaleFactorChanged arm is documented");
    let rest = &source[start..];
    let end = rest
        .find("WindowEvent::RedrawRequested")
        .expect("the redraw arm follows");
    let arm = &rest[..end];
    assert!(
        arm.contains("inner_size_writer"),
        "the handler binds the OS-provided size handle: {arm}"
    );
    assert!(
        arm.contains("drop(inner_size_writer)"),
        "the suggested rect is honored by dropping the handle (winit applies its default)"
    );
    assert!(
        arm.contains("WM_DPICHANGED"),
        "the arm names the Windows message it handles"
    );
    assert!(
        arm.contains("suggested"),
        "the arm documents that the suggested rect is honored"
    );
    assert!(
        arm.contains("stage_scale"),
        "the new factor is staged and applied at the frame boundary"
    );
    assert!(
        arm.contains("driver.resized("),
        "the resize path is driven so the frame is marked dirty (no lost damage)"
    );
    assert!(arm.contains("request_redraw"));
    assert!(
        source.contains("fn apply_pending_scale") && source.contains("self.set_scale(scale)"),
        "the staged factor is applied at the frame boundary"
    );
}

// ----------------------------------------------------------------------
// 2. Per-monitor-v2 is inherited, never opted out.
// ----------------------------------------------------------------------

#[test]
fn the_event_loop_keeps_winit_per_monitor_v2() {
    let source = read("crates/alacer-platform/src/lib.rs");
    assert!(
        source.contains("EventLoop::with_user_event()"),
        "the loop uses winit's default attributes"
    );
    assert!(
        !source.contains(".with_dpi_aware(false)"),
        "opting out would disable WM_DPICHANGED on Windows"
    );
    assert!(
        source.contains("PER_MONITOR_AWARE_V2"),
        "the source documents the awareness winit requests"
    );
    let record = read("docs/production/windows-dpi.md");
    assert!(
        record.contains("SetProcessDpiAwarenessContext") && record.contains("PER_MONITOR_AWARE_V2"),
        "the record names where the awareness comes from"
    );
    assert!(
        record.contains("PerMonitorV2"),
        "the record tells the packaging milestones what a manifest may declare"
    );
}

// ----------------------------------------------------------------------
// 3. 1.0 -> 1.5 -> 2.0 on one harness: logical layout, physical present,
//    consistent hit-testing.
// ----------------------------------------------------------------------

#[test]
fn a_scale_change_keeps_layout_logical_and_present_physical() {
    let mut harness = TestHarness::new(VIEWPORT.0, VIEWPORT.1);
    hello_scene(&mut harness);
    harness.settle();
    let logical = harness
        .expect_a11y(Role::Label, "Hello, Alacer")
        .bounds
        .expect("the label has bounds");
    let center = Point::new(
        logical.origin.x + logical.size.width / 2.0,
        logical.origin.y + logical.size.height / 2.0,
    );

    for (factor, physical) in [(1.0, (240, 320)), (1.5, (360, 480)), (2.0, (480, 640))] {
        harness.set_scale_factor(ScaleFactor::new(factor));
        harness.settle();
        assert_eq!(
            harness.physical_viewport(),
            physical,
            "the present target at {factor}"
        );
        let pixels = harness.pixels();
        assert_eq!(
            (pixels.width(), pixels.height()),
            physical,
            "the presented frame is physical at {factor}"
        );
        assert_eq!(
            harness
                .expect_a11y(Role::Label, "Hello, Alacer")
                .bounds
                .expect("bounds"),
            logical,
            "layout and a11y stay logical at {factor}"
        );
        let pointer = harness.to_physical(center);
        let converted = harness.to_logical(pointer);
        assert!(
            (converted.x - center.x).abs() < 0.001 && (converted.y - center.y).abs() < 0.001,
            "the physical pointer round-trips at {factor}: {center:?} -> {pointer:?} -> {converted:?}"
        );
        let tree = harness.pipeline().a11y_snapshot().expect("a11y tree");
        assert_eq!(
            landed(&tree.hit_at(center)),
            landed(&tree.hit_at(converted)),
            "the logical and converted physical points hit the same node at {factor}"
        );
        assert!(
            landed(&tree.hit_at(converted)).is_some(),
            "the pointer lands on the label at {factor}"
        );
        // 1.5 is fractional: its pixels are M206's to snap, so only the
        // integer scales pin the blessed frames.
        match factor {
            1.0 => harness.snapshot("m1_00_hello_label"),
            2.0 => harness.snapshot("m205_scale_2_0"),
            _ => {}
        }
    }
}

// ----------------------------------------------------------------------
// 4. Damage is scaled without loss.
// ----------------------------------------------------------------------

#[test]
fn logical_damage_scales_to_covering_physical_damage() {
    let viewport = Size::new(240.0, 320.0);
    let region = Rect::new(Point::new(16.0, 24.0), Size::new(48.0, 32.0));
    let mut builder = DamageBuilder::new();
    builder.add(region);
    let logical = builder.finish(viewport);
    assert!(!logical.is_empty(), "the probe region is real damage");

    for factor in [1.0, 1.5, 2.0] {
        let scale = ScaleFactor::new(factor);
        let expected = scale.rect_to_physical(region);
        let physical = logical.scaled(scale, viewport);
        let physical_viewport = scale.size_to_physical(viewport);
        let covered: f32 = physical
            .regions(physical_viewport)
            .iter()
            .map(|rect| {
                rect.intersection(&expected)
                    .map_or(0.0, |overlap| overlap.area())
            })
            .sum();
        assert!(
            covered + 0.001 >= expected.area(),
            "the physical damage covers the scaled logical one at {factor}: {covered} < {}",
            expected.area()
        );
    }
    assert!(
        Damage::FULL
            .scaled(ScaleFactor::new(2.0), viewport)
            .is_full(),
        "the full-frame fallback stays full"
    );
}

// ----------------------------------------------------------------------
// 5. The record labels the live leg.
// ----------------------------------------------------------------------

#[test]
fn the_record_labels_the_windows_leg_unverified() {
    let record = read("docs/production/windows-dpi.md");
    assert!(
        record.contains("UNVERIFIED"),
        "the live Windows leg is labeled, never claimed"
    );
    assert!(
        record.contains("GetAwarenessFromDpiAwarenessContext"),
        "the exact awareness ask is named"
    );
    assert!(
        record.contains("Two monitors"),
        "the exact per-monitor move ask is named"
    );
    assert!(
        record.contains("WM_DPICHANGED"),
        "the record names the message the live leg must observe"
    );
    let adr = read("docs/adr/ADR-0244-m234-scope.md");
    assert!(
        adr.contains("UNVERIFIED"),
        "the scope ADR carries the same label"
    );
    assert!(
        adr.contains("ADR-0225"),
        "the scope builds on M205's contract"
    );
}
