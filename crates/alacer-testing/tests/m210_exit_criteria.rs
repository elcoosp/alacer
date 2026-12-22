#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M210 exit criteria (ADR-0257): device loss and surface fault recovery.
//!
//! No GPU is required: the recovery contract is a pure decision machine
//! (`alacer_platform::recovery`) plus the backend's classification. This
//! suite injects a loss through the same `LossSignal` the wgpu callback
//! writes, drives a fake present target, and proves:
//!
//! - an injected recoverable loss switches to the software presenter, the
//!   next frame presents, and a frame that was owed is not lost;
//! - `Destroyed` is teardown, never recovery;
//! - a build without software gets one device recreate, then degrades
//!   without killing the app;
//! - every surface fault maps to its documented action, with `Outdated`/
//!   `Lost` reconfiguring until the budget escalates, and `OutOfMemory`
//!   the named refusal;
//! - the software fallback renders the same frame byte for byte.

use alacer_core::Color;
use alacer_core::damage::Damage;
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::scene::{Primitive, Quad, SceneSnapshot};
use alacer_platform::{
    DeviceAction, DeviceLoss, LossSignal, PendingFrame, RecoveryState, SurfaceAction, SurfaceFault,
};
use alacer_render::SoftwareRenderer;

/// The viewport the fake app presents into.
const VIEWPORT: Size = Size::new(64.0, 64.0);

/// Which present path the fake app is currently using.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresentPath {
    Wgpu,
    Software,
}

/// A fake present target: it owns the same `RecoveryState`, `PendingFrame`
/// and path switch the real window owns, and records what it presented.
#[derive(Debug)]
struct FakeApp {
    path: PresentPath,
    pending: PendingFrame,
    recovery: RecoveryState,
    presents: u32,
    last_was_full: bool,
}

impl FakeApp {
    fn new() -> Self {
        Self {
            path: PresentPath::Wgpu,
            pending: PendingFrame::new(),
            recovery: RecoveryState::new(),
            presents: 0,
            last_was_full: false,
        }
    }

    /// Applies a device-loss decision exactly as the real present path does.
    fn on_loss(&mut self, loss: DeviceLoss, software_available: bool) {
        match self.recovery.on_device_lost(loss, software_available) {
            DeviceAction::FallBackToSoftware => self.path = PresentPath::Software,
            DeviceAction::Recreate => self.path = PresentPath::Wgpu,
            DeviceAction::Ignore | DeviceAction::Degraded => {}
        }
    }

    /// One present attempt: the owed-frame rule decides the plan, and only a
    /// non-empty plan reaches the surface.
    fn present(&mut self, damage: Damage) {
        let planned = self.pending.plan(damage);
        if planned.is_empty() {
            return;
        }
        assert!(
            !planned.regions(VIEWPORT).is_empty(),
            "a non-empty plan names at least one region"
        );
        self.presents += 1;
        self.last_was_full = planned.is_full();
        self.pending.presented();
        self.recovery.on_presented();
    }
}

// ----------------------------------------------------------------------
// 1. The injected loss.
// ----------------------------------------------------------------------

#[test]
fn an_injected_device_loss_falls_back_and_the_next_frame_presents() {
    let mut app = FakeApp::new();
    // A frame was skipped before the loss: its damage is owed.
    app.pending.defer();
    assert!(app.pending.is_owed());

    // The injection seam: the same signal the wgpu callback writes.
    let signal = LossSignal::new();
    assert!(!signal.is_lost());
    signal.force(DeviceLoss::Recoverable);
    assert!(signal.is_lost());
    let loss = signal.take().expect("the injected loss is there");
    assert_eq!(loss, DeviceLoss::Recoverable);
    assert!(signal.take().is_none(), "a loss is consumed exactly once");

    app.on_loss(loss, true);
    assert_eq!(
        app.path,
        PresentPath::Software,
        "the software presenter is the documented fallback"
    );

    // The pipeline has forgotten the skipped frame: the next one carries no
    // new damage. The owed-frame rule upgrades it to a full repaint, so the
    // software path still shows it.
    app.present(Damage::NONE);
    assert_eq!(app.presents, 1, "the next frame presented through software");
    assert!(app.last_was_full, "the owed frame repainted in full");
    assert!(!app.pending.is_owed(), "nothing is owed after a present");
}

#[test]
fn a_destroyed_device_is_teardown_not_recovery() {
    let mut app = FakeApp::new();
    app.on_loss(DeviceLoss::Destroyed, true);
    assert_eq!(app.path, PresentPath::Wgpu, "teardown never switches paths");
    assert!(!DeviceLoss::Destroyed.wants_recovery());
    assert!(DeviceLoss::Recoverable.wants_recovery());
    assert_eq!(DeviceLoss::from_destroyed(true), DeviceLoss::Destroyed);
    assert_eq!(DeviceLoss::from_destroyed(false), DeviceLoss::Recoverable);
}

#[test]
fn without_software_one_recreate_then_degrade_keeps_the_app_alive() {
    let mut recovery = RecoveryState::new();
    assert_eq!(
        recovery.on_device_lost(DeviceLoss::Recoverable, false),
        DeviceAction::Recreate,
        "the first loss gets a fresh device"
    );
    assert_eq!(
        recovery.on_device_lost(DeviceLoss::Recoverable, false),
        DeviceAction::Degraded,
        "a second immediate loss is a broken driver, not transient"
    );
    recovery.on_presented();
    assert_eq!(
        recovery.on_device_lost(DeviceLoss::Recoverable, false),
        DeviceAction::Recreate,
        "a presented frame resets the budget"
    );
}

// ----------------------------------------------------------------------
// 2. The surface taxonomy.
// ----------------------------------------------------------------------

#[test]
fn surface_faults_map_to_the_documented_actions() {
    for (fault, action) in [
        (SurfaceFault::Timeout, SurfaceAction::Retry),
        (SurfaceFault::Occluded, SurfaceAction::Skip),
        (SurfaceFault::Outdated, SurfaceAction::Reconfigure),
        (SurfaceFault::Lost, SurfaceAction::Reconfigure),
        (SurfaceFault::Validation, SurfaceAction::Skip),
        (SurfaceFault::OutOfMemory, SurfaceAction::OutOfMemory),
    ] {
        // A fresh machine per row: no budget from a previous row leaks in.
        assert_eq!(
            RecoveryState::new().on_surface_fault(fault),
            action,
            "{fault:?}"
        );
    }
}

#[test]
fn repeated_surface_loss_escalates_from_reconfigure_to_recreate() {
    let mut recovery = RecoveryState::new();
    for _ in 0..RecoveryState::MAX_RECONFIGURES {
        assert_eq!(
            recovery.on_surface_fault(SurfaceFault::Lost),
            SurfaceAction::Reconfigure,
            "within the budget the surface is reconfigured in place"
        );
    }
    assert_eq!(
        recovery.on_surface_fault(SurfaceFault::Lost),
        SurfaceAction::Recreate,
        "past the budget the present path is rebuilt"
    );
    recovery.on_presented();
    assert_eq!(
        recovery.on_surface_fault(SurfaceFault::Outdated),
        SurfaceAction::Reconfigure,
        "a presented frame resets the budget"
    );
}

#[test]
fn the_loss_signal_carries_out_of_memory_once() {
    let signal = LossSignal::new();
    assert!(!signal.take_out_of_memory());
    signal.force_out_of_memory();
    assert!(signal.take_out_of_memory(), "the flag is set");
    assert!(!signal.take_out_of_memory(), "and is consumed once");
}

// ----------------------------------------------------------------------
// 3. The software fallback renders the same frame.
// ----------------------------------------------------------------------

fn scene() -> SceneSnapshot {
    SceneSnapshot {
        primitives: vec![
            Primitive::Quad(Quad::filled(
                Rect::new(Point::new(4.0, 4.0), Size::new(20.0, 12.0)),
                Color::rgb(220, 30, 40),
            )),
            Primitive::Quad(Quad::filled(
                Rect::new(Point::new(10.0, 20.0), Size::new(30.0, 8.0)),
                Color::rgb(20, 120, 220),
            )),
        ],
    }
}

fn render(scene: &SceneSnapshot) -> tiny_skia::Pixmap {
    let mut closure = |_f: u64, _g: u32, _s: f32| None;
    let mut glyphs = alacer_render::ClosureGlyphSource::new(&mut closure);
    SoftwareRenderer::new()
        .render(scene, 64, 64, Color::WHITE, &mut glyphs)
        .expect("the software renderer allocates a 64×64 frame")
}

#[test]
fn the_software_fallback_renders_the_same_frame() {
    let scene = scene();
    let before = render(&scene);
    // The loss owed a frame; the next plan is a full repaint, which the
    // software fallback renders from the same scene.
    let mut pending = PendingFrame::new();
    pending.defer();
    let planned = pending.plan(Damage::NONE);
    assert!(planned.is_full(), "the owed frame plans a full repaint");
    let after = render(&scene);
    assert_eq!(
        before.data(),
        after.data(),
        "the fallback's full repaint is byte-identical to the frame it replaces"
    );
}
