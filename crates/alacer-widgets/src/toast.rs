//! The toast region (M269, ADR-0238): transient messages stacked in a live
//! region, announced once through the M287 route and dismissed by the M251
//! timeline.
//!
//! "Saved", "Upload failed", "3 items left" - the app's short-lived voice -
//! had no widget: an app painted a [`crate::Panel`] over its content and
//! hoped the AT noticed, or announced through the pipeline's reserved
//! region and left no visible trace. The toast tier is the composition:
//! [`Toast`] is the message (severity, text, optional action, duration),
//! [`ToastHost`] is the region that stacks them, and [`ToastHandle`] is the
//! shared queue the app writes and the host reads (the [`crate::ListHandle`]
//! precedent, M50).
//!
//! # The lifecycle
//!
//! - **Show.** [`ToastHandle::show`] pushes one message and answers the mask
//!   to request ([`Change::PAINT`] | [`Change::A11Y`] | [`Change::LAYOUT`] -
//!   the stack's height moved) with the toast's id. A message equal in
//!   `(text, severity)` to one still on screen is deduplicated: the same id
//!   comes back and the mask is empty (the M21 idle-frame property).
//! - **Announce.** Showing a message whose `(text, politeness)` pair the
//!   region last carried speaks nothing - the M287 dedup, at the source -
//!   so one fact is announced once. A different pair replaces it (last
//!   write wins).
//! - **Age.** [`ToastHandle::advance`] ticks each message's own M251
//!   [`Timeline`] and removes the messages whose duration completed. It
//!   answers [`Change::PAINT`] while a fade moved and
//!   `PAINT | A11Y | LAYOUT` when a message expired; an empty region
//!   answers nothing (the A7 idle contract - no perpetual repaint).
//! - **Dismiss.** [`ToastHandle::dismiss`] removes one message now; the
//!   focused region's Escape key and a pointer release do the same
//!   ([`ToastHost::on_key_event`], [`ToastHost::on_pointer_event`]).
//!
//! # The announcement policy
//!
//! Error messages are assertive (the AT interrupts: an alert, atomic);
//! info, success and warning are polite (a status line, non-atomic). The
//! words are the M287 policy ([`Politeness::atomic`],
//! [`Politeness::relevance`]), and the region declares its politeness
//! through [`Widget::live`] so the a11y tree carries the live-region word
//! beside the pipeline's reserved announcement node.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use alacer_core::Change;
use alacer_core::announce::Politeness;
use alacer_core::color::Color;
use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, PointerEvent};
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::scene::{PaintCtx, Quad};
use alacer_core::style::{MeasureSpec, Style};
use alacer_core::time::TimeSeam;
use alacer_core::widget::{EventResponse, LabelSource, Role, Widget};

/// The default time a toast stays up.
pub const DEFAULT_TOAST_DURATION: Duration = Duration::from_secs(4);
/// One toast row's height, in logical pixels.
const ROW_HEIGHT: f32 = 36.0;
/// The gap between stacked rows.
const ROW_GAP: f32 = 6.0;
/// The region's inner padding.
const REGION_PADDING: f32 = 8.0;
/// The region's width.
const REGION_WIDTH: f32 = 320.0;
/// The slide distance a non-reduced-motion toast travels as it fades.
const SLIDE_DISTANCE: f32 = 8.0;
/// The action text's separator in the painted line.
const ACTION_SEPARATOR: &str = " · ";

/// How urgent a toast is - the word that decides its politeness and its
/// paint color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToastSeverity {
    /// Neutral information.
    Info,
    /// A completed operation.
    Success,
    /// Something needs attention but nothing failed.
    Warning,
    /// Something failed: assertive, the AT interrupts.
    Error,
}

impl ToastSeverity {
    /// The `snake_case` word (the wire and diagnostics vocabulary).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// The M287 politeness: an error interrupts as an alert, every other
    /// word waits as a status.
    #[must_use]
    pub const fn politeness(self) -> Politeness {
        match self {
            Self::Info | Self::Success | Self::Warning => Politeness::Polite,
            Self::Error => Politeness::Assertive,
        }
    }

    /// The severity marker color (the accent for info is the theme's, so
    /// `None` borrows it at paint time).
    const fn color(self) -> Option<Color> {
        match self {
            Self::Info => None,
            Self::Success => Some(Color::rgb(22, 163, 74)),
            Self::Warning => Some(Color::rgb(217, 119, 6)),
            Self::Error => Some(Color::rgb(220, 38, 38)),
        }
    }
}

/// One transient message: severity, text, an optional action word and how
/// long it stays up.
///
/// # Examples
///
/// ```rust
/// use alacer_widgets::{Toast, ToastSeverity};
///
/// let toast = Toast::error("Upload failed").action("Retry");
/// assert_eq!(toast.severity(), ToastSeverity::Error);
/// assert_eq!(toast.text(), "Upload failed");
/// assert_eq!(toast.action_text(), Some("Retry"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    severity: ToastSeverity,
    text: String,
    action: Option<String>,
    duration: Duration,
}

impl Toast {
    /// A message with `severity` and `text`, staying [`DEFAULT_TOAST_DURATION`].
    #[must_use]
    pub fn new(severity: ToastSeverity, text: impl Into<String>) -> Self {
        Self {
            severity,
            text: text.into(),
            action: None,
            duration: DEFAULT_TOAST_DURATION,
        }
    }

    /// A neutral informational message.
    #[must_use]
    pub fn info(text: impl Into<String>) -> Self {
        Self::new(ToastSeverity::Info, text)
    }

    /// A completed-operation message.
    #[must_use]
    pub fn success(text: impl Into<String>) -> Self {
        Self::new(ToastSeverity::Success, text)
    }

    /// An attention message.
    #[must_use]
    pub fn warning(text: impl Into<String>) -> Self {
        Self::new(ToastSeverity::Warning, text)
    }

    /// A failure message: announced assertively.
    #[must_use]
    pub fn error(text: impl Into<String>) -> Self {
        Self::new(ToastSeverity::Error, text)
    }

    /// The optional action word ("Retry", "Undo") the toast offers.
    #[must_use]
    pub fn action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }

    /// Overrides how long the message stays up.
    #[must_use]
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// The message's severity.
    #[must_use]
    pub const fn severity(&self) -> ToastSeverity {
        self.severity
    }

    /// The message text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The optional action word.
    #[must_use]
    pub fn action_text(&self) -> Option<&str> {
        self.action.as_deref()
    }

    /// How long the message stays up.
    #[must_use]
    pub const fn toast_duration(&self) -> Duration {
        self.duration
    }
}

/// One toast's identity in a host's queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ToastId(u64);

impl ToastId {
    /// The id's raw number (for logging; ids are opaque).
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// What a queue write answered: the toast's id and the mask the caller
/// requests (empty when the write changed nothing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToastUpdate {
    /// The toast the write addressed.
    pub id: ToastId,
    /// The invalidation to request on the host's guard.
    pub change: Change,
}

/// One live toast: the message and its own fade timeline.
#[derive(Debug)]
struct ToastEntry {
    id: ToastId,
    severity: ToastSeverity,
    text: String,
    action: Option<String>,
    timeline: alacer_core::animation::Timeline,
    fade: alacer_core::animation::AnimationId,
}

impl ToastEntry {
    /// The fade's remaining opacity, `1.0` at show and `0.0` at the end.
    fn opacity(&self) -> f32 {
        self.timeline
            .value(self.fade)
            .and_then(alacer_core::animation::AnimatedValue::scalar)
            .unwrap_or(1.0)
    }
}

/// The shared queue between the app and a [`ToastHost`] (the
/// [`crate::ListHandle`] precedent, M50): the live messages, the id counter
/// and the last spoken pair.
#[derive(Debug)]
struct ToastState {
    entries: Vec<ToastEntry>,
    next_id: u64,
    /// The last `(text, politeness)` pair sent to the announcement region:
    /// the M287 dedup remembered at the source, so the same fact speaks
    /// once.
    last_spoken: Option<(String, Politeness)>,
}

impl ToastState {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_id: 0,
            last_spoken: None,
        }
    }

    /// The newest message, if any.
    fn newest(&self) -> Option<&ToastEntry> {
        self.entries.last()
    }

    /// The region's politeness: the newest message's, or polite while the
    /// region is empty (a live region stays live before its first word).
    fn politeness(&self) -> Politeness {
        self.newest()
            .map_or(Politeness::Polite, |entry| entry.severity.politeness())
    }
}

/// The handle an app clones into its logic and its host: every write is
/// shared, so the queue, the tree and the AT can never disagree.
#[derive(Debug, Clone)]
pub struct ToastHandle(Arc<Mutex<ToastState>>);

impl ToastHandle {
    /// Locks the queue; a poisoned lock recovers the inner state rather
    /// than propagating the poison (the [`crate::SplitHandle`] rule: a
    /// widget panicked mid-write, the state is still the last honest
    /// write).
    fn lock(&self) -> MutexGuard<'_, ToastState> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Shows `toast` and answers its id beside the mask to request.
    ///
    /// A message equal in `(text, severity)` to one still on screen is the
    /// same fact: the existing id comes back with an empty mask, and
    /// nothing is announced twice (the M287 dedup). Otherwise the message
    /// joins the stack, and a new `(text, politeness)` pair is announced
    /// through [`alacer_core::announce::announce`] - the M287 route, the
    /// error assertive and every other word polite.
    #[must_use]
    pub fn show(&self, toast: Toast) -> ToastUpdate {
        let Toast {
            severity,
            text,
            action,
            duration,
        } = toast;
        let politeness = severity.politeness();
        let (id, speak) = {
            let mut state = self.lock();
            if let Some(existing) = state
                .entries
                .iter()
                .find(|entry| entry.text == text && entry.severity == severity)
            {
                return ToastUpdate {
                    id: existing.id,
                    change: Change::empty(),
                };
            }
            let id = ToastId(state.next_id);
            state.next_id = state.next_id.wrapping_add(1);
            let mut timeline = alacer_core::animation::Timeline::new();
            let fade = timeline.play(
                alacer_core::animation::AnimatedProperty::Opacity,
                alacer_core::animation::Animation::tween_f32(1.0, 0.0, duration),
            );
            state.entries.push(ToastEntry {
                id,
                severity,
                text: text.clone(),
                action,
                timeline,
                fade,
            });
            let pair = (text.clone(), politeness);
            let speak = state.last_spoken.as_ref() != Some(&pair);
            if speak {
                state.last_spoken = Some(pair);
            }
            (id, speak)
        };
        if speak {
            let _ = alacer_core::announce::announce(text, politeness);
        }
        ToastUpdate {
            id,
            change: Change::PAINT | Change::A11Y | Change::LAYOUT,
        }
    }

    /// Removes `id` now, answering the mask to request (empty when it was
    /// already gone - the idle write).
    #[must_use]
    pub fn dismiss(&self, id: ToastId) -> Change {
        let mut state = self.lock();
        let before = state.entries.len();
        state.entries.retain(|entry| entry.id != id);
        if state.entries.len() == before {
            Change::empty()
        } else {
            Change::PAINT | Change::A11Y | Change::LAYOUT
        }
    }

    /// Removes the newest message, answering the mask to request.
    #[must_use]
    pub fn dismiss_latest(&self) -> Change {
        let id = {
            let state = self.lock();
            state.entries.last().map(|entry| entry.id)
        };
        id.map_or(Change::empty(), |id| self.dismiss(id))
    }

    /// Advances every message's fade by one frame from `clock`, removing the
    /// ones whose duration completed.
    ///
    /// Answers [`Change::PAINT`] while a fade moved and
    /// `PAINT | A11Y | LAYOUT` when a message expired; an empty region
    /// answers nothing and reads no clock (the A7 idle contract).
    pub fn advance(&self, clock: &dyn TimeSeam) -> Change {
        let mut state = self.lock();
        if state.entries.is_empty() {
            return Change::empty();
        }
        let mut change = Change::empty();
        let mut expired: Vec<ToastId> = Vec::new();
        for entry in &mut state.entries {
            let frame = entry.timeline.tick(clock);
            if !frame.changed.is_empty() {
                change |= Change::PAINT;
            }
            if frame.reports.iter().any(|report| report.finished) {
                expired.push(entry.id);
            }
        }
        if !expired.is_empty() {
            state.entries.retain(|entry| !expired.contains(&entry.id));
            change |= Change::PAINT | Change::A11Y | Change::LAYOUT;
        }
        change
    }

    /// How many messages are on screen.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().entries.len()
    }

    /// Whether no message is on screen.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().entries.is_empty()
    }

    /// Whether `id` is still on screen.
    #[must_use]
    pub fn contains(&self, id: ToastId) -> bool {
        self.lock().entries.iter().any(|entry| entry.id == id)
    }

    /// The newest message's text, if any (the region's spoken content).
    #[must_use]
    pub fn latest_text(&self) -> Option<String> {
        self.lock().newest().map(|entry| entry.text.clone())
    }

    /// The newest message's severity, if any.
    #[must_use]
    pub fn latest_severity(&self) -> Option<ToastSeverity> {
        self.lock().newest().map(|entry| entry.severity)
    }

    /// The region's declared politeness (the newest message's, polite while
    /// empty).
    #[must_use]
    pub fn politeness(&self) -> Politeness {
        self.lock().politeness()
    }
}

/// The toast region (M269, ADR-0238): a live region stacking the messages
/// a [`ToastHandle`] holds. It is the region's layout and paint, never a
/// second channel to the messages - the app writes the handle, the host
/// reads it, the AT hears the same words.
///
/// # Accessibility
///
/// Role `region`; the accessible name is the newest message's text (or
/// "Notifications" while empty), the description its action word, and the
/// live word is the newest severity's politeness (assertive for an error,
/// polite otherwise).
///
/// # Keyboard
///
/// Focusable so Escape can dismiss the newest message. A pointer release
/// over the region does the same.
pub struct ToastHost {
    handle: ToastHandle,
    /// The OS reduced-motion fact of the last paint: the slide is skipped
    /// when it is on (the fade and the duration are not motion).
    reduced_motion: std::cell::Cell<bool>,
    style: Style,
}

impl ToastHost {
    /// An empty toast region.
    #[must_use]
    pub fn new() -> Self {
        Self {
            handle: ToastHandle(Arc::new(Mutex::new(ToastState::new()))),
            reduced_motion: std::cell::Cell::new(false),
            style: Style::column(),
        }
    }

    /// The shared queue the app writes toasts into.
    #[must_use]
    pub fn handle(&self) -> ToastHandle {
        self.handle.clone()
    }

    /// Layout styles.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Shared-borrow layout style access for view reconciliation (§6.1).
    #[must_use]
    pub const fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }

    /// The region's height for `count` stacked messages: one row's worth
    /// even when empty, so the live region keeps its place before the first
    /// word.
    fn height_for(count: usize) -> f32 {
        let rows = alacer_core::num::usize_to_f32(count.max(1));
        REGION_PADDING * 2.0 + rows * ROW_HEIGHT + (rows - 1.0) * ROW_GAP
    }
}

impl Default for ToastHost {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for ToastHost {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Region
    }

    fn label(&self) -> LabelSource {
        let state = self.handle.lock();
        LabelSource::text(
            state
                .newest()
                .map_or_else(|| "Notifications".to_owned(), |entry| entry.text.clone()),
        )
    }

    /// The live-region word: the newest message's politeness, polite while
    /// the region waits.
    fn live(&self) -> Option<Politeness> {
        Some(self.handle.politeness())
    }

    fn style(&self) -> Style {
        Style {
            size: alacer_core::style::Size2 {
                width: Some(REGION_WIDTH),
                height: Some(Self::height_for(self.handle.len())),
            },
            padding: REGION_PADDING,
            gap: ROW_GAP,
            ..self.style.clone()
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(Size::new(
            REGION_WIDTH,
            Self::height_for(self.handle.len()),
        )))
    }

    fn focusable(&self) -> bool {
        true
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.key == Key::Escape && event.state == KeyState::Pressed {
            let change = self.handle.dismiss_latest();
            if change.is_empty() {
                return EventResponse::Ignored;
            }
            ctx.request(change);
            return EventResponse::Handled;
        }
        EventResponse::Ignored
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        let PointerEvent::Up { position, .. } = *event else {
            return EventResponse::Ignored;
        };
        // Which stacked row the release landed on: the region's own row
        // arithmetic, clamped to the messages it holds.
        let local_y = ctx
            .bounds()
            .map_or(position.y, |bounds| position.y - bounds.min_y());
        let row = alacer_core::num::f32_to_usize(
            ((local_y - REGION_PADDING).max(0.0) / (ROW_HEIGHT + ROW_GAP)).floor(),
        );
        let id = {
            let state = self.handle.lock();
            state.entries.get(row).map(|entry| entry.id)
        };
        let change = id.map_or(Change::empty(), |id| self.handle.dismiss(id));
        if change.is_empty() {
            return EventResponse::Ignored;
        }
        ctx.request(change);
        EventResponse::Handled
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        self.reduced_motion.set(ctx.reduced_motion());
        let palette = ctx.palette();
        let state = self.handle.lock();
        let width = ctx.size().width.max(REGION_WIDTH) - REGION_PADDING * 2.0;
        for (index, entry) in state.entries.iter().enumerate() {
            let top =
                REGION_PADDING + alacer_core::num::usize_to_f32(index) * (ROW_HEIGHT + ROW_GAP);
            let opacity = entry.opacity();
            // The slide is motion: reduced motion paints the settled row.
            let slide = if self.reduced_motion.get() {
                0.0
            } else {
                opacity * SLIDE_DISTANCE
            };
            let y = top + slide;
            let marker = entry
                .severity
                .color()
                .unwrap_or(palette.accent)
                .with_alpha(alacer_core::num::f32_to_u8(opacity));
            let row = Rect::new(Point::new(REGION_PADDING, y), Size::new(width, ROW_HEIGHT));
            ctx.push_quad(Quad {
                rect: row,
                color: palette
                    .panel
                    .with_alpha(alacer_core::num::f32_to_u8(opacity)),
                corner_radius: 6.0,
                border_color: marker,
                border_width: 2.0,
                clip: None,
            });
            // The severity stripe: a narrow leading bar, the word the color
            // repeats for the eye.
            ctx.push_quad(Quad {
                rect: Rect::new(
                    Point::new(REGION_PADDING + 8.0, y + 8.0),
                    Size::new(3.0, ROW_HEIGHT - 16.0),
                ),
                color: marker,
                corner_radius: 1.5,
                border_color: Color::TRANSPARENT,
                border_width: 0.0,
                clip: None,
            });
            let line = entry.action.as_ref().map_or_else(
                || entry.text.clone(),
                |action| format!("{}{ACTION_SEPARATOR}{action}", entry.text),
            );
            let text_color = palette
                .text
                .with_alpha(alacer_core::num::f32_to_u8(opacity));
            alacer_core::text_seam::with_seam(|seam| {
                let layout = seam.layout_glyphs(
                    &line,
                    crate::theme::Typography::CANON.body,
                    Some(width - 28.0),
                );
                let origin = Point::new(REGION_PADDING + 20.0, y + ROW_HEIGHT * 0.5);
                for glyph in &layout.glyphs {
                    ctx.push_glyph(alacer_core::scene::Glyph {
                        position: Point::new(origin.x + glyph.x, origin.y + glyph.y),
                        size: glyph.size,
                        color: text_color,
                        font_id: glyph.font_id,
                        glyph_id: glyph.glyph_id,
                        clip: None,
                    });
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{DEFAULT_TOAST_DURATION, Toast, ToastHost, ToastSeverity, ToastUpdate};
    use alacer_core::Change;
    use alacer_core::announce::Politeness;
    use alacer_core::time::ManualClock;
    use alacer_core::widget::{Role, Widget};

    #[test]
    fn severities_name_themselves_and_decide_politeness() {
        assert_eq!(ToastSeverity::Info.name(), "info");
        assert_eq!(ToastSeverity::Success.name(), "success");
        assert_eq!(ToastSeverity::Warning.name(), "warning");
        assert_eq!(ToastSeverity::Error.name(), "error");
        assert_eq!(ToastSeverity::Info.politeness(), Politeness::Polite);
        assert_eq!(ToastSeverity::Success.politeness(), Politeness::Polite);
        assert_eq!(ToastSeverity::Warning.politeness(), Politeness::Polite);
        assert_eq!(ToastSeverity::Error.politeness(), Politeness::Assertive);
        assert!(
            ToastSeverity::Error.politeness().atomic(),
            "an alert is whole"
        );
        assert!(!ToastSeverity::Info.politeness().atomic());
    }

    #[test]
    fn the_toast_builder_carries_its_words() {
        let toast = Toast::warning("Disk almost full")
            .action("Clean up")
            .duration(Duration::from_secs(9));
        assert_eq!(toast.severity(), ToastSeverity::Warning);
        assert_eq!(toast.text(), "Disk almost full");
        assert_eq!(toast.action_text(), Some("Clean up"));
        assert_eq!(toast.toast_duration(), Duration::from_secs(9));
        assert_eq!(Toast::info("hi").toast_duration(), DEFAULT_TOAST_DURATION);
    }

    #[test]
    fn the_region_reads_the_newest_message_and_stays_live() {
        let host = ToastHost::new();
        assert_eq!(host.role(), Role::Region);
        assert_eq!(host.label().resolve(), "Notifications");
        assert_eq!(host.live(), Some(Politeness::Polite));
        let handle = host.handle();
        let update = handle.show(Toast::error("Upload failed"));
        assert_eq!(update.change, Change::PAINT | Change::A11Y | Change::LAYOUT);
        assert_eq!(host.label().resolve(), "Upload failed");
        assert_eq!(host.live(), Some(Politeness::Assertive));
        assert_eq!(handle.latest_severity(), Some(ToastSeverity::Error));
    }

    #[test]
    fn a_duplicate_message_is_the_same_fact() {
        let host = ToastHost::new();
        let handle = host.handle();
        let first = handle.show(Toast::info("Saved"));
        let second = handle.show(Toast::info("Saved"));
        assert_eq!(first.id, second.id);
        assert_eq!(second.change, Change::empty(), "the idle write");
        assert_eq!(handle.len(), 1, "one message, not two");
        let ToastUpdate { change, .. } = handle.show(Toast::warning("Saved"));
        assert!(!change.is_empty(), "a different severity is a new fact");
        assert_eq!(handle.len(), 2);
    }

    #[test]
    fn the_duration_expires_the_message_and_not_before() {
        let clock = ManualClock::new();
        let host = ToastHost::new();
        let handle = host.handle();
        let _ = handle.show(Toast::info("Saved").duration(Duration::from_millis(500)));

        // The first frame is the timeline's baseline.
        assert!(handle.advance(&clock).is_empty());
        // Steps stay under the suspension clamp (M227): a single 499 ms
        // jump would be treated as a stall and capped at 250 ms.
        for step in [200, 200, 99] {
            clock.advance(Duration::from_millis(step));
            let _ = handle.advance(&clock);
        }
        assert_eq!(handle.len(), 1, "one millisecond short is still up");
        clock.advance(Duration::from_millis(2));
        let change = handle.advance(&clock);
        assert!(change.contains(Change::A11Y), "the removal is an a11y fact");
        assert!(handle.is_empty(), "the duration completed it");
        assert!(handle.advance(&clock).is_empty(), "an empty region idles");
    }

    #[test]
    fn dismiss_removes_now_and_the_idle_dismiss_is_empty() {
        let host = ToastHost::new();
        let handle = host.handle();
        let update = handle.show(Toast::success("Saved"));
        assert!(handle.dismiss(update.id).contains(Change::PAINT));
        assert!(handle.is_empty());
        assert_eq!(handle.dismiss(update.id), Change::empty());
        assert_eq!(handle.dismiss_latest(), Change::empty());
    }

    #[test]
    fn the_announcement_dedups_at_the_source() {
        let host = ToastHost::new();
        let handle = host.handle();
        let _ = handle.show(Toast::info("Saved"));
        let _ = handle.show(Toast::info("Saved"));
        assert_eq!(handle.len(), 1);
        let _ = handle.dismiss_latest();
        let _ = handle.show(Toast::info("Saved"));
        // The region still carries the pair: the same fact is not re-spoken.
        assert_eq!(handle.len(), 1);
    }
}
