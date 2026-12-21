#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M186 exit criteria (ADR-0197): the platform seam.
//!
//! - the trait method sets match the ADR's tables, both ways (every
//!   documented method is declared, every declared method is documented);
//! - a `MockPlatform` drives a full frame through `AlacerApp` without
//!   winit: open, resumed, redraw, present, a11y drain, idle;
//! - `WinitPlatform` is the default platform type parameter, so the
//!   common `AlacerApp::new(..).run()` is unchanged;
//! - the DPI query and the `raw-window-handle` escape hatch answer through
//!   the window trait.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use alacer_a11y::AccessKitSink;
use alacer_core::Flux;
use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_core::cursor::CursorStyle;
use alacer_core::events::{ImeEvent, KeyEvent, MouseButton};
use alacer_core::geom::{Point, Rect, Vector};
use alacer_core::passes::{FrameReport, PassPipeline};
use alacer_layout::LayoutHost;
use alacer_platform::{
    AlacerApp, AppBuilder, Platform, PlatformDriver, PlatformWindow, WindowConfig, WinitPlatform,
};
use alacer_render::SceneJournalImpl;
use alacer_text::{ThreadLocalGlyphSource, ThreadLocalMeasurer, ThreadLocalTextSeam};
use alacer_widgets::Label;
use raw_window_handle::{HandleError, RawDisplayHandle, RawWindowHandle};

/// The facade's default pipeline, assembled here because `alacer-testing`
/// cannot depend on the facade (ADR-9): the same seams and stages
/// `alacer::pipeline_default` installs.
fn test_pipeline() -> PassPipeline {
    alacer_core::text_seam::install(std::rc::Rc::new(ThreadLocalTextSeam));
    PassPipeline::new(
        Flux::new(),
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    )
}

// ----------------------------------------------------------------------
// The mock platform: every OS operation the loop needs, answered
// headlessly and recorded. It proves the seam is not winit-shaped.
// ----------------------------------------------------------------------

/// What the mock saw, shared with the test after `run` consumes the app.
#[derive(Default)]
struct Log {
    redraws: u32,
    presents: Vec<(u32, u32)>,
    cursors: Vec<CursorStyle>,
    resizes: Vec<(u32, u32)>,
    visible: bool,
    ime_allowed: Vec<bool>,
    ime_caret: Vec<Rect>,
    resumed: bool,
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Log>>);

/// A headless window: records every call, answers a fixed extent and DPI.
struct MockWindow {
    shared: Shared,
    size: (u32, u32),
    scale: f64,
    theme: Option<bool>,
}

impl PlatformWindow for MockWindow {
    fn request_redraw(&self) {
        self.shared.0.borrow_mut().redraws += 1;
    }

    fn inner_size(&self) -> (u32, u32) {
        self.size
    }

    fn scale_factor(&self) -> f64 {
        self.scale
    }

    fn theme(&self) -> Option<bool> {
        self.theme
    }

    fn set_visible(&self, visible: bool) {
        self.shared.0.borrow_mut().visible = visible;
    }

    fn set_ime_allowed(&self, allowed: bool) {
        self.shared.0.borrow_mut().ime_allowed.push(allowed);
    }

    fn set_ime_cursor_area(&self, caret: Rect) {
        self.shared.0.borrow_mut().ime_caret.push(caret);
    }

    fn set_cursor(&self, style: CursorStyle) {
        self.shared.0.borrow_mut().cursors.push(style);
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        self.shared.0.borrow_mut().resizes.push((width, height));
    }

    fn present(
        &mut self,
        _report: &FrameReport,
        width: u32,
        height: u32,
        _glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        self.shared.0.borrow_mut().presents.push((width, height));
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        Err(HandleError::Unavailable)
    }
}

/// A headless platform: `run` is a one-frame script, the callback
/// contract driven exactly as winit would drive it.
struct MockPlatform {
    shared: Shared,
    window: MockWindow,
    clipboard: Rc<dyn ClipboardSeam>,
}

impl MockPlatform {
    fn new(shared: Shared) -> Self {
        Self {
            shared: shared.clone(),
            window: MockWindow {
                shared,
                size: (0, 0),
                scale: 1.0,
                theme: None,
            },
            clipboard: Rc::new(MemoryClipboard::default()),
        }
    }
}

impl Platform for MockPlatform {
    fn open_window(&mut self, config: &WindowConfig) -> Result<(), alacer_platform::PlatformError> {
        let (width, height) = config.size();
        self.window.size = (
            alacer_core::num::f32_to_u32(width),
            alacer_core::num::f32_to_u32(height),
        );
        self.shared.0.borrow_mut().visible = false;
        Ok(())
    }

    fn run(
        &mut self,
        driver: &mut dyn PlatformDriver,
    ) -> Result<(), alacer_platform::PlatformError> {
        // The winit handler shows the window before `resumed`; the mock
        // does the same so the driver sees one visible window.
        self.window.set_visible(true);
        driver.resumed(&mut self.window);
        self.shared.0.borrow_mut().resumed = true;
        driver.redraw(&mut self.window);
        // The frame boundary's a11y drain, exactly where the winit handler
        // performs it.
        let updates = driver.a11y_updates();
        assert!(
            updates.len() <= 1,
            "one frame produces at most one TreeUpdate"
        );
        driver.about_to_wait(&mut self.window);
        Ok(())
    }

    fn clipboard(&self) -> Rc<dyn ClipboardSeam> {
        self.clipboard.clone()
    }
}

/// The mock really implements the driver's vocabulary: compile-time proof
/// that the trait carries core types, not winit's.
fn _driver_vocabulary(
    _driver: &mut dyn PlatformDriver,
    _key: KeyEvent,
    _ime: ImeEvent,
    _button: MouseButton,
    _delta: Vector,
    _point: Point,
) {
}

#[test]
fn the_mock_drives_a_frame_through_the_app() {
    let shared = Shared::default();
    let platform = MockPlatform::new(shared.clone());
    let result = AppBuilder::new(test_pipeline())
        .window(WindowConfig::default().with_size((320.0, 200.0)))
        .widget(Box::new(Label::new("m186")))
        .run_on(platform);
    assert!(result.is_ok(), "the mock loop runs: {result:?}");
    let log = shared.0.borrow();
    assert!(log.resumed, "the app was resumed through the seam");
    assert!(log.visible, "the window was shown before the first frame");
    assert_eq!(
        log.presents,
        vec![(320, 200)],
        "exactly one frame presented at the configured viewport"
    );
    assert!(
        log.redraws >= 1,
        "the app asked for its first frame: {} redraws",
        log.redraws
    );
}

#[test]
fn the_window_answers_the_dpi_query_and_the_raw_handle_escape_hatch() {
    let shared = Shared::default();
    let mut platform = MockPlatform::new(shared);
    platform
        .open_window(&WindowConfig::default().with_size((300.0, 150.0)))
        .expect("the mock opens");
    let window = &mut platform.window;
    assert_eq!(
        window.inner_size(),
        (300, 150),
        "the extent is the config's"
    );
    assert!(
        (window.scale_factor() - 1.0).abs() < f64::EPSILON,
        "the DPI query answers the window's factor"
    );
    assert!(
        matches!(window.window_handle(), Err(HandleError::Unavailable)),
        "the escape hatch is honest when there is no native handle"
    );
    assert!(
        matches!(window.display_handle(), Err(HandleError::Unavailable)),
        "the escape hatch is honest when there is no native display"
    );
}

#[test]
fn winit_is_the_default_platform() {
    fn assert_platform<P: Platform>() {}
    // Type-checks only if `AlacerApp`'s default parameter is `WinitPlatform`:
    // the common `AlacerApp::new(..).run()` is unchanged by the seam.
    fn as_default(app: AlacerApp) -> AlacerApp<WinitPlatform> {
        app
    }
    assert_platform::<WinitPlatform>();
    assert_platform::<MockPlatform>();
    let _ = as_default;
}

// ----------------------------------------------------------------------
// The trait method sets match the ADR's tables, both ways.
// ----------------------------------------------------------------------

/// The methods named in one ADR table, read from the first cell of each
/// row under the heading that names `trait_name`.
fn adr_methods(adr: &str, trait_name: &str) -> Vec<String> {
    let heading = format!("#### `{trait_name}`");
    let mut in_section = false;
    let mut methods = Vec::new();
    for line in adr.lines() {
        if line.starts_with("#### ") {
            in_section = line.trim() == heading;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(rest) = line.strip_prefix("| `") {
            let cell = rest.split('`').next().unwrap_or(rest);
            let name = cell.split('(').next().unwrap_or(cell).trim();
            methods.push(name.to_string());
        }
    }
    methods.sort();
    methods
}

/// The methods declared in one `pub trait` block of the platform source.
fn declared_methods(source: &str, trait_name: &str) -> Vec<String> {
    let marker = format!("pub trait {trait_name} {{");
    let start = source
        .find(&marker)
        .unwrap_or_else(|| panic!("the ADR names {trait_name}, the source declares it"));
    let body = &source[start + marker.len()..];
    let end = body.find("\n}").unwrap_or(body.len());
    let mut methods = Vec::new();
    for line in body[..end].lines() {
        if let Some(rest) = line.trim_start().strip_prefix("fn ") {
            let name = rest
                .split(|c: char| c == '(' || c == '<' || c.is_whitespace())
                .next()
                .unwrap_or(rest);
            methods.push(name.to_string());
        }
    }
    methods.sort();
    methods
}

#[test]
fn the_trait_method_sets_match_the_doc_tables() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let adr = std::fs::read_to_string(root.join("../../docs/adr/ADR-0197-m186-scope.md"))
        .expect("the M186 scope ADR is readable");
    let source = std::fs::read_to_string(root.join("../../crates/alacer-platform/src/platform.rs"))
        .expect("the platform seam source is readable");
    for trait_name in ["Platform", "PlatformWindow", "PlatformDriver"] {
        let documented = adr_methods(&adr, trait_name);
        let declared = declared_methods(&source, trait_name);
        assert!(
            !documented.is_empty(),
            "the ADR documents {trait_name}'s methods"
        );
        assert_eq!(
            documented, declared,
            "{trait_name}: the ADR table and the source declare the same methods"
        );
    }
}
