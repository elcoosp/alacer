#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M247 exit criteria (ADR-0232): IME candidate positioning.
//!
//! - the caret anchor tracks the caret through typing, arrow keys,
//!   selection and IME preedit, compared against the shaped text's own
//!   caret x;
//! - the anchor is logical: its numbers never move with the window's DPI,
//!   and the M205 conversion of it is the physical candidate area at
//!   1.0 and 2.0;
//! - no focused text field means no anchor at all.
//!
//! The live leg (a real fcitx5/ibus session) is `[H]`, blocked, and
//! marked UNVERIFIED in ADR-0232: these tests drive the real pipeline
//! headlessly, not a platform IME.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use alacer_a11y::AccessKitSink;
use alacer_core::Flux;
use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_core::cursor::CursorStyle;
use alacer_core::events::{ImeEvent, Key, KeyEvent, KeyState, Modifiers};
use alacer_core::geom::{Point, Rect, ScaleFactor};
use alacer_core::passes::{FrameReport, PassPipeline};
use alacer_core::theme::Typography;
use alacer_core::widget::Role;
use alacer_layout::LayoutHost;
use alacer_platform::{
    AppBuilder, Platform, PlatformDriver, PlatformError, PlatformWindow, WindowConfig,
};
use alacer_render::SceneJournalImpl;
use alacer_testing::TestHarness;
use alacer_text::{ThreadLocalGlyphSource, ThreadLocalMeasurer, ThreadLocalTextSeam};
use alacer_widgets::{BoxedWidget as _, Button, Column, TextInput};
use raw_window_handle::{HandleError, RawDisplayHandle, RawWindowHandle};

/// The glyph inset paint and the caret share (`text_input.rs`).
const INSET: f32 = 2.0;
/// The default field font size (the widget's `Typography::CANON.body`).
const FONT: f32 = Typography::CANON.body;

/// Mounts a form with one text field and one button, settled.
fn form(harness: &mut TestHarness) -> (alacer_core::arena::NodeId, alacer_core::arena::NodeId) {
    let root = harness.mount(Column::new().boxed());
    let input = harness.add_child(root, TextInput::new("Name").boxed());
    let button = harness.add_child(root, Button::new("Go").boxed());
    harness.settle();
    (input, button)
}

/// Clicks the center of the node with `role` named `name`.
fn click_center(harness: &mut TestHarness, role: Role, name: &str) {
    let bounds = harness.query(role).named(name).bounds();
    harness.click(Point::new(
        bounds.origin.x + bounds.size.width / 2.0,
        bounds.origin.y + bounds.size.height / 2.0,
    ));
}

/// The shaped prefix width the caret x is expected to equal.
fn prefix_width(text: &str) -> f32 {
    alacer_core::text_seam::with_seam(|seam| seam.layout_glyphs(text, FONT, None).width)
}

/// Asserts the pipeline's caret anchor is the painted caret bar: the shaped
/// prefix plus the inset inside the field's absolute logical bounds, the
/// vertically centered line box, and the field's font height.
fn assert_caret(
    harness: &TestHarness,
    node: alacer_core::arena::NodeId,
    committed: &str,
    caret: usize,
    preedit: Option<(&str, usize)>,
) {
    let bounds = harness.bounds(node);
    let request = harness
        .ime_request()
        .expect("the focused field requests IME");
    let anchor = request.caret.expect("the focused field anchors a caret");
    // Paint parks an empty run at the inset (twice the inset in total);
    // otherwise the caret is the shaped prefix.
    let committed_x = if committed.is_empty() && preedit.is_none() {
        INSET
    } else {
        alacer_core::text_seam::with_seam(|seam| seam.caret_x(committed, FONT, caret))
    };
    let preedit_x = preedit.map_or(0.0, |(text, cursor)| {
        prefix_width(&text[..alacer_core::utf16::byte_offset(text, cursor)])
    });
    let expected_x = bounds.origin.x + INSET + committed_x + preedit_x;
    assert!(
        (anchor.origin.x - expected_x).abs() < 0.01,
        "caret x: expected {expected_x}, got {} (committed {committed:?} at {caret}, preedit {preedit:?})",
        anchor.origin.x
    );
    let expected_y = bounds.origin.y + (bounds.size.height - FONT) * 0.5;
    assert!(
        (anchor.origin.y - expected_y).abs() < 0.01,
        "caret y: expected {expected_y}, got {}",
        anchor.origin.y
    );
    assert!(
        (anchor.size.height - FONT).abs() < 0.01,
        "the anchor is the caret's line box: {} vs {FONT}",
        anchor.size.height
    );
}

// ----------------------------------------------------------------------
// 1. The caret rect tracks the caret through every editing shape.
// ----------------------------------------------------------------------

#[test]
fn the_caret_rect_tracks_typing_arrows_selection_and_preedit() {
    let mut harness = TestHarness::new(360.0, 200.0);
    let (input, _) = form(&mut harness);
    click_center(&mut harness, Role::TextInput, "Name");
    assert_caret(&harness, input, "", 0, None);

    harness.type_text("abc");
    assert_eq!(
        harness
            .expect_a11y(Role::TextInput, "Name")
            .value
            .as_deref(),
        Some("abc"),
        "the field holds the typed text"
    );
    assert_caret(&harness, input, "abc", 3, None);

    // A bare arrow collapses and moves the caret.
    harness.press_key(Key::ArrowLeft);
    assert_caret(&harness, input, "abc", 2, None);

    // Shift extends the selection: the caret is still what the IME follows.
    harness.key(&KeyEvent {
        key: Key::ArrowLeft,
        state: KeyState::Pressed,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        text: None,
    });
    assert_caret(&harness, input, "abc", 1, None);

    // Composing: the anchor adds the preedit prefix up to the IME cursor.
    harness.ime(&ImeEvent::Preedit {
        text: "世界".to_string(),
        cursor_utf16: Some(2),
    });
    assert_caret(&harness, input, "abc", 1, Some(("世界", 2)));

    // The IME cursor moves inside the preedit: the anchor follows it.
    harness.ime(&ImeEvent::Preedit {
        text: "世界".to_string(),
        cursor_utf16: Some(1),
    });
    assert_caret(&harness, input, "abc", 1, Some(("世界", 1)));

    // Commit: the preedit lands at the caret and the anchor is the new
    // committed caret.
    harness.ime(&ImeEvent::Commit {
        text: "世界".to_string(),
    });
    assert_caret(&harness, input, "a世界bc", 3, None);
}

// ----------------------------------------------------------------------
// 2. Logical in, physical out at the M205 boundary.
// ----------------------------------------------------------------------

#[test]
fn the_caret_is_logical_and_converts_to_the_physical_area() {
    let mut harness = TestHarness::new(360.0, 200.0);
    form(&mut harness);
    click_center(&mut harness, Role::TextInput, "Name");
    harness.type_text("hi");
    let logical = harness
        .ime_request()
        .expect("focused field")
        .caret
        .expect("caret anchor");
    assert!(logical.origin.x > 0.0, "the caret moved off the origin");

    for factor in [1.0, 2.0] {
        let scale = ScaleFactor::new(factor);
        harness.set_scale_factor(scale);
        let still = harness
            .ime_request()
            .expect("focused field")
            .caret
            .expect("caret anchor");
        assert_eq!(
            still, logical,
            "the pipeline's anchor is logical: DPI never moves it ({factor})"
        );
        let physical = scale.rect_to_physical(still);
        assert_eq!(
            physical.origin,
            Point::new(
                scale.to_physical(logical.origin.x),
                scale.to_physical(logical.origin.y)
            ),
            "the origin converts at {factor}"
        );
        assert_eq!(
            physical.size,
            scale.size_to_physical(logical.size),
            "the extent converts at {factor}"
        );
    }
}

// ----------------------------------------------------------------------
// 3. No focused text field, no anchor.
// ----------------------------------------------------------------------

#[test]
fn no_anchor_when_no_text_field_is_focused() {
    let mut harness = TestHarness::new(360.0, 200.0);
    form(&mut harness);
    assert!(harness.ime_request().is_none(), "nothing focused, no IME");

    click_center(&mut harness, Role::TextInput, "Name");
    assert!(
        harness
            .ime_request()
            .is_some_and(|request| request.caret.is_some()),
        "the focused field anchors the candidate window"
    );

    click_center(&mut harness, Role::Button, "Go");
    assert!(
        harness.ime_request().is_none(),
        "a focused button wants no IME, so there is no caret area"
    );
}

// ----------------------------------------------------------------------
// 4. The platform hears every move, not just the focus change.
// ----------------------------------------------------------------------

/// What the mock window saw: the IME attachment decisions and every caret
/// area the app forwarded.
#[derive(Default)]
struct ImeLog {
    allowed: Vec<bool>,
    carets: Vec<Rect>,
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<ImeLog>>);

struct MockWindow {
    shared: Shared,
    size: (u32, u32),
}

impl PlatformWindow for MockWindow {
    fn request_redraw(&self) {}

    fn inner_size(&self) -> (u32, u32) {
        self.size
    }

    fn scale_factor(&self) -> f64 {
        1.0
    }

    fn theme(&self) -> Option<bool> {
        None
    }

    fn set_visible(&self, _visible: bool) {}

    fn set_ime_allowed(&self, allowed: bool) {
        self.shared.0.borrow_mut().allowed.push(allowed);
    }

    fn set_ime_cursor_area(&self, caret: Rect) {
        self.shared.0.borrow_mut().carets.push(caret);
    }

    fn set_cursor(&self, _style: CursorStyle) {}

    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }

    fn present(
        &mut self,
        _report: &FrameReport,
        _width: u32,
        _height: u32,
        _glyph_source: &mut ThreadLocalGlyphSource,
    ) {
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        Err(HandleError::Unavailable)
    }
}

/// Drives one scripted session: focus, type, compose, redraw after each —
/// the sequence a real loop runs, with the window recording what it heard.
struct MockPlatform {
    window: MockWindow,
    clipboard: Rc<dyn ClipboardSeam>,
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
        driver.resumed(&mut self.window);
        driver.redraw(&mut self.window);

        // Tab focuses the field; the platform learns the IME is wanted.
        driver.key(KeyEvent::pressed(Key::Tab));
        driver.redraw(&mut self.window);

        for ch in "ab".chars() {
            driver.key(KeyEvent::char(ch));
            driver.redraw(&mut self.window);
        }

        driver.ime(ImeEvent::Preedit {
            text: "世".to_string(),
            cursor_utf16: Some(1),
        });
        driver.redraw(&mut self.window);
        Ok(())
    }

    fn clipboard(&self) -> Rc<dyn ClipboardSeam> {
        self.clipboard.clone()
    }
}

fn test_pipeline() -> PassPipeline {
    alacer_core::text_seam::install(Rc::new(ThreadLocalTextSeam));
    PassPipeline::new(
        Flux::new(),
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    )
}

#[test]
fn the_platform_is_told_every_caret_move_not_just_focus() {
    let shared = Shared::default();
    let platform = MockPlatform {
        window: MockWindow {
            shared: shared.clone(),
            size: (0, 0),
        },
        clipboard: Rc::new(MemoryClipboard::default()),
    };
    let result = AppBuilder::new(test_pipeline())
        .window(WindowConfig::default().with_size((320.0, 200.0)))
        .widget(Box::new(TextInput::new("Name")))
        .run_on(platform);
    assert!(result.is_ok(), "the mock loop runs: {result:?}");

    let log = shared.0.borrow();
    assert_eq!(
        log.allowed,
        vec![true],
        "the IME is attached once, on focus (the delta discipline)"
    );
    assert_eq!(
        log.carets.len(),
        4,
        "one caret area per change: focus, two characters, one preedit"
    );
    let xs: Vec<f32> = log.carets.iter().map(|caret| caret.origin.x).collect();
    assert!(
        xs.windows(2).all(|pair| pair[1] >= pair[0]),
        "the anchor only moves forward as the caret advances: {xs:?}"
    );
    assert!(
        xs.last() > xs.first(),
        "the preedit anchor is past the empty-caret anchor: {xs:?}"
    );
}
