#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M205 exit criteria (ADR-0225): the DPI / scale-factor contract.
//!
//! - a logical rect maps to the expected physical rect at 1.0, 1.25 and 2.0,
//!   and maps back;
//! - hit-testing agrees in both spaces: a physical pointer converts to one
//!   logical point and both name the same node;
//! - a11y bounds are logical: they do not move when the window scale does;
//! - a simulated `ScaleFactorChanged` is a resize: the physical target grows,
//!   the logical layout is unchanged, and the next frame re-renders;
//! - the snapshot corpus is pinned at 1.0 (the existing blessed frame is
//!   byte-identical to the unscaled path) and blessed at 1.25 / 2.0.

use std::cell::RefCell;
use std::rc::Rc;

use alacer_core::Color;
use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_core::cursor::CursorStyle;
use alacer_core::geom::{Point, Rect, ScaleFactor, Size};
use alacer_core::passes::{FrameReport, HitAnswer, PassPipeline};
use alacer_macro::rsx;
use alacer_platform::{
    AppBuilder, Platform, PlatformDriver, PlatformError, PlatformWindow, WindowConfig,
};
use alacer_testing::TestHarness;
use alacer_view::{ViewNode, ViewRoot};
use alacer_widgets::{BoxedWidget as _, Button, Column, Panel};
use raw_window_handle::{HandleError, RawDisplayHandle, RawWindowHandle};

/// The harness-layer mount (the facade's `mount_view` composition, ADR-9).
fn mount(view: &ViewNode, pipeline: &mut PassPipeline) -> ViewRoot {
    ViewRoot::mount(view, pipeline, alacer_widgets::default_registry())
}

/// The fixed small scene the snapshots share: the M1 hello frame, so the
/// 1.0 snapshot is the **existing** blessed PNG, byte for byte on the
/// unscaled path.
const VIEWPORT: (f32, f32) = (240.0, 320.0);

fn hello_scene(harness: &mut TestHarness) {
    let view = rsx! { column { padding: 20.0, label { text: "Hello, Alacer" } } };
    let _root = mount(&view, harness.pipeline_mut());
}

// ----------------------------------------------------------------------
// 1. The conversion table.
// ----------------------------------------------------------------------

#[test]
fn a_logical_rect_maps_to_the_expected_physical_rect_at_each_scale() {
    let logical = Rect::new(Point::new(10.0, 20.0), Size::new(30.0, 40.0));
    for (factor, origin, size) in [
        (1.0, Point::new(10.0, 20.0), Size::new(30.0, 40.0)),
        (1.25, Point::new(12.5, 25.0), Size::new(37.5, 50.0)),
        (2.0, Point::new(20.0, 40.0), Size::new(60.0, 80.0)),
    ] {
        let scale = ScaleFactor::new(factor);
        let physical = scale.rect_to_physical(logical);
        assert_eq!(physical.origin, origin, "origin at scale {factor}");
        assert_eq!(physical.size, size, "size at scale {factor}");
        assert_eq!(
            scale.rect_to_logical(physical),
            logical,
            "the physical rect maps back to the same logical one at {factor}"
        );
        assert_eq!(
            scale.size_to_physical(logical.size),
            size,
            "the extent table agrees at {factor}"
        );
    }
    assert_eq!(
        ScaleFactor::new(1.25).physical_px(240.0),
        300,
        "the 1.25 present width is rounded onto the physical grid"
    );
    assert_eq!(
        ScaleFactor::new(2.0).physical_px(240.0),
        480,
        "the 2.0 present width is exactly twice"
    );
}

// ----------------------------------------------------------------------
// 2. Hit-testing agrees in both spaces.
// ----------------------------------------------------------------------

#[test]
fn hit_testing_agrees_in_logical_and_physical_space() {
    for factor in [1.0, 1.25, 2.0] {
        let mut harness =
            TestHarness::new(320.0, 200.0).with_scale_factor(ScaleFactor::new(factor));
        let root = harness.mount(Column::new().boxed());
        let button = harness.add_child(root, Button::new("Hit me").boxed());
        harness.settle();
        let bounds = harness.bounds(button);
        let center = Point::new(
            bounds.origin.x + bounds.size.width / 2.0,
            bounds.origin.y + bounds.size.height / 2.0,
        );
        // The pointer arrives physical; the app sees logical.
        let physical = harness.to_physical(center);
        let converted = harness.to_logical(physical);
        assert!(
            (converted.x - center.x).abs() < 0.001 && (converted.y - center.y).abs() < 0.001,
            "the boundary round-trips the pointer at {factor}: {center:?} -> {physical:?} -> {converted:?}"
        );
        let expected = harness
            .query(alacer_core::Role::Button)
            .named("Hit me")
            .first()
            .id;
        let tree = harness.pipeline().a11y_snapshot().expect("a11y tree");
        let landed = |answer: HitAnswer<'_>| match answer {
            HitAnswer::Landed { node, .. } => Some(node.id),
            HitAnswer::Missed(_) => None,
        };
        assert_eq!(
            landed(tree.hit_at(center)),
            landed(tree.hit_at(converted)),
            "the same node is hit from the logical point and from the physical one at {factor}"
        );
        assert_eq!(
            landed(tree.hit_at(center)),
            Some(expected),
            "the hit names the button at {factor}"
        );
    }
}

// ----------------------------------------------------------------------
// 3. a11y bounds are logical.
// ----------------------------------------------------------------------

#[test]
fn a11y_bounds_stay_logical_when_the_scale_moves() {
    let mut harness = TestHarness::new(240.0, 320.0);
    hello_scene(&mut harness);
    harness.settle();
    let logical = harness
        .expect_a11y(alacer_core::Role::Label, "Hello, Alacer")
        .bounds
        .expect("the label has bounds");
    assert!(
        logical.max_x() <= VIEWPORT.0 && logical.max_y() <= VIEWPORT.1,
        "the bound is inside the logical viewport: {logical:?}"
    );
    harness.set_scale_factor(ScaleFactor::new(2.0));
    harness.settle();
    let at_two = harness
        .expect_a11y(alacer_core::Role::Label, "Hello, Alacer")
        .bounds
        .expect("the label still has bounds");
    assert_eq!(
        at_two, logical,
        "the a11y bound is logical: the scale never reaches the tree"
    );
    let physical = harness.to_physical(logical.origin);
    assert_eq!(
        physical,
        Point::new(logical.origin.x * 2.0, logical.origin.y * 2.0),
        "the present side is where the doubling happens"
    );
}

// ----------------------------------------------------------------------
// 4. Snapshots: 1.0 existing, 1.25 / 2.0 new.
// ----------------------------------------------------------------------

#[test]
fn snapshots_pin_the_logical_layout_at_every_scale() {
    // 1.0 is the pre-M205 path exactly: the scaled harness's pixels are
    // byte-identical to the plain one's, and the existing blessed frame
    // still compares green.
    let mut plain = TestHarness::new(VIEWPORT.0, VIEWPORT.1);
    hello_scene(&mut plain);
    plain.settle();
    let baseline = plain.pixels();

    let mut one = TestHarness::new(VIEWPORT.0, VIEWPORT.1).with_scale_factor(ScaleFactor::ONE);
    hello_scene(&mut one);
    one.settle();
    assert_eq!(
        one.pixels().data(),
        baseline.data(),
        "at 1.0 the scale path is byte-identical to the existing path"
    );
    one.snapshot("m1_00_hello_label");

    // 1.25 and 2.0: the physical extent grows, the logical layout does not.
    let logical = {
        let mut probe = TestHarness::new(VIEWPORT.0, VIEWPORT.1);
        hello_scene(&mut probe);
        probe.settle();
        probe
            .expect_a11y(alacer_core::Role::Label, "Hello, Alacer")
            .bounds
            .expect("bounds")
    };
    for (factor, name, physical) in [
        (1.25, "m205_scale_1_25", (300, 400)),
        (2.0, "m205_scale_2_0", (480, 640)),
    ] {
        let mut harness =
            TestHarness::new(VIEWPORT.0, VIEWPORT.1).with_scale_factor(ScaleFactor::new(factor));
        hello_scene(&mut harness);
        harness.settle();
        assert_eq!(
            harness.physical_viewport(),
            physical,
            "the present target at {factor}"
        );
        assert_eq!(
            harness
                .expect_a11y(alacer_core::Role::Label, "Hello, Alacer")
                .bounds
                .expect("bounds"),
            logical,
            "the logical layout is unchanged at {factor}"
        );
        harness.snapshot(name);
    }
}

// ----------------------------------------------------------------------
// 5. A simulated ScaleFactorChanged keeps the tree consistent.
// ----------------------------------------------------------------------

/// What the mock window saw: the physical present extents and the logical
/// scene extent each frame painted.
#[derive(Default)]
struct Log {
    presents: Vec<(u32, u32, Option<Rect>)>,
    resizes: Vec<(u32, u32)>,
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Log>>);

/// A headless window whose DPI factor the test moves mid-run, exactly as
/// winit's `ScaleFactorChanged` does (the handler updates the factor,
/// resizes the target, and drives the resize path).
struct MockWindow {
    shared: Shared,
    size: (u32, u32),
    scale: f64,
}

impl PlatformWindow for MockWindow {
    fn request_redraw(&self) {}

    fn inner_size(&self) -> (u32, u32) {
        self.size
    }

    fn scale_factor(&self) -> f64 {
        self.scale
    }

    fn theme(&self) -> Option<bool> {
        None
    }

    fn set_visible(&self, _visible: bool) {}

    fn set_ime_allowed(&self, _allowed: bool) {}

    fn set_ime_cursor_area(&self, _caret: Rect) {}

    fn set_cursor(&self, _style: CursorStyle) {}

    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        self.shared.0.borrow_mut().resizes.push((width, height));
    }

    fn present(
        &mut self,
        report: &FrameReport,
        width: u32,
        height: u32,
        _glyph_source: &mut alacer_text::ThreadLocalGlyphSource,
    ) {
        self.shared.0.borrow_mut().presents.push((
            width,
            height,
            alacer_core::scene::primitives_extent(&report.scene.primitives),
        ));
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        Err(HandleError::Unavailable)
    }
}

/// One scripted frame, then the scale change, then a second frame.
struct MockPlatform {
    window: MockWindow,
}

impl Platform for MockPlatform {
    fn open_window(&mut self, config: &WindowConfig) -> Result<(), PlatformError> {
        let (width, height) = config.size();
        self.window.size = (
            alacer_core::num::f32_to_u32(width),
            alacer_core::num::f32_to_u32(height),
        );
        Ok(())
    }

    fn run(&mut self, driver: &mut dyn PlatformDriver) -> Result<(), PlatformError> {
        let window = &mut self.window;
        driver.resumed(window);
        driver.redraw(window);
        // The simulated `ScaleFactorChanged`: the monitor's factor moved
        // from 1 to 2 and the OS resized the window to match. The handler's
        // contract is exactly these three steps.
        window.scale = 2.0;
        window.size = (640, 400);
        window.resize(640, 400);
        driver.resized(window, 640, 400);
        driver.redraw(window);
        driver.about_to_wait(window);
        Ok(())
    }

    fn clipboard(&self) -> Rc<dyn ClipboardSeam> {
        Rc::new(MemoryClipboard::default())
    }
}

#[test]
fn a_simulated_scale_change_is_a_resize_without_lost_damage() {
    let shared = Shared::default();
    let platform = MockPlatform {
        window: MockWindow {
            shared: shared.clone(),
            size: (0, 0),
            scale: 1.0,
        },
    };
    let result = AppBuilder::new(test_pipeline())
        .window(WindowConfig::default().with_size((320.0, 200.0)))
        .widget(Panel::new(40.0, Color::BLACK).boxed())
        .run_on(platform);
    assert!(
        result.is_ok(),
        "the scale change runs without a panic: {result:?}"
    );

    let log = shared.0.borrow();
    assert_eq!(
        log.presents.len(),
        2,
        "both frames presented (the scale change re-rendered)"
    );
    assert_eq!(
        (log.presents[0].0, log.presents[0].1),
        (320, 200),
        "the first frame presents at the logical 1.0 extent"
    );
    assert_eq!(
        (log.presents[1].0, log.presents[1].1),
        (640, 400),
        "after the change the present target is the physical extent"
    );
    let first = log.presents[0].2.expect("the first frame painted");
    let second = log.presents[1].2.expect("the second frame painted");
    assert_eq!(
        second, first,
        "the scene stays logical: the same layout at 2.0, not a doubled one"
    );
    assert!(
        log.resizes.contains(&(640, 400)),
        "the present target was resized: {:?}",
        log.resizes
    );
}

/// The suite's pipeline: the same seams and stages the facade installs.
fn test_pipeline() -> PassPipeline {
    alacer_core::text_seam::install(Rc::new(alacer_text::ThreadLocalTextSeam));
    PassPipeline::new(
        alacer_core::Flux::new(),
        Box::new(alacer_layout::LayoutHost::new(std::sync::Arc::new(
            alacer_text::ThreadLocalMeasurer,
        ))),
        Box::new(alacer_render::SceneJournalImpl::new()),
        Box::new(alacer_a11y::AccessKitSink::new()),
    )
}
