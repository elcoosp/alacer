#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M227 exit-criteria integration tests (§11.5, ADR-0271): App Nap and the
//! suspend/resume contract.
//!
//! macOS may suspend a process that looks idle (App Nap) and a laptop may
//! sleep for hours. The OS delivers no "you were frozen" event to the frame
//! clock; the only symptom is a huge time delta. The contract: one frame
//! advances an animation by at most `MAX_FRAME_DELTA_NANOS`, so a
//! suspension resumes the animation where it was instead of jumping it to
//! its end (or making a spring explode). The idle half (an occluded or
//! minimized window wants no frames) is M214's, re-asserted here.

use std::time::Duration;

use alacer_core::animation::{AnimatedProperty, Animation, MAX_FRAME_DELTA_NANOS, Timeline};
use alacer_core::time::ManualClock;

#[test]
fn a_suspension_resumes_instead_of_jumping() {
    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    let id = timeline.play(
        AnimatedProperty::Opacity,
        Animation::tween_f32(0.0, 1.0, Duration::from_secs(1)),
    );
    // The baseline tick, then one normal frame.
    timeline.tick(&clock);
    clock.advance(Duration::from_millis(100));
    timeline.tick(&clock);
    let after_normal = timeline.value(id).expect("running");
    // Ten minutes of suspension: the delta is clamped.
    clock.advance(Duration::from_secs(600));
    let frame = timeline.tick(&clock);
    let after_suspend = timeline.value(id).expect("running");
    assert!(
        !frame.reports.is_empty(),
        "the frame after a suspension still reports the advance"
    );
    // The clamped progress is at most the max delta on top of the 100 ms.
    let max_delta_ms = u32::try_from(MAX_FRAME_DELTA_NANOS / 1_000_000)
        .expect("the frame clamp fits u32 milliseconds");
    let max_progress = (100.0_f64 + f64::from(max_delta_ms)) / 1000.0;
    let alacer_core::animation::AnimatedValue::Scalar(value) = after_suspend else {
        panic!("opacity is a scalar");
    };
    let alacer_core::animation::AnimatedValue::Scalar(before) = after_normal else {
        panic!("opacity is a scalar");
    };
    assert!(value > before, "the animation advanced");
    assert!(
        f64::from(value) <= max_progress.min(1.0) + f64::EPSILON,
        "the suspension advanced at most the clamp: {value} <= {max_progress}"
    );
    assert!(value < 1.0, "ten minutes did not jump the tween to its end");
}

#[test]
fn the_clamp_is_a_documented_quarter_second() {
    assert_eq!(MAX_FRAME_DELTA_NANOS, 250_000_000);
}

#[test]
fn an_idle_timeline_reports_nothing() {
    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    clock.advance(Duration::from_secs(5));
    let frame = timeline.tick(&clock);
    assert!(frame.reports.is_empty(), "nothing runs, nothing reports");
    assert!(timeline.is_idle(), "an empty timeline is idle");
}
