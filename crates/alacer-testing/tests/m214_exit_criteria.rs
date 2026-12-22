#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M214 exit criteria (ADR-0265): window lifecycle.
//!
//! - minimize, maximize/restore and fullscreen change the reported state
//!   word and reach the window;
//! - a close request the app vetoes keeps the window; an accepted one
//!   removes it and ends the loop on the last;
//! - the persistence hook receives each closing window's state, and the
//!   restore hook lands in the window config;
//! - an occluded (or minimized) window stops asking for frames, and
//!   visibility resumes them (the A7 idle contract).
//!
//! The mock platform scripts the loop exactly where winit routes by
//! `WindowId`: one [`PlatformDriver`](alacer_platform::PlatformDriver) per
//! window, and the app's close rule applied by the platform.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use alacer_a11y::AccessKitSink;
use alacer_core::Flux;
use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_core::cursor::CursorStyle;
use alacer_core::geom::Rect;
use alacer_core::passes::{FrameReport, PassPipeline};
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_layout::LayoutHost;
use alacer_platform::{
    AppBuilder, CloseRequest, MultiWindowDriver, MultiWindowPlatform, Platform, PlatformDriver,
    PlatformWindow, WindowCommand, WindowConfig, WindowState,
};
use alacer_render::SceneJournalImpl;
use alacer_text::{ThreadLocalGlyphSource, ThreadLocalMeasurer, ThreadLocalTextSeam};
use alacer_widgets::{BoxedWidget as _, Label};
use raw_window_handle::{HandleError, RawDisplayHandle, RawWindowHandle};

/// The facade's default pipeline stages, assembled here because
/// `alacer-testing` cannot depend on the facade (ADR-9).
fn test_pipeline(flux: Flux) -> PassPipeline {
    alacer_core::text_seam::install(Rc::new(ThreadLocalTextSeam));
    let mut pipeline = PassPipeline::new(
        flux,
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    );
    let root = pipeline.mount_root(Label::new("window lifecycle").boxed());
    let _ = root;
    pipeline
}

// ----------------------------------------------------------------------
// The mock platform: one recorded window per config, a scripted loop.
// ----------------------------------------------------------------------

#[derive(Clone, Default)]
struct Counters {
    redraws: Rc<Cell<usize>>,
    presents: Rc<Cell<usize>>,
}

struct MockWindow {
    size: (u32, u32),
    scale: f64,
    position: Option<(i32, i32)>,
    minimized: Cell<bool>,
    maximized: Cell<bool>,
    fullscreen: Cell<bool>,
    counters: Counters,
}

impl PlatformWindow for MockWindow {
    fn request_redraw(&self) {
        self.counters.redraws.set(self.counters.redraws.get() + 1);
    }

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
    }

    fn present(
        &mut self,
        _report: &FrameReport,
        _width: u32,
        _height: u32,
        _glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        self.counters.presents.set(self.counters.presents.get() + 1);
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn set_minimized(&self, minimized: bool) {
        self.minimized.set(minimized);
    }

    fn set_maximized(&self, maximized: bool) {
        self.maximized.set(maximized);
    }

    fn set_fullscreen(&self, fullscreen: bool) {
        self.fullscreen.set(fullscreen);
    }

    fn outer_position(&self) -> Option<(i32, i32)> {
        self.position
    }
}

/// The script a run performs: the platform's event sequence, handed the
/// driver and its windows exactly as winit would route them.
type Script = Box<dyn FnOnce(&mut dyn MultiWindowDriver, &mut Vec<MockWindow>)>;

struct MockPlatform {
    configs: Vec<WindowConfig>,
    clipboard: Rc<dyn ClipboardSeam>,
    script: Option<Script>,
}

impl MockPlatform {
    fn new(script: Script) -> Self {
        Self {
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
        _driver: &mut dyn PlatformDriver,
    ) -> Result<(), alacer_platform::PlatformError> {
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
            .map(|config| {
                let (width, height) = config.size();
                MockWindow {
                    size: (
                        alacer_core::num::f32_to_u32(width),
                        alacer_core::num::f32_to_u32(height),
                    ),
                    scale: 1.0,
                    position: config.position().map(|(x, y)| {
                        (
                            alacer_core::num::f32_to_i32(x),
                            alacer_core::num::f32_to_i32(y),
                        )
                    }),
                    minimized: Cell::new(false),
                    maximized: Cell::new(false),
                    fullscreen: Cell::new(false),
                    counters: Counters::default(),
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

type Saved = Rc<RefCell<Vec<(usize, WindowState)>>>;

#[test]
fn state_commands_close_interception_and_persistence() {
    let saved: Saved = Rc::default();
    let restore = Rc::new(Cell::new(0_usize));
    let close_asks = Rc::new(Cell::new(0_usize));

    let save = Rc::clone(&saved);
    let restore_seen = Rc::clone(&restore);
    let asks = Rc::clone(&close_asks);

    let script: Script = Box::new(move |driver, windows| {
        driver.window_driver(0).resumed(&mut windows[0]);

        // The restore hook landed in the config: the platform opened the
        // window at the persisted size, and the slot's state says so.
        assert_eq!(restore_seen.get(), 1, "the restore hook was asked once");
        assert_eq!(
            driver.window_driver(0).window_state().size,
            Some((444.0, 333.0)),
            "the persisted size reached the window config"
        );

        // Maximize: the state word and the window both move.
        driver
            .window_driver(0)
            .set_window_state(&mut windows[0], WindowCommand::Maximize);
        let state = driver.window_driver(0).window_state();
        assert!(state.maximized, "maximize reports maximized");
        assert_eq!(state.word(), "maximized");
        assert!(windows[0].maximized.get(), "the window heard the maximize");

        // Fullscreen is the more specific word.
        driver
            .window_driver(0)
            .set_window_state(&mut windows[0], WindowCommand::Fullscreen(true));
        let state = driver.window_driver(0).window_state();
        assert!(state.fullscreen, "fullscreen reports fullscreen");
        assert_eq!(state.word(), "fullscreen");
        assert!(
            windows[0].fullscreen.get(),
            "the window heard the fullscreen"
        );

        // Minimize: the window stops wanting frames.
        driver
            .window_driver(0)
            .set_window_state(&mut windows[0], WindowCommand::Minimize);
        let state = driver.window_driver(0).window_state();
        assert!(state.minimized);
        assert_eq!(state.word(), "minimized");
        assert!(!state.wants_frames(), "a minimized window wants no frames");

        // Restore clears every lifecycle flag.
        driver
            .window_driver(0)
            .set_window_state(&mut windows[0], WindowCommand::Restore);
        let state = driver.window_driver(0).window_state();
        assert!(!state.minimized && !state.maximized && !state.fullscreen);
        assert_eq!(state.word(), "normal");
        assert!(state.wants_frames());

        // Maximize again so the persisted state carries a fact.
        driver
            .window_driver(0)
            .set_window_state(&mut windows[0], WindowCommand::Maximize);

        // A vetoed close keeps the window: the platform removes nothing.
        assert_eq!(
            driver.close_requested(0),
            CloseRequest::KeepOpen,
            "the app vetoes the first close"
        );
        assert_eq!(driver.window_count(), 1, "the vetoed window still exists");

        // An accepted close removes it and ends the loop on the last one.
        assert_eq!(
            driver.close_requested(0),
            CloseRequest::Close,
            "the app accepts the second close"
        );
        assert!(driver.window_closed(0), "the last window ends the loop");
        assert_eq!(driver.window_count(), 0);
    });

    let platform = MockPlatform::new(script);
    let result = AppBuilder::new(test_pipeline(Flux::new()))
        .window(
            WindowConfig::default()
                .with_title("lifecycle")
                .with_size((320.0, 200.0)),
        )
        .restore_window_state(move |identity| {
            restore.set(restore.get() + 1);
            (identity == 0).then(|| WindowState {
                size: Some((444.0, 333.0)),
                ..WindowState::default()
            })
        })
        .on_close_request(move |_identity| {
            asks.set(asks.get() + 1);
            if asks.get() == 1 {
                CloseRequest::KeepOpen
            } else {
                CloseRequest::Close
            }
        })
        .on_window_state(move |identity, state| save.borrow_mut().push((identity, state)))
        .run_windows_on(platform);
    assert!(result.is_ok(), "the lifecycle loop runs: {result:?}");

    let saved = saved.borrow();
    assert_eq!(saved.len(), 1, "one window closed, one state persisted");
    assert_eq!(saved[0].0, 0, "the state is keyed by the window identity");
    assert!(
        saved[0].1.maximized,
        "the persisted state carries the last lifecycle fact: {:?}",
        saved[0].1
    );
    assert_eq!(close_asks.get(), 2, "the close hook answered both requests");
}

#[test]
fn occlusion_and_minimization_stop_redraw_requests() {
    let script: Script = Box::new(move |driver, windows| {
        driver.window_driver(0).resumed(&mut windows[0]);
        driver.window_driver(0).redraw(&mut windows[0]);
        assert_eq!(windows[0].counters.presents.get(), 1, "one frame drawn");

        // A resize owes a frame...
        driver.window_driver(0).resized(&mut windows[0], 300, 200);
        // ... but an occluded window asks for none (A7).
        driver.window_driver(0).occluded(true);
        let redraws = windows[0].counters.redraws.get();
        driver.window_driver(0).about_to_wait(&mut windows[0]);
        assert_eq!(
            windows[0].counters.redraws.get(),
            redraws,
            "an occluded window requests no redraw"
        );
        // A redraw delivered anyway paints nothing.
        driver.window_driver(0).redraw(&mut windows[0]);
        assert_eq!(
            windows[0].counters.presents.get(),
            1,
            "an occluded window presents no frame"
        );

        // Visible again: the owed frame resumes.
        driver.window_driver(0).occluded(false);
        driver.window_driver(0).about_to_wait(&mut windows[0]);
        assert_eq!(
            windows[0].counters.redraws.get(),
            redraws + 1,
            "visibility resumes the redraw request"
        );
        driver.window_driver(0).redraw(&mut windows[0]);
        assert_eq!(
            windows[0].counters.presents.get(),
            2,
            "the resumed frame is drawn"
        );

        // Minimized is the same idle contract.
        driver
            .window_driver(0)
            .set_window_state(&mut windows[0], WindowCommand::Minimize);
        driver.window_driver(0).resized(&mut windows[0], 320, 200);
        let redraws = windows[0].counters.redraws.get();
        driver.window_driver(0).about_to_wait(&mut windows[0]);
        assert_eq!(
            windows[0].counters.redraws.get(),
            redraws,
            "a minimized window requests no redraw"
        );
    });

    let platform = MockPlatform::new(script);
    let result = AppBuilder::new(test_pipeline(Flux::new()))
        .window(WindowConfig::default().with_size((320.0, 200.0)))
        .run_windows_on(platform);
    assert!(result.is_ok(), "the idle loop runs: {result:?}");
}

/// A probe keeps the module's widget vocabulary honest: a lifecycle window
/// is still an app with a tree, and the label's role is the container's.
#[allow(dead_code)]
struct Probe;

impl Widget for Probe {
    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("probe")
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
