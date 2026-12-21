#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M251 exit-criteria integration tests (ADR-0206): the animation
//! timeline over the time seam.
//!
//! Five contracts, each checked here:
//!
//! - **the tween's endpoints are exact** - a tween reaches its end value
//!   exactly at its duration, never before and never a rounding short;
//! - **the spring settles within its documented tolerance** - the
//!   displacement and speed both fall under the published bound, and the
//!   settled value is the target within it;
//! - **the masks match the changed property** - `PAINT` for color,
//!   opacity and transform, `LAYOUT` for geometry, every frame;
//! - **an idle animation requests nothing** - once finished, a frame asks
//!   for no mask and reports nothing (the idle contract, A7);
//! - **reduced motion skips to the end** - the OS fact completes a
//!   running animation on the next tick, with one mask, then idles.

use std::time::Duration;

use alacer_core::Change;
use alacer_core::animation::{
    AnimatedProperty, AnimatedValue, Animation, Easing, Spring, Timeline, Tween,
};
use alacer_core::time::ManualClock;

/// The vsync the frame tests advance by: 60 Hz, the example's cadence.
const VSYNC: Duration = Duration::from_nanos(1_000_000_000 / 60);

#[test]
fn a_tween_reaches_its_end_exactly_at_its_duration() {
    let duration = Duration::from_millis(250);
    let tween = Tween::new(0.1_f32, 0.3_f32, duration).with_easing(Easing::EaseInOutCubic);

    assert_eq!(tween.sample(Duration::ZERO), 0.1, "the start is the start");
    assert_eq!(tween.progress(Duration::ZERO), 0.0);
    let just_short = duration
        .checked_sub(Duration::from_nanos(1))
        .expect("one nanosecond is less than the duration");
    assert!(
        !tween.is_finished(just_short),
        "one nanosecond short is not finished"
    );
    assert_ne!(
        tween.sample(duration / 2),
        0.3,
        "the value does not reach the end early"
    );
    assert_eq!(
        tween.sample(duration),
        0.3,
        "the end value is exact at the duration, bit for bit"
    );
    assert!(tween.is_finished(duration));
    assert_eq!(tween.progress(duration), 1.0);
    assert_eq!(
        tween.sample(Duration::from_secs(60)),
        0.3,
        "and stays there"
    );
}

#[test]
fn a_zero_duration_tween_is_finished_at_once() {
    let tween = Tween::new(0.0_f32, 1.0_f32, Duration::ZERO);
    assert!(tween.is_finished(Duration::ZERO));
    assert_eq!(tween.sample(Duration::ZERO), 1.0);
}

#[test]
fn a_spring_settles_within_its_documented_tolerance() {
    let spring = Spring::new(0.0, 100.0);
    assert!(
        !spring.is_settled(Duration::from_millis(16)),
        "a fresh spring has not settled"
    );

    let settled_at = Duration::from_secs(2);
    assert!(spring.is_settled(settled_at));
    let value = spring.sample(settled_at);
    assert!(
        (value - 100.0).abs() <= Spring::SETTLE_TOLERANCE,
        "the settled value is the target within {:.3}: {value}",
        Spring::SETTLE_TOLERANCE
    );
    assert!(
        spring.velocity(settled_at).abs() <= Spring::SETTLE_TOLERANCE * Spring::DEFAULT_OMEGA,
        "the settled speed is under the scaled tolerance"
    );
    // The tolerance is a real bound, not a wide shrug: the spring is still
    // moving a few milliseconds after the start.
    assert!((spring.sample(Duration::from_millis(16)) - 100.0).abs() > Spring::SETTLE_TOLERANCE);
}

#[test]
fn the_masks_requested_per_frame_match_the_changed_property() {
    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    let properties = [
        AnimatedProperty::Color,
        AnimatedProperty::Opacity,
        AnimatedProperty::Transform,
        AnimatedProperty::Geometry,
    ];
    let ids: Vec<_> = properties
        .iter()
        .map(|property| {
            timeline.play(
                *property,
                Animation::tween_f32(0.0, 100.0, Duration::from_millis(100)),
            )
        })
        .collect();

    // The baseline tick advances nothing.
    let baseline = timeline.tick(&clock);
    assert!(
        baseline.is_idle(),
        "the first tick only establishes the clock"
    );

    let mut saw_geometry = false;
    let mut saw_paint = false;
    for _ in 0..10 {
        clock.advance(VSYNC);
        let frame = timeline.tick(&clock);
        for report in &frame.reports {
            let index = ids
                .iter()
                .position(|id| *id == report.id)
                .expect("every report names a played animation");
            assert_eq!(
                report.mask,
                properties[index].mask(),
                "the report's mask is its property's mask"
            );
            match properties[index] {
                AnimatedProperty::Geometry => saw_geometry |= report.mask == Change::LAYOUT,
                AnimatedProperty::Color
                | AnimatedProperty::Opacity
                | AnimatedProperty::Transform => saw_paint |= report.mask == Change::PAINT,
            }
        }
    }
    assert!(saw_geometry, "geometry requested LAYOUT at least once");
    assert!(saw_paint, "the paint properties requested PAINT");

    // The union is exactly the reports' union.
    clock.advance(VSYNC);
    let frame = timeline.tick(&clock);
    let union = frame
        .reports
        .iter()
        .fold(Change::empty(), |mask, report| mask | report.mask);
    assert_eq!(frame.changed, union);
}

#[test]
fn an_idle_animation_requests_nothing() {
    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    let id = timeline.play(
        AnimatedProperty::Color,
        Animation::tween_f32(0.0, 1.0, Duration::from_millis(10)),
    );

    let _ = timeline.tick(&clock); // baseline
    clock.advance(Duration::from_millis(20));
    let finishing = timeline.tick(&clock);
    assert!(
        !finishing.is_idle(),
        "the finishing frame reports its change"
    );
    assert_eq!(timeline.value(id), Some(AnimatedValue::Scalar(1.0)));
    assert!(timeline.is_idle());

    clock.advance(VSYNC);
    let idle = timeline.tick(&clock);
    assert_eq!(
        idle.changed,
        Change::empty(),
        "an idle frame asks for no mask"
    );
    assert_eq!(idle.reports.len(), 0, "and reports nothing");
}

#[test]
fn reduced_motion_skips_to_the_end() {
    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    let id = timeline.play(
        AnimatedProperty::Geometry,
        Animation::tween_f32(0.0, 100.0, Duration::from_secs(10)),
    );

    // The OS fact on - what `SettingSeam::reduced_motion` answers - before
    // any frame has advanced the motion.
    timeline.set_reduced_motion(true);
    assert!(timeline.reduced_motion());

    let frame = timeline.tick(&clock);
    assert_eq!(
        frame.changed,
        Change::LAYOUT,
        "the completed geometry still asks for its one layout"
    );
    assert_eq!(
        timeline.value(id),
        Some(AnimatedValue::Scalar(100.0)),
        "the end value, never an intermediate frame"
    );
    assert!(timeline.is_idle(), "one tick completes it");

    let after = timeline.tick(&clock);
    assert!(after.is_idle(), "and the next tick is idle");
}
