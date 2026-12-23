//! The animation timeline: tweens, springs and easings advanced by the
//! time seam, each requesting exactly the invalidation it changes.
//!
//! The framework already has the two pieces an animation needs and
//! nothing else: a monotonic clock behind [`crate::time::TimeSeam`]
//! (ADR-0107) and one invalidation currency, [`Change`] (A1). This
//! module is the composition between them, deliberately small
//! (ADR-0206, the A2 audit):
//!
//! - [`Easing`] shapes normalized progress ([`Easing::Linear`],
//!   [`Easing::EaseInCubic`], [`Easing::EaseOutCubic`],
//!   [`Easing::EaseInOutCubic`]).
//! - [`Tween`] interpolates a value ([`Lerp`]: `f32` and
//!   [`Color`]) from one endpoint to another over a duration.
//! - [`Spring`] is a critically damped spring with a closed form:
//!   its position is a pure function of elapsed time, so a frame rate
//!   never changes the trajectory.
//! - [`Timeline`] owns the running animations, reads the installed
//!   clock once per frame, and reports the mask each animation asks
//!   for.
//!
//! # The timeline contract
//!
//! One [`Timeline::tick`] is one frame:
//!
//! 1. The clock is read once; the frame's delta is the difference from
//!    the previous read (the first read establishes the baseline and
//!    advances nothing).
//! 2. Every running animation advances by that delta and samples its
//!    value.
//! 3. An animation reports its property's mask
//!    ([`AnimatedProperty::mask`]) only on a frame where its value
//!    changed; a finished animation reports nothing and requests
//!    nothing on every later frame (the idle contract, A7).
//! 4. The frame's [`TimelineFrame::changed`] is the union of those
//!    masks - exactly the invalidation the frame asks the pipeline for.
//!
//! # The reduced-motion policy
//!
//! When [`Timeline::set_reduced_motion`] is on - the OS fact
//! [`crate::settings::SettingSeam::reduced_motion`] resolved once per
//! frame, the same fact a widget reads as
//! [`crate::scene::PaintCtx::reduced_motion`] - the next tick completes
//! every running animation immediately: it jumps to the animation's end
//! value, requests that property's mask once, and then idles. No
//! intermediate frame is ever painted, so the motion is skipped, not
//! merely slowed.
//!
//! ```text
//! use alacer_core::animation::{AnimatedProperty, Animation, Timeline};
//! use alacer_core::time::ManualClock;
//!
//! let clock = ManualClock::new();
//! let mut timeline = Timeline::new();
//! let id = timeline.play(
//!     AnimatedProperty::Color,
//!     Animation::tween_f32(0.0, 1.0, std::time::Duration::from_millis(100)),
//! );
//! let _ = timeline.tick(&clock); // baseline
//! clock.advance(std::time::Duration::from_millis(50));
//! let frame = timeline.tick(&clock);
//! assert_eq!(frame.changed, alacer_core::Change::PAINT);
//! clock.advance(std::time::Duration::from_millis(50));
//! let _ = timeline.tick(&clock);
//! assert!(timeline.is_idle());
//! assert_eq!(
//!     timeline.value(id),
//!     Some(alacer_core::animation::AnimatedValue::Scalar(1.0))
//! );
//! ```

use std::time::Duration;

use crate::color::Color;
use crate::mask::Change;
use crate::num::{f32_to_u8, u64_to_f32};
use crate::time::TimeSeam;

/// The frame's duration in nanoseconds, the seam's own unit.
fn duration_nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// Elapsed nanoseconds as seconds, the spring's unit.
fn elapsed_seconds(elapsed_nanos: u64) -> f32 {
    u64_to_f32(elapsed_nanos) / 1_000_000_000.0
}

/// A value a [`Tween`] can interpolate.
pub trait Lerp: Copy {
    /// Interpolates from `self` (at `t = 0`) toward `to` (at `t = 1`).
    /// `t` is clamped to `0.0..=1.0`.
    #[must_use]
    fn lerp(self, to: Self, t: f32) -> Self;
}

impl Lerp for f32 {
    fn lerp(self, to: Self, t: f32) -> Self {
        self + (to - self) * t.clamp(0.0, 1.0)
    }
}

impl Lerp for Color {
    fn lerp(self, to: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let channel = |from: u8, to: u8| f32::from(from) + (f32::from(to) - f32::from(from)) * t;
        Color::new(
            f32_to_u8(channel(self.r, to.r)),
            f32_to_u8(channel(self.g, to.g)),
            f32_to_u8(channel(self.b, to.b)),
            f32_to_u8(channel(self.a, to.a)),
        )
    }
}

/// The progress curve a [`Tween`] rides.
///
/// Every easing maps `0.0` to `0.0` and `1.0` to `1.0` exactly, so a
/// tween's endpoints are its endpoints whatever curve it rides; the
/// clamp is total, an out-of-range `t` answers the nearest endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Easing {
    /// Constant speed: `t`.
    #[default]
    Linear,
    /// Slow start: `t³`.
    EaseInCubic,
    /// Slow end: `1 − (1 − t)³`.
    EaseOutCubic,
    /// Slow at both ends: the cubic in-out curve.
    EaseInOutCubic,
}

impl Easing {
    /// Shapes normalized progress `t` (clamped to `0.0..=1.0`).
    #[must_use]
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseInCubic => t * t * t,
            Self::EaseOutCubic => {
                let inverse = 1.0 - t;
                1.0 - inverse * inverse * inverse
            }
            Self::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    let inverse = -2.0 * t + 2.0;
                    1.0 - inverse * inverse * inverse / 2.0
                }
            }
        }
    }
}

/// A timed interpolation between two values.
///
/// A zero-duration tween is finished at once: its first sample is its end
/// value. A tween is finished exactly at its duration (and after), never
/// before - the endpoint checks are exact, so `sample(duration)` is `to`
/// byte for byte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween<T> {
    /// The value at `t = 0`.
    from: T,
    /// The value at `t = 1`.
    to: T,
    /// How long the interpolation takes.
    duration_nanos: u64,
    /// The progress curve.
    easing: Easing,
}

impl<T: Lerp> Tween<T> {
    /// A linear tween from `from` to `to` over `duration`.
    #[must_use]
    pub fn new(from: T, to: T, duration: Duration) -> Self {
        Self {
            from,
            to,
            duration_nanos: duration_nanos(duration),
            easing: Easing::Linear,
        }
    }

    /// The same tween riding `easing`.
    #[must_use]
    pub fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    /// The value at `elapsed`: `from` before the start, `to` at and after
    /// the duration, the eased interpolation between.
    #[must_use]
    pub fn sample(&self, elapsed: Duration) -> T {
        let progress = self.progress(elapsed);
        if progress <= 0.0 {
            return self.from;
        }
        if progress >= 1.0 {
            return self.to;
        }
        self.from.lerp(self.to, self.easing.apply(progress))
    }

    /// Linear progress in `0.0..=1.0` (before the easing is applied).
    #[must_use]
    pub fn progress(&self, elapsed: Duration) -> f32 {
        if self.duration_nanos == 0 {
            return 1.0;
        }
        let ratio = u64_to_f32(duration_nanos(elapsed)) / u64_to_f32(self.duration_nanos);
        ratio.clamp(0.0, 1.0)
    }

    /// Whether `elapsed` has reached the duration.
    #[must_use]
    pub fn is_finished(&self, elapsed: Duration) -> bool {
        duration_nanos(elapsed) >= self.duration_nanos
    }

    /// The value at the start.
    #[must_use]
    pub fn start_value(&self) -> T {
        self.from
    }

    /// The value at the end.
    #[must_use]
    pub fn end_value(&self) -> T {
        self.to
    }
}

/// A critically damped spring, in closed form.
///
/// With displacement `d = from − to` and zero initial velocity, the
/// position at time `t` seconds and angular frequency `ω` is
///
/// ```text
/// x(t) = to + (d + ω·d·t)·e^(−ω·t)
/// ```
///
/// and its velocity is the derivative. The form is a pure function of
/// `t`: the same elapsed time answers the same position at any frame
/// rate, so a slow tick is not a different animation.
///
/// A spring is *settled* when the displacement is within
/// [`Spring::SETTLE_TOLERANCE`] and the speed within that tolerance
/// scaled by `ω` (the spring's own velocity unit). Settling is measured,
/// never assumed: a spring with a huge target or a tiny `ω` simply takes
/// longer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    /// The value at `t = 0`.
    from: f32,
    /// The target the spring pulls toward.
    to: f32,
    /// The angular frequency, radians per second.
    omega: f32,
}

impl Spring {
    /// The displacement and speed a settled spring must fall below.
    pub const SETTLE_TOLERANCE: f32 = 0.001;

    /// The angular frequency a spring uses when none is given: about
    /// two oscillations per second, settling a unit displacement in
    /// well under a second.
    pub const DEFAULT_OMEGA: f32 = 12.0;

    /// A critically damped spring from `from` to `to` at the default
    /// frequency.
    #[must_use]
    pub fn new(from: f32, to: f32) -> Self {
        Self {
            from,
            to,
            omega: Self::DEFAULT_OMEGA,
        }
    }

    /// A spring with an explicit angular frequency. A non-finite or
    /// non-positive `omega` falls back to [`Self::DEFAULT_OMEGA`] - the
    /// spring always has a frequency to pull with.
    #[must_use]
    pub fn with_omega(from: f32, to: f32, omega: f32) -> Self {
        Self {
            from,
            to,
            omega: if omega.is_finite() && omega > 0.0 {
                omega
            } else {
                Self::DEFAULT_OMEGA
            },
        }
    }

    /// The position at `elapsed`.
    #[must_use]
    pub fn sample(&self, elapsed: Duration) -> f32 {
        let seconds = elapsed_seconds(duration_nanos(elapsed));
        let displacement = self.from - self.to;
        let slope = self.omega * displacement;
        self.to + (displacement + slope * seconds) * (-self.omega * seconds).exp()
    }

    /// The velocity at `elapsed`, in units per second.
    #[must_use]
    pub fn velocity(&self, elapsed: Duration) -> f32 {
        let seconds = elapsed_seconds(duration_nanos(elapsed));
        let displacement = self.from - self.to;
        let slope = self.omega * displacement;
        (slope - self.omega * (displacement + slope * seconds)) * (-self.omega * seconds).exp()
    }

    /// Whether the spring has settled at `elapsed`: displacement within
    /// [`Self::SETTLE_TOLERANCE`] and speed within the tolerance scaled
    /// by the frequency.
    #[must_use]
    pub fn is_settled(&self, elapsed: Duration) -> bool {
        (self.sample(elapsed) - self.to).abs() <= Self::SETTLE_TOLERANCE
            && self.velocity(elapsed).abs() <= Self::SETTLE_TOLERANCE * self.omega
    }

    /// The value at the start.
    #[must_use]
    pub const fn start_value(&self) -> f32 {
        self.from
    }

    /// The value at the end: the target.
    #[must_use]
    pub const fn target(&self) -> f32 {
        self.to
    }
}

/// A sampled animation value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimatedValue {
    /// A scalar (opacity, offset, size, ...).
    Scalar(f32),
    /// A color.
    Color(Color),
}

impl AnimatedValue {
    /// The scalar, if this is one.
    #[must_use]
    pub const fn scalar(self) -> Option<f32> {
        match self {
            Self::Scalar(value) => Some(value),
            Self::Color(_) => None,
        }
    }

    /// The color, if this is one.
    #[must_use]
    pub const fn color(self) -> Option<Color> {
        match self {
            Self::Color(color) => Some(color),
            Self::Scalar(_) => None,
        }
    }
}

/// What an animation moves - the property that decides its mask.
///
/// Color, opacity and transform are paint facts (the compose tier's
/// translation is record-time coordinates, never a layout move), so they
/// request [`Change::PAINT`]. Geometry is a layout fact, so it requests
/// [`Change::LAYOUT`] (whose ancestor propagation the pipeline already
/// owns).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimatedProperty {
    /// A color: paint only.
    Color,
    /// An opacity: paint only.
    Opacity,
    /// A translation or other transform: paint only.
    Transform,
    /// A size, position or other geometry: layout.
    Geometry,
}

impl AnimatedProperty {
    /// The invalidation this property asks for while it changes.
    #[must_use]
    pub const fn mask(self) -> Change {
        match self {
            Self::Color | Self::Opacity | Self::Transform => Change::PAINT,
            Self::Geometry => Change::LAYOUT,
        }
    }
}

/// One animation: a scalar tween, a color tween, or a spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Animation {
    /// A tween over a scalar.
    Scalar(Tween<f32>),
    /// A tween over a color.
    Color(Tween<Color>),
    /// A critically damped spring.
    Spring(Spring),
}

impl Animation {
    /// A scalar tween.
    #[must_use]
    pub fn tween_f32(from: f32, to: f32, duration: Duration) -> Self {
        Self::Scalar(Tween::new(from, to, duration))
    }

    /// A color tween.
    #[must_use]
    pub fn tween_color(from: Color, to: Color, duration: Duration) -> Self {
        Self::Color(Tween::new(from, to, duration))
    }

    /// A spring.
    #[must_use]
    pub const fn spring(spring: Spring) -> Self {
        Self::Spring(spring)
    }

    /// The same animation riding `easing` (a spring ignores it: its shape
    /// is the physics, not a curve).
    #[must_use]
    pub fn with_easing(self, easing: Easing) -> Self {
        match self {
            Self::Scalar(tween) => Self::Scalar(tween.with_easing(easing)),
            Self::Color(tween) => Self::Color(tween.with_easing(easing)),
            Self::Spring(spring) => Self::Spring(spring),
        }
    }

    /// The value at `elapsed`.
    #[must_use]
    pub fn sample(&self, elapsed: Duration) -> AnimatedValue {
        match self {
            Self::Scalar(tween) => AnimatedValue::Scalar(tween.sample(elapsed)),
            Self::Color(tween) => AnimatedValue::Color(tween.sample(elapsed)),
            Self::Spring(spring) => AnimatedValue::Scalar(spring.sample(elapsed)),
        }
    }

    /// The value at the start.
    #[must_use]
    pub fn start_value(&self) -> AnimatedValue {
        match self {
            Self::Scalar(tween) => AnimatedValue::Scalar(tween.start_value()),
            Self::Color(tween) => AnimatedValue::Color(tween.start_value()),
            Self::Spring(spring) => AnimatedValue::Scalar(spring.start_value()),
        }
    }

    /// The value at the end (the tween's target, the spring's target).
    #[must_use]
    pub fn end_value(&self) -> AnimatedValue {
        match self {
            Self::Scalar(tween) => AnimatedValue::Scalar(tween.end_value()),
            Self::Color(tween) => AnimatedValue::Color(tween.end_value()),
            Self::Spring(spring) => AnimatedValue::Scalar(spring.target()),
        }
    }

    /// Whether the animation has finished at `elapsed`.
    #[must_use]
    pub fn is_finished(&self, elapsed: Duration) -> bool {
        match self {
            Self::Scalar(tween) => tween.is_finished(elapsed),
            Self::Color(tween) => tween.is_finished(elapsed),
            Self::Spring(spring) => spring.is_settled(elapsed),
        }
    }
}

/// A running animation's identity, handed back by [`Timeline::play`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnimationId(u64);

impl AnimationId {
    /// The id's raw number (for logging; ids are opaque).
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// One animation's answer for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationReport {
    /// Which animation answered.
    pub id: AnimationId,
    /// The sampled value.
    pub value: AnimatedValue,
    /// The invalidation the frame requests for it: its property's mask
    /// while the value moved, empty otherwise.
    pub mask: Change,
    /// Whether this frame finished it.
    pub finished: bool,
}

/// The largest interval one frame advances animations by (M227,
/// ADR-0271): 250 ms. A longer gap between ticks is a suspended process
/// (App Nap, a lid, a debugger), not a slow frame - the animation resumes
/// from where it was instead of jumping to its end.
pub const MAX_FRAME_DELTA_NANOS: u64 = 250_000_000;

/// The answer of one [`Timeline::tick`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimelineFrame {
    /// One report per animation whose value moved this frame, in play
    /// order.
    pub reports: Vec<AnimationReport>,
    /// The union of the reports' masks: exactly what the frame requests.
    pub changed: Change,
}

impl TimelineFrame {
    /// Whether the frame requests nothing.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.changed.is_empty()
    }

    /// Empties the frame, keeping the report vector's capacity for reuse.
    ///
    /// This is what makes [`Timeline::tick_into`] allocation-free on a warm
    /// frame: the caller owns one frame across ticks, each tick clears it and
    /// refills it without growing.
    pub fn clear(&mut self) {
        self.reports.clear();
        self.changed = Change::empty();
    }
}

/// One running animation's state.
#[derive(Debug)]
struct Entry {
    /// The id handed to the app.
    id: AnimationId,
    /// What it moves.
    property: AnimatedProperty,
    /// The motion itself.
    animation: Animation,
    /// Nanoseconds it has run for.
    elapsed_nanos: u64,
    /// The last sampled value.
    value: AnimatedValue,
    /// Whether it has finished and been reported; a done entry is never
    /// sampled again (the idle contract).
    done: bool,
}

/// The animation timeline: running animations advanced by the time seam.
#[derive(Debug, Default)]
pub struct Timeline {
    /// The next id to hand out.
    next_id: u64,
    /// The running animations, in play order.
    entries: Vec<Entry>,
    /// The previous clock read; `None` until the first tick.
    last_nanos: Option<u64>,
    /// The OS's reduced-motion fact: complete immediately when on.
    reduced_motion: bool,
}

impl Timeline {
    /// An empty timeline.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts `animation` on `property` and answers its id. The animation
    /// begins at the next tick's clock read.
    pub fn play(&mut self, property: AnimatedProperty, animation: Animation) -> AnimationId {
        let id = AnimationId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        self.entries.push(Entry {
            id,
            property,
            animation,
            elapsed_nanos: 0,
            value: animation.start_value(),
            done: false,
        });
        id
    }

    /// The last sampled value of `id`, if the timeline still holds it.
    #[must_use]
    pub fn value(&self, id: AnimationId) -> Option<AnimatedValue> {
        self.entries
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.value)
    }

    /// The OS's reduced-motion fact: when `reduced` is on, the next tick
    /// completes every running animation immediately (the policy in the
    /// module docs).
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    /// Whether reduced motion is on.
    #[must_use]
    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Whether no animation is running (an empty timeline is idle).
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.entries.iter().all(|entry| entry.done)
    }

    /// Stops every animation, keeping the id counter.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Advances one frame from the clock and answers what changed.
    ///
    /// The clock is read once. The first tick only establishes the
    /// baseline (its delta is zero); every later tick advances by the
    /// difference. Under reduced motion the frame completes instead of
    /// advancing (see the module docs).
    pub fn tick(&mut self, clock: &dyn TimeSeam) -> TimelineFrame {
        let mut frame = TimelineFrame::default();
        self.tick_into(clock, &mut frame);
        frame
    }

    /// Advances one frame into a caller-owned [`TimelineFrame`], clearing and
    /// reusing its report vector instead of allocating a new one.
    ///
    /// This is [`Self::tick`] with the frame buffer hoisted out of the loop:
    /// an app that ticks every animation frame keeps one frame and pays no
    /// allocation for the reports after the buffer's first growth. The
    /// answer is identical to `tick`'s.
    pub fn tick_into(&mut self, clock: &dyn TimeSeam, frame: &mut TimelineFrame) {
        frame.clear();
        let now = clock.now_nanos();
        // A suspended process (App Nap, a closed laptop lid, a debugger
        // stop) resumes with a huge gap. Advancing an animation by it
        // would jump it to its end and make a spring explode, so one frame
        // is at most MAX_FRAME_DELTA_NANOS: a longer gap is a suspension,
        // and the animation resumes from where it was (M227, ADR-0271).
        let delta = self
            .last_nanos
            .map_or(0, |last| now.saturating_sub(last))
            .min(MAX_FRAME_DELTA_NANOS);
        self.last_nanos = Some(now);

        for entry in &mut self.entries {
            if entry.done {
                continue;
            }
            let (value, finished) = if self.reduced_motion {
                (entry.animation.end_value(), true)
            } else {
                entry.elapsed_nanos = entry.elapsed_nanos.saturating_add(delta);
                (
                    entry
                        .animation
                        .sample(Duration::from_nanos(entry.elapsed_nanos)),
                    entry
                        .animation
                        .is_finished(Duration::from_nanos(entry.elapsed_nanos)),
                )
            };
            let mask = if value == entry.value {
                Change::empty()
            } else {
                entry.property.mask()
            };
            entry.value = value;
            entry.done = finished;
            if !mask.is_empty() {
                frame.changed |= mask;
                frame.reports.push(AnimationReport {
                    id: entry.id,
                    value,
                    mask,
                    finished,
                });
            }
        }
    }

    /// Sets the OS's reduced-motion fact and advances one frame: exactly
    /// [`Self::set_reduced_motion`] followed by [`Self::tick`].
    ///
    /// This is the fact-aware frame door: an app loop that reads
    /// `PaintCtx::reduced_motion` (or the setting seam directly) passes it
    /// here instead of remembering to set it first, so no animation can
    /// advance without consulting the fact. Under the fact every running
    /// animation completes on this frame with its one mask.
    pub fn tick_with_reduced_motion(
        &mut self,
        clock: &dyn TimeSeam,
        reduced_motion: bool,
    ) -> TimelineFrame {
        self.set_reduced_motion(reduced_motion);
        self.tick(clock)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        AnimatedProperty, AnimatedValue, Animation, Easing, Lerp, Spring, Timeline, Tween,
    };
    use crate::color::Color;
    use crate::mask::Change;
    use crate::time::ManualClock;

    #[test]
    fn easing_endpoints_are_exact() {
        for easing in [
            Easing::Linear,
            Easing::EaseInCubic,
            Easing::EaseOutCubic,
            Easing::EaseInOutCubic,
        ] {
            assert_eq!(easing.apply(0.0), 0.0, "{easing:?} starts at zero");
            assert_eq!(easing.apply(1.0), 1.0, "{easing:?} ends at one");
            assert_eq!(easing.apply(-1.0), 0.0, "{easing:?} clamps below");
            assert_eq!(easing.apply(2.0), 1.0, "{easing:?} clamps above");
        }
    }

    #[test]
    fn a_tween_reaches_its_end_at_its_duration_exactly() {
        let tween = Tween::new(0.1_f32, 0.3_f32, Duration::from_millis(100))
            .with_easing(Easing::EaseInOutCubic);
        assert_eq!(
            tween.sample(Duration::from_millis(99)),
            tween.sample(Duration::from_millis(99))
        );
        assert_ne!(tween.sample(Duration::from_millis(99)), 0.3);
        assert_eq!(
            tween.sample(Duration::from_millis(100)),
            0.3,
            "the endpoint is the endpoint, bit for bit"
        );
        assert_eq!(tween.sample(Duration::from_secs(9)), 0.3);
        assert_eq!(tween.sample(Duration::ZERO), 0.1);
    }

    #[test]
    fn a_zero_duration_tween_is_finished_at_once() {
        let tween = Tween::new(0.0_f32, 1.0_f32, Duration::ZERO);
        assert!(tween.is_finished(Duration::ZERO));
        assert_eq!(tween.sample(Duration::ZERO), 1.0);
    }

    #[test]
    fn color_lerp_hits_both_endpoints() {
        let from = Color::rgb(10, 20, 30);
        let to = Color::rgb(200, 100, 50);
        assert_eq!(from.lerp(to, 0.0), from);
        assert_eq!(from.lerp(to, 1.0), to);
        let middle = from.lerp(to, 0.5);
        assert_eq!(middle, Color::rgb(105, 60, 40));
    }

    #[test]
    fn a_spring_settles_within_its_tolerance() {
        let spring = Spring::new(0.0, 100.0);
        assert!(!spring.is_settled(Duration::from_millis(10)));
        let settled = Duration::from_secs(2);
        assert!(spring.is_settled(settled));
        assert!((spring.sample(settled) - 100.0).abs() <= Spring::SETTLE_TOLERANCE);
    }

    #[test]
    fn the_timeline_reports_the_masks_of_the_properties_it_moves() {
        let clock = ManualClock::new();
        let mut timeline = Timeline::new();
        let paint = timeline.play(
            AnimatedProperty::Transform,
            Animation::tween_f32(0.0, 10.0, Duration::from_millis(100)),
        );
        let layout = timeline.play(
            AnimatedProperty::Geometry,
            Animation::tween_f32(0.0, 10.0, Duration::from_millis(100)),
        );
        let _ = timeline.tick(&clock); // baseline
        clock.advance(Duration::from_millis(16));
        let frame = timeline.tick(&clock);
        assert_eq!(frame.changed, Change::PAINT | Change::LAYOUT);
        assert_eq!(frame.reports.len(), 2);
        assert_eq!(frame.reports[0].id, paint);
        assert_eq!(frame.reports[0].mask, Change::PAINT);
        assert_eq!(frame.reports[1].id, layout);
        assert_eq!(frame.reports[1].mask, Change::LAYOUT);
    }

    #[test]
    fn an_idle_animation_requests_nothing() {
        let clock = ManualClock::new();
        let mut timeline = Timeline::new();
        let _ = timeline.play(
            AnimatedProperty::Color,
            Animation::tween_f32(0.0, 1.0, Duration::from_millis(10)),
        );
        let _ = timeline.tick(&clock);
        clock.advance(Duration::from_millis(20));
        let frame = timeline.tick(&clock);
        assert!(
            !frame.is_idle(),
            "the finishing frame still reports its change"
        );
        assert!(timeline.is_idle());
        clock.advance(Duration::from_millis(20));
        let frame = timeline.tick(&clock);
        assert!(frame.is_idle(), "a finished animation requests nothing");
        assert_eq!(frame.reports.len(), 0);
    }

    #[test]
    fn reduced_motion_completes_immediately() {
        let clock = ManualClock::new();
        let mut timeline = Timeline::new();
        timeline.set_reduced_motion(true);
        let id = timeline.play(
            AnimatedProperty::Color,
            Animation::tween_f32(0.0, 1.0, Duration::from_secs(10)),
        );
        let frame = timeline.tick(&clock);
        assert_eq!(frame.changed, Change::PAINT);
        assert!(timeline.is_idle());
        assert_eq!(timeline.value(id), Some(AnimatedValue::Scalar(1.0)));
        let frame = timeline.tick(&clock);
        assert!(frame.is_idle());
    }

    #[test]
    fn the_fact_aware_frame_door_sets_the_fact_then_advances() {
        let clock = ManualClock::new();
        let mut timeline = Timeline::new();
        let id = timeline.play(
            AnimatedProperty::Opacity,
            Animation::tween_f32(0.0, 0.5, Duration::from_secs(10)),
        );
        let frame = timeline.tick_with_reduced_motion(&clock, true);
        assert!(timeline.reduced_motion(), "the fact landed on the timeline");
        assert_eq!(frame.changed, Change::PAINT);
        assert!(timeline.is_idle());
        assert_eq!(timeline.value(id), Some(AnimatedValue::Scalar(0.5)));

        let mut timeline = Timeline::new();
        let id = timeline.play(
            AnimatedProperty::Opacity,
            Animation::tween_f32(0.0, 0.5, Duration::from_secs(10)),
        );
        let frame = timeline.tick_with_reduced_motion(&clock, false);
        assert!(!timeline.reduced_motion());
        assert!(!timeline.is_idle(), "the motion is allowed to run");
        assert_eq!(
            frame.changed,
            Change::empty(),
            "a value at rest asks nothing"
        );
        assert_eq!(timeline.value(id), Some(AnimatedValue::Scalar(0.0)));
    }
}
