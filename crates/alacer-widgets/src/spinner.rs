//! The busy spinner (M269, ADR-0238): an indeterminate progress indicator
//! whose motion is the M251 timeline's, never ad-hoc frame math.
//!
//! "Something is happening but I cannot say how far" was a vocabulary
//! hole: an app waiting on a request reached for a [`crate::Progress`] it
//! had no value for (a bounded report with nothing to report lies), or for
//! a bare [`crate::Label`] saying "Loading…" (the AT reads text, never the
//! busy fact). [`Role::ProgressIndicator`] is the indeterminate report's
//! honest word, and the busy tier ([`Widget::busy`]) is the subtree fact
//! that says "hold what you would announce until this settles".
//!
//! # The idle contract (A7)
//!
//! [`Spinner::advance`] is the app's frame door: it advances one M251
//! [`Timeline`] frame and answers exactly the mask the motion asked for
//! ([`Change::PAINT`] while the turn moved, nothing otherwise). A spinner
//! that is hidden ([`Spinner::set_visible`]), not busy
//! ([`Spinner::set_busy`]) or under reduced motion answers nothing and
//! advances no clock: no perpetual repaint unless the indicator is
//! visible and animating. The app requests the answered mask; a widget
//! never touches the pipeline (axiom A1).
//!
//! # Reduced motion
//!
//! The OS fact arrives through [`PaintCtx::reduced_motion`] on the last
//! paint ([`Spinner::paint`] records it), and a reduced-motion spinner is
//! static: [`Spinner::advance`] answers nothing and holds the angle at
//! zero. The busy word stays true - the AT still hears "busy", it simply
//! sees no motion.

use std::cell::Cell;
use std::time::Duration;

use alacer_core::Change;
use alacer_core::animation::{AnimatedProperty, AnimatedValue, Animation, AnimationId, Timeline};
use alacer_core::color::Color;
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::scene::{PaintCtx, Quad};
use alacer_core::style::{MeasureSpec, Style};
use alacer_core::time::TimeSeam;
use alacer_core::widget::{LabelSource, Role, Widget};

/// One full turn of the indicator.
const TURN: Duration = Duration::from_millis(900);
/// The number of dots the ring is drawn from.
const DOTS: usize = 8;
/// The default indicator extent, in logical pixels.
const DEFAULT_SIZE: f32 = 20.0;
/// The dot radius as a fraction of the indicator's extent.
const DOT_RADIUS: f32 = 0.09;

/// The indeterminate busy indicator (M269, ADR-0238): a ring of dots whose
/// leading brightness turns through the M251 timeline.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::Spinner;
///
/// let spinner = Spinner::new("Loading");
/// assert_eq!(spinner.role(), Role::ProgressIndicator);
/// assert_eq!(spinner.label().resolve(), "Loading");
/// assert!(spinner.busy(), "the indeterminate report declares the busy word");
/// ```
///
/// # Accessibility
///
/// Role `progress_indicator`; the accessible name is the app's busy word
/// ("Loading"). It reports no value (the report is indeterminate) and
/// declares the busy state while it is visible and busy.
///
/// # Keyboard
///
/// None: it is not focusable.
pub struct Spinner {
    name: String,
    timeline: Timeline,
    turn: Option<AnimationId>,
    angle: f32,
    visible: bool,
    busy: bool,
    /// The OS reduced-motion fact of the last paint (the paint pass resolves
    /// it once per frame; the frame door reads the recorded value).
    reduced_motion: Cell<bool>,
    color: Option<Color>,
    size: f32,
    style: Style,
}

impl Spinner {
    /// A spinner labeled `name` (the busy word the AT announces), turning
    /// until the app hides it.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            timeline: Timeline::new(),
            turn: None,
            angle: 0.0,
            visible: true,
            busy: true,
            reduced_motion: Cell::new(false),
            color: None,
            size: DEFAULT_SIZE,
            style: Style::default(),
        }
    }

    /// The indicator's extent in logical pixels (the ring's diameter).
    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0.0 {
            self.size = size;
        }
        self
    }

    /// The dot color. Without it the ring borrows the theme's accent role
    /// at paint time (ADR-0079).
    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Layout styles.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// The current turn, in radians (test introspection: the timeline's
    /// sampled value).
    #[must_use]
    pub fn angle(&self) -> f32 {
        self.angle
    }

    /// Whether the indicator is visible (and therefore may animate).
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Whether the indicator declares the busy word.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Shows or hides the indicator. Hiding pauses the turn (the timeline is
    /// cleared, so showing again starts a fresh baseline); answers whether
    /// the flag moved - the caller requests `PAINT | A11Y` only on `true`
    /// (the idle-frame property, M21).
    pub fn set_visible(&mut self, visible: bool) -> bool {
        if self.visible == visible {
            return false;
        }
        self.visible = visible;
        if !visible {
            self.pause();
        }
        true
    }

    /// Declares or clears the busy word. Clearing pauses the turn; answers
    /// whether the flag moved (the caller requests `PAINT | A11Y`).
    pub fn set_busy(&mut self, busy: bool) -> bool {
        if self.busy == busy {
            return false;
        }
        self.busy = busy;
        if !busy {
            self.pause();
        }
        true
    }

    /// Replaces the accessible name in place (view reconciliation).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Replaces the indicator's extent in place; a non-positive or
    /// non-finite ask is refused (the builder's own rule).
    pub fn set_size(&mut self, size: f32) {
        if size.is_finite() && size > 0.0 {
            self.size = size;
        }
    }

    /// Stops the turn and forgets its baseline: the next visible, busy,
    /// motion-allowed frame starts from zero.
    fn pause(&mut self) {
        self.timeline = Timeline::new();
        self.turn = None;
        self.angle = 0.0;
    }

    /// Advances one frame of the turn and answers the mask the motion asks
    /// for: [`Change::PAINT`] while the visible, busy, motion-allowed
    /// indicator moved, nothing otherwise (the idle contract, A7).
    ///
    /// The app calls this once per frame and requests the answer on the
    /// widget's guard - the M251 timeline is the only motion driver, and
    /// the widget never touches the pipeline itself (axiom A1).
    pub fn advance(&mut self, clock: &dyn TimeSeam) -> Change {
        if !self.visible || !self.busy {
            return Change::empty();
        }
        if self.reduced_motion.get() {
            // Static: no intermediate frame is ever sampled, and the busy
            // word stays the a11y fact it was.
            self.pause();
            return Change::empty();
        }
        let id = if let Some(id) = self.turn {
            id
        } else {
            let id = self.timeline.play(
                AnimatedProperty::Transform,
                Animation::tween_f32(0.0, std::f32::consts::TAU, TURN),
            );
            self.turn = Some(id);
            id
        };
        let frame = self.timeline.tick(clock);
        let mut change = Change::empty();
        if frame.changed.contains(Change::PAINT) {
            if let Some(AnimatedValue::Scalar(angle)) = self.timeline.value(id) {
                self.angle = angle;
            }
            change |= Change::PAINT;
        }
        if frame
            .reports
            .iter()
            .any(|report| report.id == id && report.finished)
        {
            // The turn completed: the next frame replays from zero. The
            // angle at a full turn is the angle at zero, so the paint is
            // continuous.
            self.timeline = Timeline::new();
            self.turn = None;
        }
        change
    }

    /// Paints the ring: eight dots around the centre, the leading dot at
    /// [`Self::angle`] brightest.
    fn paint_ring(&self, ctx: &mut PaintCtx<'_>) {
        let extent = ctx.size().width.min(ctx.size().height).max(self.size);
        let center = Point::new(extent * 0.5, extent * 0.5);
        let orbit = extent * 0.5 - extent * DOT_RADIUS;
        let radius = (extent * DOT_RADIUS).max(1.0);
        let palette = ctx.palette();
        let color = self.color.unwrap_or(palette.accent);
        for index in 0..DOTS {
            let phase = alacer_core::num::usize_to_f32(index)
                / alacer_core::num::usize_to_f32(DOTS)
                * std::f32::consts::TAU;
            let alpha = ((phase - self.angle).cos() * 0.5 + 0.5).clamp(0.0, 1.0);
            let position = Point::new(
                center.x + orbit * phase.sin(),
                center.y - orbit * phase.cos(),
            );
            ctx.push_quad(Quad {
                rect: Rect::new(
                    Point::new(position.x - radius, position.y - radius),
                    Size::new(radius * 2.0, radius * 2.0),
                ),
                color: color.with_alpha(alacer_core::num::f32_to_u8(alpha * 0.9 + 0.1)),
                corner_radius: radius,
                border_color: Color::TRANSPARENT,
                border_width: 0.0,
                clip: None,
            });
        }
    }
}

impl Widget for Spinner {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::ProgressIndicator
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        Style {
            size: alacer_core::style::Size2 {
                width: Some(self.size),
                height: Some(self.size),
            },
            ..self.style.clone()
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(Size::new(self.size, self.size)))
    }

    /// The busy word: the indeterminate report's subtree fact while it is
    /// visible and busy. The a11y sink maps it to AccessKit's `Busy`
    /// property (ARIA's `aria-busy`).
    fn busy(&self) -> bool {
        self.visible && self.busy
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        // Record the OS fact: the frame door ([`Spinner::advance`]) reads it
        // after this paint, the paint pass resolving it once per frame.
        self.reduced_motion.set(ctx.reduced_motion());
        self.paint_ring(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::{DOTS, Spinner};
    use alacer_core::Change;
    use alacer_core::time::ManualClock;
    use alacer_core::widget::{Role, Widget};

    #[test]
    fn role_name_and_busy_word_satisfy_the_contract() {
        let spinner = Spinner::new("Loading");
        assert_eq!(spinner.role(), Role::ProgressIndicator);
        assert_eq!(spinner.role().name(), "progress_indicator");
        assert_eq!(spinner.label().resolve(), "Loading");
        assert!(spinner.role().requires_name());
        assert!(spinner.busy(), "the indeterminate report declares busy");
        assert!(!spinner.focusable(), "a report holds no focus");
        assert_eq!(Widget::value(&spinner), None, "indeterminate: no value");
        assert_eq!(DOTS, 8);
    }

    #[test]
    fn the_turn_requests_paint_only_while_visible_and_animating() {
        let clock = ManualClock::new();
        let mut spinner = Spinner::new("Loading");

        // The first frame establishes the baseline: nothing moved yet.
        assert!(spinner.advance(&clock).is_empty());
        clock.advance(std::time::Duration::from_millis(16));
        assert_eq!(spinner.advance(&clock), Change::PAINT);

        // Hidden: paused, no mask, no clock read.
        assert!(spinner.set_visible(false));
        clock.advance(std::time::Duration::from_millis(16));
        assert!(spinner.advance(&clock).is_empty());
        assert!(!spinner.busy(), "hidden is not the busy word");

        // Shown again: a fresh baseline, then the turn resumes.
        assert!(spinner.set_visible(true));
        assert!(spinner.advance(&clock).is_empty(), "the baseline");
        clock.advance(std::time::Duration::from_millis(16));
        assert_eq!(spinner.advance(&clock), Change::PAINT);
    }

    #[test]
    fn reduced_motion_is_static_and_keeps_the_busy_word() {
        let clock = ManualClock::new();
        let mut spinner = Spinner::new("Loading");
        spinner.reduced_motion.set(true);
        clock.advance(std::time::Duration::from_millis(16));
        assert!(spinner.advance(&clock).is_empty(), "no motion");
        assert_eq!(spinner.angle(), 0.0, "the angle never leaves zero");
        clock.advance(std::time::Duration::from_millis(500));
        assert!(spinner.advance(&clock).is_empty(), "still no motion");
        assert_eq!(spinner.angle(), 0.0);
        assert!(spinner.busy(), "the busy word stays the a11y fact");
    }

    #[test]
    fn the_idle_writes_are_no_ops() {
        let mut spinner = Spinner::new("Loading");
        assert!(!spinner.set_visible(true), "already visible");
        assert!(!spinner.set_busy(true), "already busy");
        assert!(spinner.set_busy(false));
        assert!(!spinner.busy(), "the cleared word is the a11y absence");
    }
}
