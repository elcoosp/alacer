//! Device-loss and surface-fault recovery (M210, ADR-0257): the taxonomy the
//! present path reports, the decision machine that says what the loop does
//! about each, and the damage-retention rule that keeps a skipped frame owed.
//!
//! The module is pure: no wgpu, no winit, no window. The wgpu backend
//! classifies its own events into these words ([`DeviceLoss`],
//! [`SurfaceFault`]) and interprets the answers ([`DeviceAction`],
//! [`SurfaceAction`]); a headless test drives the same machine with a fake
//! backend, so the recovery contract is proved where no GPU exists.

use alacer_core::damage::Damage;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Why a GPU device went away, in the present path's own words.
///
/// wgpu reports two reasons and they mean opposite things:
///
/// - `Unknown` covers a driver reset, a GPU hang, out-of-memory, or a removed
///   device: every GPU object (device, queue, pipelines, buffers, atlases) is
///   invalid, and the only honest move is to re-establish a present path.
/// - `Destroyed` is the app's own `Device::destroy` during teardown: the
///   process is leaving, recreating a device would be pure waste and could
///   resurrect work the shutdown already dropped.
///
/// So [`DeviceLoss::Recoverable`] is the only loss the recovery machine acts
/// on; [`DeviceLoss::Destroyed`] is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceLoss {
    /// The driver lost the device (reset, hang, out-of-memory, removal):
    /// recover the present path.
    Recoverable,
    /// The app destroyed the device (teardown): nothing to recover.
    Destroyed,
}

impl DeviceLoss {
    /// Classifies wgpu's two reasons without naming its type: the caller
    /// passes `true` only for `DeviceLostReason::Destroyed`.
    #[must_use]
    pub const fn from_destroyed(destroyed: bool) -> Self {
        if destroyed {
            Self::Destroyed
        } else {
            Self::Recoverable
        }
    }

    /// Whether this loss wants the recovery path (`false` for teardown).
    #[must_use]
    pub const fn wants_recovery(self) -> bool {
        matches!(self, Self::Recoverable)
    }
}

impl std::fmt::Display for DeviceLoss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Recoverable => {
                f.write_str("the driver lost the device (reset, hang, or out of memory)")
            }
            Self::Destroyed => f.write_str("the app destroyed the device"),
        }
    }
}

/// The surface acquisition faults the present path can see, normalized from
/// the backend's status enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceFault {
    /// Acquisition timed out: the swapchain had no free image.
    Timeout,
    /// The window is not drawable (minimized or fully occluded).
    Occluded,
    /// The surface's configuration no longer matches the window.
    Outdated,
    /// The surface itself was lost (monitor change, driver reset).
    Lost,
    /// The surface or device ran out of memory.
    OutOfMemory,
    /// A validation error was raised and caught during acquisition.
    Validation,
}

/// What the present path does about one [`SurfaceFault`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceAction {
    /// Skip this frame and try again on the next one (timeout).
    Retry,
    /// Skip this frame; nothing is wrong with the surface (occluded,
    /// validation already reported).
    Skip,
    /// Reconfigure the existing surface and retry.
    Reconfigure,
    /// Reconfiguration did not cure it: rebuild the surface.
    Recreate,
    /// The named fatal refusal: the frame is dropped, the app survives.
    OutOfMemory,
}

/// What the present path does about one [`DeviceLoss`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAction {
    /// Teardown: do nothing.
    Ignore,
    /// Present through the software path (the documented M210 choice).
    FallBackToSoftware,
    /// No software path is compiled: rebuild the wgpu device and surface.
    Recreate,
    /// The recovery budget is spent: skip frames but keep the app alive.
    Degraded,
}

/// The recovery decision machine: budgets for reconfigures and device
/// rebuilds, reset by a presented frame.
///
/// Every decision is a pure function of the fault, the budgets, and whether a
/// software presenter is available; the backend performs the action. That
/// split is what lets the exit suite prove the policy with a fake backend on a
/// host with no GPU.
#[derive(Debug, Default)]
pub struct RecoveryState {
    reconfigures: u32,
    recreates: u32,
}

impl RecoveryState {
    /// Consecutive reconfigures a surface gets before the present path is
    /// rebuilt: a surface that stays lost after three tries is not going to
    /// be cured by a fourth `configure`.
    pub const MAX_RECONFIGURES: u32 = 3;

    /// Device rebuilds a session gets when no software presenter exists:
    /// one fresh device, then degraded (a second immediate loss is a broken
    /// driver, not a transient).
    pub const MAX_RECREATES: u32 = 1;

    /// A machine with empty budgets.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            reconfigures: 0,
            recreates: 0,
        }
    }

    /// Decides what a device loss does.
    ///
    /// The software presenter is preferred whenever it is compiled: it has
    /// no device to lose, its pixels are the same scene through the same
    /// one-pixel contract (Q8), and it needs no adapter. Only a build without
    /// it rebuilds wgpu, once.
    pub fn on_device_lost(&mut self, loss: DeviceLoss, software_available: bool) -> DeviceAction {
        match loss {
            DeviceLoss::Destroyed => DeviceAction::Ignore,
            DeviceLoss::Recoverable if software_available => DeviceAction::FallBackToSoftware,
            DeviceLoss::Recoverable if self.recreates < Self::MAX_RECREATES => {
                self.recreates += 1;
                DeviceAction::Recreate
            }
            DeviceLoss::Recoverable => DeviceAction::Degraded,
        }
    }

    /// Decides what a surface fault does.
    pub fn on_surface_fault(&mut self, fault: SurfaceFault) -> SurfaceAction {
        match fault {
            SurfaceFault::Timeout => SurfaceAction::Retry,
            SurfaceFault::Occluded | SurfaceFault::Validation => SurfaceAction::Skip,
            SurfaceFault::Outdated | SurfaceFault::Lost => {
                self.reconfigures += 1;
                if self.reconfigures > Self::MAX_RECONFIGURES {
                    self.reconfigures = 0;
                    SurfaceAction::Recreate
                } else {
                    SurfaceAction::Reconfigure
                }
            }
            SurfaceFault::OutOfMemory => SurfaceAction::OutOfMemory,
        }
    }

    /// One frame reached the screen: the streaks reset. A loss after a
    /// presented frame is a fresh event, not a continuation.
    pub const fn on_presented(&mut self) {
        self.reconfigures = 0;
        self.recreates = 0;
    }
}

/// Whether one render call actually reached the swapchain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentOutcome {
    /// The frame was drawn and presented.
    Presented,
    /// The surface was unavailable this frame (timeout, occluded, just
    /// reconfigured): nothing was shown, and the frame's damage stays owed.
    Skipped,
}

/// The damage-retention rule: a frame that did not present stays owed, and
/// the next attempt repaints it in full.
///
/// The pipeline hands each frame's damage to the present path and then forgets
/// it. If the present path skips (a swapchain timeout, an occluded window, a
/// lost surface), those regions would never be repainted again because the
/// next tick sees no new dirty nodes. Marking the frame owed and upgrading the
/// next plan to [`Damage::FULL`] keeps correctness at the cost of one full
/// repaint; the full scene is always available in the frame report, so the
/// upgrade never needs the lost frame's data.
#[derive(Debug, Default)]
pub struct PendingFrame {
    owed: bool,
}

impl PendingFrame {
    /// No frame owed.
    #[must_use]
    pub const fn new() -> Self {
        Self { owed: false }
    }

    /// Whether a frame is owed.
    #[must_use]
    pub const fn is_owed(&self) -> bool {
        self.owed
    }

    /// The present path could not show the frame: the next one repaints in
    /// full.
    pub const fn defer(&mut self) {
        self.owed = true;
    }

    /// The plan for the next attempt: the incoming damage, upgraded to
    /// [`Damage::FULL`] while a frame is owed.
    #[must_use]
    pub fn plan(&self, damage: Damage) -> Damage {
        if self.owed { Damage::FULL } else { damage }
    }

    /// A frame reached the screen: nothing is owed any more.
    pub const fn presented(&mut self) {
        self.owed = false;
    }
}

/// The device-loss flag shared between the wgpu device callback and the
/// present path (and the test hook that forces one).
///
/// wgpu delivers a device loss asynchronously on a callback; the renderer
/// cannot observe it directly. Both the callback and [`LossSignal::force`]
/// record the loss here, and the next render takes it and refuses with
/// [`BackendError::DeviceLost`](super::wgpu_backend::BackendError::DeviceLost).
/// Forcing one is a plain state write, never `unsafe` GPU teardown, so a
/// headless test can inject the exact event the driver would.
#[derive(Clone, Debug, Default)]
pub struct LossSignal {
    device: std::sync::Arc<Mutex<Option<DeviceLoss>>>,
    out_of_memory: std::sync::Arc<AtomicBool>,
}

impl LossSignal {
    /// A signal with nothing recorded.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a device loss (the callback and the test hook both call this).
    /// The first loss wins: a second callback before the present path takes it
    /// does not overwrite the reason that started recovery.
    pub fn force(&self, loss: DeviceLoss) {
        if let Ok(mut slot) = self.device.lock()
            && slot.is_none()
        {
            *slot = Some(loss);
        }
    }

    /// Takes the pending loss, if any (the present path consumes it once).
    #[must_use]
    pub fn take(&self) -> Option<DeviceLoss> {
        match self.device.lock() {
            Ok(mut slot) => slot.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        }
    }

    /// Whether a loss is pending, without consuming it.
    #[must_use]
    pub fn is_lost(&self) -> bool {
        match self.device.lock() {
            Ok(slot) => slot.is_some(),
            Err(poisoned) => poisoned.into_inner().is_some(),
        }
    }

    /// Records that the device or surface ran out of memory (the named
    /// refusal's flag).
    pub fn force_out_of_memory(&self) {
        self.out_of_memory.store(true, Ordering::SeqCst);
    }

    /// Takes the out-of-memory flag.
    #[must_use]
    pub fn take_out_of_memory(&self) -> bool {
        self.out_of_memory.swap(false, Ordering::SeqCst)
    }
}
