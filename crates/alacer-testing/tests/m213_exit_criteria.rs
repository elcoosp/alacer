#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M213 exit criteria (ADR-0258): N windows over one flux.
//!
//! - two windows each present a frame through the mock platform's
//!   multi-window loop;
//! - one shared signal write updates both windows' bindings;
//! - focus is per window: a Tab in one window never moves the other's;
//! - closing one window leaves the other running, and the last close ends
//!   the loop.
//!
//! The mock scripts the loop exactly where winit routes by `WindowId`:
//! one [`PlatformDriver`](alacer_platform::PlatformDriver) per window.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use alacer_a11y::AccessKitSink;
use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_core::cursor::CursorStyle;
use alacer_core::events::{Key, KeyEvent};
use alacer_core::flux::RenderBinding;
use alacer_core::geom::Rect;
use alacer_core::passes::{FrameReport, PassPipeline};
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_core::{Change, Flux, Set};
use alacer_layout::LayoutHost;
use alacer_platform::{
    AppBuilder, MultiWindowDriver, MultiWindowPlatform, Platform, PlatformDriver, PlatformWindow,
    WindowConfig,
};
use alacer_render::SceneJournalImpl;
use alacer_text::{ThreadLocalGlyphSource, ThreadLocalMeasurer, ThreadLocalTextSeam};
use alacer_widgets::{BoxedWidget as _, Column, Label};
use raw_window_handle::{HandleError, RawDisplayHandle, RawWindowHandle};

/// The facade's default pipeline stages, assembled here because
/// `alacer-testing` cannot depend on the facade (ADR-9).
fn test_pipeline(flux: Flux) -> PassPipeline {
    alacer_core::text_seam::install(Rc::new(ThreadLocalTextSeam));
    PassPipeline::new(
        flux,
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    )
}

// ----------------------------------------------------------------------
// A focus probe: a focusable widget that records every focus transition
// into a log the test keeps after the app is consumed.
// ----------------------------------------------------------------------

struct FocusProbe {
    log: Rc<RefCell<Vec<bool>>>,
}

impl Widget for FocusProbe {
    fn role(&self) -> Role {
        Role::Button
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("probe")
    }

    fn focusable(&self) -> bool {
        true
    }

    fn set_focused(&mut self, focused: bool) {
        self.log.borrow_mut().push(focused);
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

// ----------------------------------------------------------------------
// The mock platform: one recorded window per config, a scripted loop.
// ----------------------------------------------------------------------

#[derive(Default)]
struct Log {
    /// `(window identity, width, height)` per present.
    presents: Vec<(usize, u32, u32)>,
    /// Window identities in resume order.
    resumed: Vec<usize>,
    /// Window identities in close order.
    closed: Vec<usize>,
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Log>>);

struct MockWindow {
    shared: Shared,
    /// The window's identity, stable across the index shifts a close causes.
    identity: usize,
    size: (u32, u32),
    scale: f64,
    theme: Option<bool>,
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
        self.theme
    }

    fn set_visible(&self, _visible: bool) {}

    fn set_ime_allowed(&self, _allowed: bool) {}

    fn set_ime_cursor_area(&self, _caret: Rect) {}

    fn set_cursor(&self, _style: CursorStyle) {}

    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }

    fn present(
        &mut self,
        _report: &FrameReport,
        width: u32,
        height: u32,
        _glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        self.shared
            .0
            .borrow_mut()
            .presents
            .push((self.identity, width, height));
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        Err(HandleError::Unavailable)
    }
}

/// The script a multi-window run performs: the platform's event sequence,
/// handed the driver and its windows exactly as winit would route them.
type Script = Box<dyn FnOnce(&mut dyn MultiWindowDriver, &mut Vec<MockWindow>)>;

struct MockPlatform {
    shared: Shared,
    configs: Vec<WindowConfig>,
    clipboard: Rc<dyn ClipboardSeam>,
    script: Option<Script>,
}

impl MockPlatform {
    fn new(shared: Shared, script: Script) -> Self {
        Self {
            shared,
            configs: Vec::new(),
            clipboard: Rc::new(MemoryClipboard::default()),
            script: Some(script),
        }
    }
}

impl Platform for MockPlatform {
    fn open_window(&mut self, config: &WindowConfig) -> Result<(), alacer_platform::PlatformError> {
        self.configs.push(config.clone());
        Ok(())
    }

    fn run(
        &mut self,
        driver: &mut dyn PlatformDriver,
    ) -> Result<(), alacer_platform::PlatformError> {
        // The one-window door: never used by the multi-window suite, but
        // the trait requires it and it must be honest.
        let config = self.configs.first().cloned().unwrap_or_default();
        let (width, height) = config.size();
        let mut window = MockWindow {
            shared: self.shared.clone(),
            identity: 0,
            size: (
                alacer_core::num::f32_to_u32(width),
                alacer_core::num::f32_to_u32(height),
            ),
            scale: 1.0,
            theme: None,
        };
        driver.resumed(&mut window);
        driver.redraw(&mut window);
        driver.about_to_wait(&mut window);
        Ok(())
    }

    fn clipboard(&self) -> Rc<dyn ClipboardSeam> {
        self.clipboard.clone()
    }
}

impl MultiWindowPlatform for MockPlatform {
    fn run_windows(
        &mut self,
        driver: &mut dyn MultiWindowDriver,
    ) -> Result<(), alacer_platform::PlatformError> {
        let mut windows: Vec<MockWindow> = self
            .configs
            .iter()
            .enumerate()
            .map(|(identity, config)| {
                let (width, height) = config.size();
                MockWindow {
                    shared: self.shared.clone(),
                    identity,
                    size: (
                        alacer_core::num::f32_to_u32(width),
                        alacer_core::num::f32_to_u32(height),
                    ),
                    scale: 1.0,
                    theme: None,
                }
            })
            .collect();
        assert_eq!(
            windows.len(),
            driver.window_count(),
            "one native window per app window"
        );
        if let Some(script) = self.script.take() {
            script(driver, &mut windows);
        }
        Ok(())
    }
}

// ----------------------------------------------------------------------
// The suite.
// ----------------------------------------------------------------------

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one scripted session proves the four exit facts in the order a real loop sees them; splitting it would duplicate the two-window setup"
)]
fn two_windows_present_share_a_signal_keep_their_focus_and_close_independently() {
    let _guard = alacer_core::flux::batch_test_lock();

    let flux = Flux::new();
    let count = flux.signal(0_i32);
    let left_binding = RenderBinding::new(String::new());
    let right_binding = RenderBinding::new(String::new());
    let left_focus = Rc::new(RefCell::new(Vec::new()));
    let right_focus = Rc::new(RefCell::new(Vec::new()));

    let left = bound_pipeline(flux.fork(), count, &left_binding, &left_focus);
    let right = bound_pipeline(flux.fork(), count, &right_binding, &right_focus);

    let shared = Shared::default();
    let script: Script = Box::new(move |driver, windows| {
        // Two windows, each resumed and each presenting its first frame.
        driver.window_driver(0).resumed(&mut windows[0]);
        windows[0].shared.0.borrow_mut().resumed.push(0);
        driver.window_driver(1).resumed(&mut windows[1]);
        windows[1].shared.0.borrow_mut().resumed.push(1);
        driver.window_driver(0).redraw(&mut windows[0]);
        driver.window_driver(1).redraw(&mut windows[1]);

        // One shared signal write: both windows' effects rerun on their own
        // pipelines and queue their own masks.
        count.set(7);
        driver.window_driver(0).redraw(&mut windows[0]);
        driver.window_driver(1).redraw(&mut windows[1]);

        // Focus is per window: a Tab in window 0 focuses only its probe.
        driver.window_driver(0).key(KeyEvent::pressed(Key::Tab));
        driver.window_driver(0).redraw(&mut windows[0]);
        driver.window_driver(1).redraw(&mut windows[1]);
        // ... and a Tab in window 1 focuses only its own, leaving 0's alone.
        driver.window_driver(1).key(KeyEvent::pressed(Key::Tab));
        driver.window_driver(1).redraw(&mut windows[1]);

        // Closing window 0 keeps window 1: its driver shifts to index 0 and
        // still presents a frame.
        windows[0].shared.0.borrow_mut().closed.push(0);
        let last = driver.window_closed(0);
        windows.remove(0);
        assert!(!last, "one window is still open");
        driver.window_driver(0).redraw(&mut windows[0]);
        // The last close ends the loop.
        windows[0].shared.0.borrow_mut().closed.push(1);
        let last = driver.window_closed(0);
        windows.remove(0);
        assert!(last, "the final window ends the loop");
    });

    let platform = MockPlatform::new(shared.clone(), script);
    let result = AppBuilder::new(left)
        .window(
            WindowConfig::default()
                .with_title("left")
                .with_size((320.0, 200.0)),
        )
        .window_with(
            WindowConfig::default()
                .with_title("right")
                .with_size((160.0, 100.0)),
            right,
        )
        .run_windows_on(platform);
    assert!(result.is_ok(), "the two-window loop runs: {result:?}");

    let log = shared.0.borrow();
    assert_eq!(log.resumed, vec![0, 1], "both windows resumed, in order");
    assert_eq!(log.closed, vec![0, 1], "each window closed once, in order");
    assert!(
        log.presents.iter().any(|(id, _, _)| *id == 0),
        "window 0 presented"
    );
    assert!(
        log.presents.iter().any(|(id, _, _)| *id == 1),
        "window 1 presented"
    );
    let after_close = log
        .presents
        .iter()
        .skip_while(|(id, _, _)| *id != 1)
        .count();
    assert!(
        after_close >= 2,
        "window 1 kept presenting after window 0 closed: {:?}",
        log.presents
    );
    assert!(
        log.presents.contains(&(0, 320, 200)),
        "window 0 presented at its configured viewport: {:?}",
        log.presents
    );
    assert!(
        log.presents.contains(&(1, 160, 100)),
        "window 1 presented at its configured viewport: {:?}",
        log.presents
    );

    assert_eq!(
        left_binding.with(String::clone),
        "7",
        "the shared write reached window 0's binding"
    );
    assert_eq!(
        right_binding.with(String::clone),
        "7",
        "the shared write reached window 1's binding"
    );

    assert!(
        left_focus.borrow().contains(&true),
        "window 0 focused its probe: {:?}",
        left_focus.borrow()
    );
    assert!(
        right_focus.borrow().contains(&true),
        "window 1 focused its probe: {:?}",
        right_focus.borrow()
    );
    assert_eq!(
        left_focus.borrow().iter().filter(|f| **f).count(),
        1,
        "window 0's focus never moved when window 1's did: {:?}",
        left_focus.borrow()
    );
    assert_eq!(
        right_focus.borrow().iter().filter(|f| **f).count(),
        1,
        "window 1's focus is its own: {:?}",
        right_focus.borrow()
    );
    assert!(
        !left_focus.borrow().contains(&false),
        "window 0's focus was never blurred by window 1: {:?}",
        left_focus.borrow()
    );
    assert!(
        !right_focus.borrow().contains(&false),
        "window 1's focus was never blurred by window 0: {:?}",
        right_focus.borrow()
    );
}

/// A pipeline with a bound label and a focus probe, wired to `signal`.
fn bound_pipeline(
    flux: Flux,
    signal: alacer_core::flux::FluxRwSignal<i32>,
    binding: &RenderBinding<String>,
    focus: &Rc<RefCell<Vec<bool>>>,
) -> PassPipeline {
    let mut pipeline = test_pipeline(flux);
    let root = pipeline.mount_root(Column::new().gap(4.0).boxed());
    let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
    let _ = pipeline.add_child(
        root,
        Box::new(FocusProbe {
            log: Rc::clone(focus),
        }),
    );
    pipeline.flux_mut().bind_value(
        signal,
        label,
        binding,
        Change::LAYOUT.union(Change::PAINT),
        |n: &i32| format!("{n}"),
    );
    pipeline
}
