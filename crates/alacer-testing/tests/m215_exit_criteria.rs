#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M215 exit criteria (ADR-0266): monitor hotplug.
//!
//! - the monitor model round-trips through the platform's window door and
//!   reconciles a plug/unplug by identity;
//! - moving a window to another monitor adopts that monitor's scale and
//!   re-sizes the present target (the M205 conversion);
//! - a damaged frame owed before the move is still owed after it, and the
//!   next present repaints in full;
//! - a scale change arriving between passes applies once at the frame
//!   boundary.
//!
//! The real display plug/unplug leg is `[H]`/`[HW]` and stays **UNVERIFIED**:
//! no live monitor was added or removed for this suite.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use alacer_a11y::AccessKitSink;
use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_core::cursor::CursorStyle;
use alacer_core::flux::RenderBinding;
use alacer_core::geom::{Point, Rect, ScaleFactor, Size};
use alacer_core::passes::{FrameReport, PassPipeline};
use alacer_core::{Change, Flux, Set};
use alacer_layout::LayoutHost;
use alacer_platform::{
    AppBuilder, Monitor, MonitorId, MonitorList, MonitorSpec, PendingFrame, PendingScale, Platform,
    PlatformDriver, PlatformError, PlatformWindow, WindowConfig,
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

/// A pipeline with one label bound to `signal`: a signal write damages only
/// that label, so the suite can observe a genuinely partial frame.
fn bound_pipeline(
    flux: Flux,
    signal: alacer_core::flux::FluxRwSignal<i32>,
    binding: &RenderBinding<String>,
) -> PassPipeline {
    let mut pipeline = test_pipeline(flux);
    let root = pipeline.mount_root(Column::new().gap(4.0).boxed());
    let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
    pipeline.flux_mut().bind_value(
        signal,
        label,
        binding,
        Change::LAYOUT.union(Change::PAINT),
        |n: &i32| format!("{n}"),
    );
    pipeline
}

/// One monitor observation, in the OS's words.
fn spec(name: &str, origin: (f32, f32), size: (f32, f32), scale: f64) -> MonitorSpec {
    MonitorSpec::new(
        Some(name.to_owned()),
        Point::new(origin.0, origin.1),
        Size::new(size.0, size.1),
        ScaleFactor::new(scale),
    )
}

// ----------------------------------------------------------------------
// The mock platform: a scripted loop over one window, exactly where winit
// routes its events.
// ----------------------------------------------------------------------

/// What the window saw, kept after the app is consumed.
#[derive(Default)]
struct Log {
    presents: Vec<Presented>,
    resizes: Vec<(u32, u32)>,
    /// `(monitor id, adopted scale)` per simulated cross-monitor move.
    moves: Vec<(u64, f64)>,
}

/// One present attempt.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each bool is a distinct frame fact the suite asserts on independently (owed before, incoming full, planned full, skipped)"
)]
struct Presented {
    width: u32,
    height: u32,
    /// The factor the frame actually converted with (applied at the boundary).
    scale: f64,
    /// Whether a frame was owed *before* this attempt.
    owed_before: bool,
    /// The pipeline's incoming damage was already full.
    incoming_full: bool,
    /// The damage this attempt painted (after the pending upgrade).
    planned_full: bool,
    /// The present path skipped (surface unavailable): the frame stays owed.
    skipped: bool,
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Log>>);

type Script = Box<dyn FnOnce(&mut dyn PlatformDriver, &mut MockWindow)>;

/// A headless window with the platform's monitor model, staged scale rule and
/// pending-frame retention: the same facts `WinitWindow` carries.
struct MockWindow {
    shared: Shared,
    size: (u32, u32),
    scale: ScaleFactor,
    pending_scale: PendingScale,
    available: Vec<MonitorSpec>,
    primary: Option<usize>,
    monitors: MonitorList,
    current: Option<MonitorId>,
    pending: PendingFrame,
    /// Forces the next present to skip, as an unavailable surface would.
    skip_next: bool,
}

impl MockWindow {
    fn new(shared: Shared, available: Vec<MonitorSpec>, primary: Option<usize>) -> Self {
        Self {
            shared,
            size: (0, 0),
            scale: ScaleFactor::ONE,
            pending_scale: PendingScale::new(),
            available,
            primary,
            monitors: MonitorList::default(),
            current: None,
            pending: PendingFrame::new(),
            skip_next: false,
        }
    }

    /// The platform's move path: the destination monitor's scale is staged,
    /// the present target is re-sized by the M205 conversion, and the pending
    /// frame is deliberately untouched (a move is not a present).
    fn move_to(&mut self, id: MonitorId) {
        let Some(monitor) = self.monitors.get(id).cloned() else {
            return;
        };
        self.current = Some(id);
        self.pending_scale.stage(monitor.scale());
        let logical = self.scale.size_to_logical(Size::new(
            alacer_core::num::u32_to_f32(self.size.0),
            alacer_core::num::u32_to_f32(self.size.1),
        ));
        let (width, height) = monitor.present_extent(logical);
        self.resize(width, height);
        self.shared
            .0
            .borrow_mut()
            .moves
            .push((id.get(), monitor.scale().get()));
    }
}

impl PlatformWindow for MockWindow {
    fn request_redraw(&self) {}

    fn inner_size(&self) -> (u32, u32) {
        self.size
    }

    fn scale_factor(&self) -> f64 {
        // The OS's query: the staged monitor fact is already live here, even
        // though the carried paint factor moves only at the boundary.
        self.pending_scale.effective(self.scale).get()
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
        _glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        // The frame boundary: a scale staged between passes applies once.
        if let Some(scale) = self.pending_scale.take() {
            self.scale = scale;
        }
        let owed_before = self.pending.is_owed();
        let planned = self.pending.plan(report.damage.clone());
        self.shared.0.borrow_mut().presents.push(Presented {
            width,
            height,
            scale: self.scale.get(),
            owed_before,
            incoming_full: report.damage.is_full(),
            planned_full: planned.is_full(),
            skipped: self.skip_next,
        });
        if self.skip_next {
            self.skip_next = false;
            self.pending.defer();
        } else {
            self.pending.presented();
        }
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn monitors(&self) -> MonitorList {
        self.monitors.clone()
    }

    fn current_monitor(&self) -> Option<MonitorId> {
        self.current
    }

    fn refresh_monitors(&mut self) -> MonitorList {
        let _ = self.monitors.refresh(&self.available, self.primary);
        if self.current.is_none() {
            self.current = self.monitors.monitors().first().map(Monitor::id);
        }
        self.monitors.clone()
    }
}

struct MockPlatform {
    window: MockWindow,
    clipboard: Rc<dyn ClipboardSeam>,
    script: Option<Script>,
}

impl MockPlatform {
    fn new(window: MockWindow, script: Script) -> Self {
        Self {
            window,
            clipboard: Rc::new(MemoryClipboard::default()),
            script: Some(script),
        }
    }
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
        window.refresh_monitors();
        driver.resumed(window);
        driver.redraw(window);
        if let Some(script) = self.script.take() {
            script(driver, window);
        }
        driver.about_to_wait(window);
        Ok(())
    }

    fn clipboard(&self) -> Rc<dyn ClipboardSeam> {
        self.clipboard.clone()
    }
}

// ----------------------------------------------------------------------
// 1. The monitor model round-trips and reconciles a plug/unplug.
// ----------------------------------------------------------------------

#[test]
fn the_monitor_list_round_trips_and_reconciles_hotplug_by_identity() {
    let built_in = spec("Built-in Retina Display", (0.0, 0.0), (2560.0, 1600.0), 2.0);
    let studio = spec("Studio Display", (2560.0, 0.0), (1920.0, 1080.0), 1.0);

    // The delta is the model's own fact (winit has no hotplug event).
    let mut list = MonitorList::default();
    let first = list.refresh(&[built_in.clone(), studio.clone()], Some(0));
    assert_eq!(
        first.added().len(),
        2,
        "two monitors seen for the first time"
    );
    assert_eq!(first.removed().len(), 0);
    assert!(first.has_hotplug());
    let built_in_id = list.monitors()[0].id();
    let studio_id = list.monitors()[1].id();
    assert_eq!(
        list.primary().map(Monitor::id),
        Some(built_in_id),
        "the primary is the OS's index"
    );

    // A scale change on the built-in, the studio unplugged, an external
    // plugged at 1.25: identity survives the scale change.
    let changed = spec("Built-in Retina Display", (0.0, 0.0), (2560.0, 1600.0), 1.5);
    let external = spec("External", (2560.0, 0.0), (3840.0, 2160.0), 1.25);
    let revision = list.revision();
    let second = list.refresh(&[changed, external], Some(0));
    assert_eq!(second.removed(), &[studio_id], "the unplug is reported");
    assert_eq!(
        second.scale_changed(),
        &[built_in_id],
        "the same monitor at another scale keeps its id"
    );
    assert_eq!(second.added().len(), 1, "the external is new");
    assert!(list.revision() > revision, "the set changed");
    assert_eq!(
        list.get(built_in_id).map(Monitor::scale),
        Some(ScaleFactor::new(1.5))
    );
    assert!(list.get(studio_id).is_none());

    // The window door round-trips the same model.
    let shared = Shared::default();
    let mut window = MockWindow::new(shared, vec![built_in, studio], Some(0));
    let through_door = window.refresh_monitors();
    assert_eq!(
        window.monitors(),
        through_door,
        "the trait door round-trips"
    );
    assert_eq!(through_door.len(), 2);
    let first_monitor = &through_door.monitors()[0];
    assert_eq!(first_monitor.name(), Some("Built-in Retina Display"));
    assert_eq!(first_monitor.origin(), Point::new(0.0, 0.0));
    assert_eq!(first_monitor.size(), Size::new(2560.0, 1600.0));
    assert_eq!(first_monitor.scale(), ScaleFactor::new(2.0));
    assert_eq!(window.current_monitor(), Some(first_monitor.id()));
    assert_eq!(
        first_monitor.present_extent(Size::new(320.0, 200.0)),
        (640, 400),
        "the M205 conversion at the monitor's scale"
    );
    assert_eq!(
        through_door.monitors()[1].present_extent(Size::new(320.0, 200.0)),
        (320, 200),
        "a 1.0 monitor presents at the logical extent"
    );
}

// ----------------------------------------------------------------------
// 2. A cross-monitor move adopts the scale and keeps the pending frame.
// ----------------------------------------------------------------------

#[test]
fn a_cross_monitor_move_adopts_the_scale_and_keeps_a_pending_frame() {
    let _guard = alacer_core::flux::batch_test_lock();

    let flux = Flux::new();
    let count = flux.signal(0_i32);
    let binding = RenderBinding::new(String::new());
    let pipeline = bound_pipeline(flux, count, &binding);

    let shared = Shared::default();
    let available = vec![
        spec("Built-in", (0.0, 0.0), (1440.0, 900.0), 1.0),
        spec("Studio", (1440.0, 0.0), (2560.0, 1440.0), 2.0),
    ];
    let script: Script = Box::new(move |driver, window| {
        // A real change produces partial damage; the present path skips it,
        // so the frame is owed.
        count.set(7);
        window.skip_next = true;
        driver.redraw(window);
        assert!(
            window.pending.is_owed(),
            "a skipped present keeps the frame owed"
        );

        // Move to the 2.0 monitor: scale staged, target re-sized, and the
        // owed frame deliberately untouched (a move is not a present).
        let destination = window.monitors.monitors()[1].id();
        window.move_to(destination);
        assert!(
            window.pending.is_owed(),
            "the move never presents, so the frame stays owed"
        );
        let (width, height) = window.size;
        driver.resized(window, width, height);
        driver.redraw(window);
    });

    let window = MockWindow::new(shared.clone(), available, Some(0));
    let platform = MockPlatform::new(window, script);
    let result = AppBuilder::new(pipeline)
        .window(WindowConfig::default().with_size((320.0, 200.0)))
        .run_on(platform);
    assert!(result.is_ok(), "the move runs without a panic: {result:?}");

    let log = shared.0.borrow();
    assert!(
        log.resizes.contains(&(640, 400)),
        "the present target was re-sized to the new monitor's extent: {:?}",
        log.resizes
    );
    assert_eq!(
        log.moves,
        vec![(1, 2.0)],
        "the move adopted the destination monitor's scale"
    );
    let last = log.presents.last().expect("a present after the move");
    assert_eq!((last.width, last.height), (640, 400), "the present extent");
    assert_eq!(last.scale, 2.0, "the frame converted at the new scale");
    assert!(last.owed_before, "the owed frame survived the move");
    assert!(
        last.planned_full,
        "an owed frame is repainted in full at the next present"
    );
    assert!(!last.skipped, "the post-move present reached the surface");

    let skipped = &log.presents[1];
    assert!(skipped.skipped, "the second present skipped");
    assert!(
        !skipped.incoming_full,
        "the skipped frame was genuinely partial: {:?}",
        skipped.incoming_full
    );
}

// ----------------------------------------------------------------------
// 3. A scale change between passes applies at the frame boundary.
// ----------------------------------------------------------------------

#[test]
fn a_scale_change_between_passes_applies_at_the_frame_boundary() {
    let carried = ScaleFactor::ONE;
    let mut pending = PendingScale::new();
    assert_eq!(pending.effective(carried), carried);

    pending.stage(ScaleFactor::new(2.0));
    assert!(pending.is_staged());
    assert_eq!(
        pending.effective(carried),
        ScaleFactor::new(2.0),
        "input conversion sees the OS's staged fact, never a stale one"
    );
    assert_eq!(
        pending.take(),
        Some(ScaleFactor::new(2.0)),
        "the boundary applies it once"
    );
    assert!(!pending.is_staged());
    assert_eq!(
        pending.effective(carried),
        carried,
        "the carried factor is the boundary's result; no history replays"
    );

    // Two changes before a boundary: the last OS fact wins.
    pending.stage(ScaleFactor::new(1.25));
    pending.stage(ScaleFactor::new(2.0));
    assert_eq!(pending.take(), Some(ScaleFactor::new(2.0)));
}
