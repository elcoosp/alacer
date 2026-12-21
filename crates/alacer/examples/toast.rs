//! The toast region and busy spinner driven from the consumer side (M269,
//! ADR-0238): an app shows a toast, the region announces it once, the M251
//! timeline ages it out, and a spinner turns only while it is visible.
//!
//! The beat the example shows: a transient message is a lifecycle, not a
//! label. It is announced through the M287 route with a politeness the
//! severity decides (an error interrupts, everything else waits), it stays up
//! for exactly its duration driven by the timeline, and it leaves the tree
//! when the duration completes. The spinner beside it is the indeterminate
//! report: its frame door asks for `PAINT` only while it is visible and
//! animating, and the OS reduced-motion fact makes it static without clearing
//! the busy word.
//!
//! Run with `cargo run -p alacer --example toast`. The example is headless -
//! the real pass pipeline, no window (A4) - and its assertions run on every CI
//! test pass.

use std::time::Duration;

use alacer_core::Change;
use alacer_core::arena::NodeId;
use alacer_core::time::ManualClock;
use alacer_testing::TestHarness;
use alacer_widgets::{Spinner, Toast, ToastHost};

/// Requests `change` on `node`'s guard - the app's own write (a widget never
/// touches the pipeline, A1).
fn request(harness: &mut TestHarness, node: NodeId, change: Change) {
    if change.is_empty() {
        return;
    }
    let mut guard = harness.pipeline_mut().arena_mut().mutate(node);
    guard.request(change);
}

/// Advances the spinner one frame and requests exactly the mask it asks for.
fn advance_spinner(harness: &mut TestHarness, node: NodeId, clock: &ManualClock) -> Change {
    let mut guard = harness.pipeline_mut().arena_mut().mutate(node);
    let change = {
        let widget = guard.widget_mut();
        match widget.as_any_mut().downcast_mut::<Spinner>() {
            Some(spinner) => spinner.advance(clock),
            None => Change::empty(),
        }
    };
    guard.request(change);
    change
}

fn main() {
    let mut harness = TestHarness::new(480.0, 320.0);
    let host = ToastHost::new();
    let toasts = host.handle();
    let region = harness.mount(Box::new(host));
    let spinner = harness.add_child(region, Box::new(Spinner::new("Loading")));
    harness.settle();

    // A toast is shown: the write answers the mask the app requests.
    let saved = toasts.show(Toast::success("Saved").duration(Duration::from_millis(500)));
    request(&mut harness, region, saved.change);
    harness.settle();
    assert!(toasts.contains(saved.id), "the toast is up");
    assert_eq!(toasts.latest_text().as_deref(), Some("Saved"));

    // The same fact again is deduplicated: an empty mask, one toast.
    let duplicate = toasts.show(Toast::success("Saved"));
    assert_eq!(duplicate.id, saved.id);
    assert!(
        duplicate.change.is_empty(),
        "the duplicate is the idle frame"
    );
    assert_eq!(toasts.len(), 1);

    // The timeline ages it: one millisecond short is still up...
    let clock = ManualClock::new();
    let baseline = toasts.advance(&clock);
    assert!(baseline.is_empty(), "the first frame is the baseline");
    clock.advance(Duration::from_millis(499));
    let short = toasts.advance(&clock);
    request(&mut harness, region, short);
    harness.settle();
    assert!(toasts.contains(saved.id), "not before the duration");
    // ... and the duration completes it.
    clock.advance(Duration::from_millis(2));
    let expired = toasts.advance(&clock);
    assert!(
        expired.contains(Change::A11Y),
        "the removal is an a11y fact"
    );
    request(&mut harness, region, expired);
    harness.settle();
    assert!(toasts.is_empty(), "the duration dismissed it");

    // An error interrupts: the assertive word.
    let failed = toasts.show(Toast::error("Upload failed").action("Retry"));
    assert_eq!(
        toasts.politeness(),
        alacer_core::announce::Politeness::Assertive
    );
    request(&mut harness, region, failed.change);
    harness.settle();

    // The spinner turns: a baseline, then a paint per moving frame.
    let spinner_clock = ManualClock::new();
    let _ = advance_spinner(&mut harness, spinner, &spinner_clock);
    spinner_clock.advance(Duration::from_millis(16));
    assert_eq!(
        advance_spinner(&mut harness, spinner, &spinner_clock),
        Change::PAINT,
        "the turn asks for paint only"
    );
    harness.settle();

    // Hidden: the frame door asks for nothing (A7 - no perpetual repaint).
    let mut guard = harness.pipeline_mut().arena_mut().mutate(spinner);
    let hidden = {
        let widget = guard.widget_mut();
        match widget.as_any_mut().downcast_mut::<Spinner>() {
            Some(spinner) => spinner.set_visible(false),
            None => false,
        }
    };
    if hidden {
        guard.request(Change::PAINT | Change::A11Y);
    }
    drop(guard);
    harness.settle();
    spinner_clock.advance(Duration::from_millis(16));
    assert!(
        advance_spinner(&mut harness, spinner, &spinner_clock).is_empty(),
        "a hidden spinner is idle"
    );

    println!("toast     : announced once, expired at its duration");
    println!("toast     : error toast -> assertive alert");
    println!("spinner   : PAINT while visible, nothing while hidden");
}
