//! The monitor model (M215, ADR-0266): the OS's monitors as a documented,
//! reconciled list, plus the frame-boundary scale rule.
//!
//! `winit` 0.30 has no monitor-hotplug event (no `MonitorAdded` /
//! `MonitorRemoved`). The list is therefore a **polled fact**:
//! [`MonitorList::refresh`] reconciles the OS's current view against the last
//! one and reports what changed ([`MonitorDelta`]). The platform refreshes it
//! at the documented points — resume, every window move and resize, and the
//! explicit [`refresh_monitors`] door a consumer calls when it needs a fresh
//! answer between events.
//!
//! The module is pure: no `winit` type appears here. The platform maps
//! `MonitorHandle`s onto [`MonitorSpec`]s and feeds them in, so the
//! reconciliation is proved on a host with no display.
//!
//! [`refresh_monitors`]: crate::PlatformWindow::refresh_monitors

use alacer_core::geom::{Point, Rect, ScaleFactor, Size};

/// A monitor's identity within one platform session.
///
/// `winit`'s `MonitorHandle` is opaque and carries no id, so the model
/// assigns one and keeps it stable across refreshes by matching a monitor's
/// name and origin (origin and size when the OS names it nothing). A monitor
/// the OS renames or rearranges reads as removed plus added: that is the
/// honest limit of the underlying API, not a hotplug the platform failed to
/// see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonitorId(u64);

impl MonitorId {
    /// An id from its raw value (the model's own numbering).
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// The raw value, for logs and test expectations.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// One monitor as the platform reports it: physical geometry and the scale
/// factor logical pixels multiply by.
///
/// `origin` and `size` are **physical** pixels (the windowing system's monitor
/// rectangle); `scale` is the DPI factor shared with [`ScaleFactor`]. The
/// window's coordinates stay logical (ADR-0225), so a monitor's logical extent
/// is [`Monitor::logical_size`], and the present target for a window on it is
/// [`Monitor::present_extent`].
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    id: MonitorId,
    name: Option<String>,
    origin: Point,
    size: Size,
    scale: ScaleFactor,
}

impl Monitor {
    /// A monitor from its facts. `origin` and `size` are physical pixels;
    /// `scale` is total ([`ScaleFactor::new`] never yields a NaN factor).
    #[must_use]
    pub fn new(
        id: MonitorId,
        name: Option<String>,
        origin: Point,
        size: Size,
        scale: ScaleFactor,
    ) -> Self {
        Self {
            id,
            name,
            origin,
            size,
            scale,
        }
    }

    /// The stable id.
    #[must_use]
    pub const fn id(&self) -> MonitorId {
        self.id
    }

    /// The OS's human-readable name, when it has one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The monitor's physical top-left corner in the desktop's coordinate space
    /// (negative when it sits left of or above the primary monitor).
    #[must_use]
    pub const fn origin(&self) -> Point {
        self.origin
    }

    /// The monitor's physical extent.
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// The monitor's DPI factor.
    #[must_use]
    pub const fn scale(&self) -> ScaleFactor {
        self.scale
    }

    /// The monitor's logical extent: its physical size divided by its scale.
    #[must_use]
    pub fn logical_size(&self) -> Size {
        self.scale.size_to_logical(self.size)
    }

    /// The monitor's physical rectangle.
    #[must_use]
    pub fn physical_rect(&self) -> Rect {
        Rect::new(self.origin, self.size)
    }

    /// Whether `point` (physical) lies on this monitor.
    #[must_use]
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.origin.x
            && point.y >= self.origin.y
            && point.x < self.origin.x + self.size.width
            && point.y < self.origin.y + self.size.height
    }

    /// The present target for a window with `logical` extent on this monitor:
    /// the M205 conversion at this monitor's scale, rounded onto the physical
    /// grid and at least 1×1.
    #[must_use]
    pub fn present_extent(&self, logical: Size) -> (u32, u32) {
        let physical = self.scale.size_to_physical(logical);
        (
            alacer_core::num::f32_to_u32(physical.width).max(1),
            alacer_core::num::f32_to_u32(physical.height).max(1),
        )
    }
}

/// One monitor as the OS just reported it, before the model assigns identity:
/// the refresh's input.
///
/// The platform builds these from `winit`'s `MonitorHandle` (`name`,
/// `position`, `size`, `scale_factor`); a test builds them from plain facts.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorSpec {
    name: Option<String>,
    origin: Point,
    size: Size,
    scale: ScaleFactor,
}

impl MonitorSpec {
    /// A monitor observation: physical `origin` and `size`, DPI `scale`.
    #[must_use]
    pub fn new(name: Option<String>, origin: Point, size: Size, scale: ScaleFactor) -> Self {
        Self {
            name,
            origin,
            size,
            scale,
        }
    }

    /// Whether this observation and a modelled monitor are the same physical
    /// monitor: name and origin when named, origin and size otherwise.
    fn matches(&self, monitor: &Monitor) -> bool {
        match (&monitor.name, &self.name) {
            (Some(old), Some(new)) => old == new && monitor.origin == self.origin,
            _ => monitor.origin == self.origin && monitor.size == self.size,
        }
    }
}

/// What one refresh changed: the hotplug facts the OS has no event for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonitorDelta {
    added: Vec<MonitorId>,
    removed: Vec<MonitorId>,
    scale_changed: Vec<MonitorId>,
}

impl MonitorDelta {
    /// Monitors present now and absent before (a plug).
    #[must_use]
    pub fn added(&self) -> &[MonitorId] {
        &self.added
    }

    /// Monitors present before and absent now (an unplug).
    #[must_use]
    pub fn removed(&self) -> &[MonitorId] {
        &self.removed
    }

    /// Monitors that stayed but whose DPI factor moved (a display setting
    /// change, or the same panel re-reporting at another scale).
    #[must_use]
    pub fn scale_changed(&self) -> &[MonitorId] {
        &self.scale_changed
    }

    /// Whether the OS's monitor set changed shape (a plug or unplug).
    #[must_use]
    pub fn has_hotplug(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty()
    }

    /// Whether nothing changed at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.scale_changed.is_empty()
    }
}

/// The reconciled monitor set: the OS's monitors in the OS's order, the
/// primary's id, and a revision that moves when the set changes.
///
/// The empty list is the honest default for a platform with no monitor
/// concept (a headless host, a mock). [`MonitorList::refresh`] is the only
/// mutator: it matches each observation to the previous monitor (see
/// [`MonitorId`]), reuses its id, and reports the added/removed/scale-changed
/// sets. The list keeps the OS's order so an index into the observations is
/// an index into the list (the window's current monitor rides that).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonitorList {
    monitors: Vec<Monitor>,
    primary: Option<MonitorId>,
    revision: u64,
    next_id: u64,
}

impl MonitorList {
    /// An empty list (the `Default`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The monitors, in the OS's order.
    #[must_use]
    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    /// The primary monitor, when the OS named one.
    #[must_use]
    pub fn primary(&self) -> Option<&Monitor> {
        self.primary.and_then(|id| self.get(id))
    }

    /// The primary monitor's id.
    #[must_use]
    pub const fn primary_id(&self) -> Option<MonitorId> {
        self.primary
    }

    /// The monitor with `id`.
    #[must_use]
    pub fn get(&self, id: MonitorId) -> Option<&Monitor> {
        self.monitors.iter().find(|monitor| monitor.id == id)
    }

    /// The number of monitors.
    #[must_use]
    pub fn len(&self) -> usize {
        self.monitors.len()
    }

    /// Whether there are no monitors.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.monitors.is_empty()
    }

    /// The revision: bumped once per refresh that changed the set (monitors,
    /// order, or primary). A refresh that saw the same desktop leaves it.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Reconciles the OS's current view (`specs`, in the OS's order, with the
    /// primary's index) against the last one, and reports the delta.
    ///
    /// Identity is reused across refreshes, so a monitor that stayed keeps its
    /// [`MonitorId`] through a scale or resolution change; a monitor that
    /// vanished is `removed`, a new one `added`.
    #[must_use]
    pub fn refresh(&mut self, specs: &[MonitorSpec], primary: Option<usize>) -> MonitorDelta {
        let previous = std::mem::take(&mut self.monitors);
        let previous_primary = self.primary;
        let mut reused = vec![false; previous.len()];
        let mut monitors = Vec::with_capacity(specs.len());
        let mut delta = MonitorDelta::default();

        for spec in specs {
            let matched = previous
                .iter()
                .enumerate()
                .find(|(index, monitor)| !reused[*index] && spec.matches(monitor));
            if let Some((index, monitor)) = matched {
                reused[index] = true;
                if monitor.scale != spec.scale {
                    delta.scale_changed.push(monitor.id);
                }
                monitors.push(Monitor::new(
                    monitor.id,
                    spec.name.clone(),
                    spec.origin,
                    spec.size,
                    spec.scale,
                ));
            } else {
                let id = MonitorId::new(self.next_id);
                self.next_id += 1;
                delta.added.push(id);
                monitors.push(Monitor::new(
                    id,
                    spec.name.clone(),
                    spec.origin,
                    spec.size,
                    spec.scale,
                ));
            }
        }

        delta.removed = previous
            .iter()
            .enumerate()
            .filter(|(index, _)| !reused[*index])
            .map(|(_, monitor)| monitor.id)
            .collect();

        let primary = primary
            .and_then(|index| monitors.get(index))
            .map(Monitor::id);
        let changed = monitors != previous || primary != previous_primary;
        self.monitors = monitors;
        self.primary = primary;
        if changed {
            self.revision += 1;
        }
        delta
    }
}

/// A scale change staged between passes and applied at the next frame
/// boundary (M215, ADR-0266).
///
/// The `winit` loop is single-threaded, so no event interrupts a pass; but a
/// `ScaleFactorChanged` can land after a frame's layout pass and before its
/// present. The rule is **one frame, one factor**: the event stages the new
/// factor, input conversion reads the staged one (never stale), and
/// [`take`](Self::take) at the top of the present applies it once. Two changes
/// before a boundary keep only the last: it is the OS's current fact, not a
/// history to replay.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PendingScale {
    staged: Option<ScaleFactor>,
}

impl PendingScale {
    /// Nothing staged.
    #[must_use]
    pub const fn new() -> Self {
        Self { staged: None }
    }

    /// Stages the OS's latest factor, replacing any earlier staged one.
    pub fn stage(&mut self, scale: ScaleFactor) {
        self.staged = Some(scale);
    }

    /// Whether a factor is waiting for the boundary.
    #[must_use]
    pub const fn is_staged(&self) -> bool {
        self.staged.is_some()
    }

    /// The staged factor, if any.
    #[must_use]
    pub const fn staged(&self) -> Option<ScaleFactor> {
        self.staged
    }

    /// The factor a conversion should use *now*: the staged one if the OS
    /// already reported it, else the carried one. Input never waits for the
    /// boundary; only the frame's paint does.
    #[must_use]
    pub fn effective(&self, carried: ScaleFactor) -> ScaleFactor {
        self.staged.unwrap_or(carried)
    }

    /// Consumes the staged factor at the frame boundary.
    pub fn take(&mut self) -> Option<ScaleFactor> {
        self.staged.take()
    }
}
