#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M269 exit-criteria integration tests (ADR-0238): the toast region and
//! the busy spinner.
//!
//! Six contracts, each through the real pipeline (A4, the harness):
//!
//! - **a toast announces once** - the same `(text, severity)` is one fact:
//!   the duplicate write is the idle frame and the live region does not
//!   re-emit;
//! - **an error is assertive** - the M287 policy carries the alert word
//!   (assertive, atomic) where an info toast carries the status word
//!   (polite, non-atomic);
//! - **auto-dismiss removes it after the duration and not before** - the
//!   M251 timeline expires the toast at its duration, one millisecond
//!   short is still up;
//! - **escape dismisses** - the focused region's Escape key removes the
//!   newest toast now;
//! - **the spinner is busy in the tree and requests PAINT only while
//!   visible** - the busy word rides the a11y snapshot, and the frame door
//!   answers a mask only while the indicator is visible and animating;
//! - **reduced motion makes the spinner static** - the OS fact arrives
//!   through the paint pass, and the reduced spinner never advances.

use std::time::Duration;

use alacer_a11y::AccessKitSink;
use alacer_core::Change;
use alacer_core::announce::{ANNOUNCEMENT_NODE_HASH, Politeness};
use alacer_core::events::{Key, KeyEvent, KeyState, Modifiers};
use alacer_core::passes::TreeNode;
use alacer_core::settings::SettingSeam;
use alacer_core::time::ManualClock;
use alacer_core::widget::{EventResponse, Role};
use alacer_testing::TestHarness;
use alacer_widgets::{Spinner, Toast, ToastHandle, ToastHost};

/// The viewport every suite mounts into.
const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 300.0;

/// A settings seam with the reduced-motion fact pinned on; every other fact
/// is the canon's absence.
struct ReducedMotion;

impl SettingSeam for ReducedMotion {
    fn dark_mode(&self) -> bool {
        false
    }

    fn reduced_motion(&self) -> bool {
        true
    }

    fn high_contrast(&self) -> bool {
        false
    }

    fn accent_color(&self) -> Option<alacer_core::color::Color> {
        None
    }

    fn reduced_transparency(&self) -> bool {
        false
    }

    fn text_scale(&self) -> Option<f32> {
        None
    }
}

/// Mounts a toast region, settled.
fn mount_toasts() -> (TestHarness, alacer_core::NodeId, ToastHandle) {
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let host = ToastHost::new();
    let handle = host.handle();
    let node = harness.mount(Box::new(host));
    harness.settle();
    (harness, node, handle)
}

/// Mounts a spinner, settled.
fn mount_spinner() -> (TestHarness, alacer_core::NodeId) {
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let node = harness.mount(Box::new(Spinner::new("Loading")));
    harness.settle();
    (harness, node)
}

/// Requests `change` on `node`'s guard, the app's own write (a widget never
/// touches the pipeline, A1), then releases the lease.
fn request(harness: &mut TestHarness, node: alacer_core::NodeId, change: Change) {
    if change.is_empty() {
        return;
    }
    let mut guard = harness.pipeline_mut().arena_mut().mutate(node);
    guard.request(change);
}

/// The reserved announcement region as the AT reads it.
fn region(harness: &TestHarness) -> TreeNode {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.by_id(ANNOUNCEMENT_NODE_HASH))
        .cloned()
        .expect("the announcement region is always present")
}

/// How many AccessKit updates the sink has produced (the re-emit probe).
fn a11y_updates(harness: &mut TestHarness) -> u64 {
    harness
        .pipeline_mut()
        .a11y_sink_mut()
        .as_any_mut()
        .and_then(|any| any.downcast_mut::<AccessKitSink>())
        .expect("the harness installs the AccessKit sink")
        .update_count()
}

/// The node the snapshot carries for `role` and `name`.
fn tree_node(harness: &TestHarness, role: Role, name: &str) -> Option<TreeNode> {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.find(role, name).cloned())
}

/// Downcasts the guard's widget to the spinner and runs `f` on it, requesting
/// the mask `f` answers.
fn with_spinner<T>(
    harness: &mut TestHarness,
    node: alacer_core::NodeId,
    f: impl FnOnce(&mut Spinner) -> (T, Change),
) -> T {
    let mut guard = harness.pipeline_mut().arena_mut().mutate(node);
    let (value, change) = {
        let spinner = guard
            .widget_mut()
            .as_any_mut()
            .downcast_mut::<Spinner>()
            .expect("the mounted node is the spinner");
        f(spinner)
    };
    guard.request(change);
    value
}

#[test]
fn m269_a_toast_announces_once() {
    let _guard = alacer_core::flux::batch_test_lock();
    let (mut harness, node, handle) = mount_toasts();
    let update = handle.show(Toast::info("Saved"));
    request(&mut harness, node, update.change);
    harness.settle();

    let spoken = region(&harness);
    assert_eq!(spoken.label, "Saved", "the live region carries the text");
    assert_eq!(spoken.live, Some(Politeness::Polite), "info is a status");
    let after_first = a11y_updates(&mut harness);

    // The same `(text, severity)` is the same fact: an empty mask, one
    // entry, and no second a11y emission.
    let duplicate = handle.show(Toast::info("Saved"));
    assert_eq!(duplicate.id, update.id);
    assert_eq!(duplicate.change, Change::empty(), "the idle write");
    request(&mut harness, node, duplicate.change);
    harness.settle();
    assert_eq!(handle.len(), 1, "one toast, not two");
    assert_eq!(
        a11y_updates(&mut harness),
        after_first,
        "the duplicate re-emitted nothing"
    );
    assert_eq!(region(&harness).label, "Saved");

    // A different text is a new fact and speaks.
    let next = handle.show(Toast::info("3 items left"));
    request(&mut harness, node, next.change);
    harness.settle();
    assert_eq!(region(&harness).label, "3 items left");
    assert!(a11y_updates(&mut harness) > after_first);
}

#[test]
fn m269_an_error_toast_is_assertive() {
    let _guard = alacer_core::flux::batch_test_lock();
    let (mut harness, node, handle) = mount_toasts();
    let update = handle.show(Toast::error("Connection lost"));
    request(&mut harness, node, update.change);
    harness.settle();

    let spoken = region(&harness);
    assert_eq!(spoken.label, "Connection lost");
    assert_eq!(
        spoken.live,
        Some(Politeness::Assertive),
        "an error interrupts as an alert"
    );
    let announcement = harness
        .pipeline()
        .announcement()
        .expect("the region carries the announcement");
    assert_eq!(announcement.politeness, Politeness::Assertive);
    assert!(announcement.atomic(), "the M287 alert policy is atomic");

    // The polite word for contrast: an info toast is non-atomic.
    let info = handle.show(Toast::info("Reconnected"));
    request(&mut harness, node, info.change);
    harness.settle();
    let announcement = harness
        .pipeline()
        .announcement()
        .expect("the region carries the announcement");
    assert_eq!(announcement.politeness, Politeness::Polite);
    assert!(!announcement.atomic());
}

#[test]
fn m269_auto_dismiss_removes_after_the_duration_and_not_before() {
    let _guard = alacer_core::flux::batch_test_lock();
    let (mut harness, node, handle) = mount_toasts();
    let clock = ManualClock::new();
    let update = handle.show(Toast::info("Saved").duration(Duration::from_millis(500)));
    request(&mut harness, node, update.change);
    harness.settle();
    assert!(handle.contains(update.id));

    // The first frame establishes the timeline's baseline.
    let baseline = handle.advance(&clock);
    assert!(baseline.is_empty(), "the baseline advanced nothing");
    request(&mut harness, node, baseline);
    harness.settle();

    // Steps stay under the suspension clamp (M227): a single 499 ms jump
    // would be treated as a stall and capped at 250 ms.
    for step in [200, 200, 99] {
        clock.advance(Duration::from_millis(step));
        let short = handle.advance(&clock);
        assert!(
            !short.contains(Change::A11Y),
            "one millisecond short stays up"
        );
        request(&mut harness, node, short);
        harness.settle();
    }
    assert!(handle.contains(update.id), "not before the duration");
    assert!(tree_node(&harness, Role::Region, "Saved").is_some());

    clock.advance(Duration::from_millis(2));
    let expired = handle.advance(&clock);
    assert!(
        expired.contains(Change::A11Y),
        "the removal is an a11y fact"
    );
    request(&mut harness, node, expired);
    harness.settle();
    assert!(!handle.contains(update.id), "the duration completed it");
    assert!(
        tree_node(&harness, Role::Region, "Saved").is_none(),
        "the region no longer speaks it"
    );

    // An empty region reads no clock and asks for nothing (A7).
    assert!(handle.advance(&clock).is_empty());
}

#[test]
fn m269_escape_dismisses() {
    let _guard = alacer_core::flux::batch_test_lock();
    let (mut harness, node, handle) = mount_toasts();
    harness.pipeline_mut().request_focus(node);
    harness.settle();

    let update = handle.show(Toast::warning("Disk almost full"));
    request(&mut harness, node, update.change);
    harness.settle();
    assert!(handle.contains(update.id));

    let response = harness.press_key(Key::Escape);
    assert_eq!(response, EventResponse::Handled, "the region took Escape");
    assert!(handle.is_empty(), "Escape dismissed the newest toast");

    // The same key with nothing to dismiss is ignored, not a phantom mask.
    let event = KeyEvent {
        key: Key::Escape,
        state: KeyState::Pressed,
        modifiers: Modifiers::default(),
        text: None,
    };
    assert_eq!(
        harness.pipeline_mut().dispatch_key(&event),
        EventResponse::Ignored,
        "an empty region has nothing to dismiss"
    );
}

#[test]
fn m269_the_spinner_is_busy_in_the_tree_and_requests_paint_only_while_visible() {
    let _guard = alacer_core::flux::batch_test_lock();
    let (mut harness, node) = mount_spinner();
    let busy = tree_node(&harness, Role::ProgressIndicator, "Loading")
        .expect("the spinner is in the a11y tree");
    assert!(busy.busy, "the indeterminate report declares the busy word");

    let clock = ManualClock::new();
    // The baseline, then the turn moves.
    let baseline = with_spinner(&mut harness, node, |spinner| {
        (spinner.advance(&clock), Change::empty())
    });
    assert!(baseline.is_empty());
    harness.settle();
    clock.advance(Duration::from_millis(16));
    let turned = with_spinner(&mut harness, node, |spinner| {
        let change = spinner.advance(&clock);
        (change, change)
    });
    assert_eq!(turned, Change::PAINT, "the turn asks for paint only");
    harness.settle();

    // Hidden: the word clears and the frame door asks for nothing.
    let hidden = with_spinner(&mut harness, node, |spinner| {
        let moved = spinner.set_visible(false);
        (moved, Change::PAINT | Change::A11Y)
    });
    assert!(hidden);
    harness.settle();
    assert!(
        !tree_node(&harness, Role::ProgressIndicator, "Loading")
            .expect("still mounted")
            .busy,
        "a hidden spinner is not busy"
    );
    clock.advance(Duration::from_millis(16));
    let paused = with_spinner(&mut harness, node, |spinner| {
        (spinner.advance(&clock), Change::empty())
    });
    assert!(paused.is_empty(), "hidden means no perpetual repaint");

    // Shown again: a fresh baseline, then paint resumes.
    let _ = with_spinner(&mut harness, node, |spinner| {
        (spinner.set_visible(true), Change::PAINT | Change::A11Y)
    });
    harness.settle();
    let baseline = with_spinner(&mut harness, node, |spinner| {
        (spinner.advance(&clock), Change::empty())
    });
    assert!(baseline.is_empty());
    clock.advance(Duration::from_millis(16));
    let resumed = with_spinner(&mut harness, node, |spinner| {
        let change = spinner.advance(&clock);
        (change, change)
    });
    assert_eq!(resumed, Change::PAINT);
}

#[test]
fn m269_reduced_motion_makes_the_spinner_static() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    harness.pipeline_mut().set_settings(Box::new(ReducedMotion));
    let node = harness.mount(Box::new(Spinner::new("Loading")));
    harness.settle();

    // The paint pass delivered the OS fact; the frame door is static.
    let clock = ManualClock::new();
    clock.advance(Duration::from_millis(16));
    let first = with_spinner(&mut harness, node, |spinner| {
        (spinner.advance(&clock), Change::empty())
    });
    assert!(first.is_empty(), "reduced motion requests no paint");
    clock.advance(Duration::from_millis(500));
    let second = with_spinner(&mut harness, node, |spinner| {
        (spinner.advance(&clock), Change::empty())
    });
    assert!(second.is_empty(), "and stays static");
    let angle = with_spinner(&mut harness, node, |spinner| {
        (spinner.angle(), Change::empty())
    });
    assert_eq!(angle, 0.0, "the angle never leaves zero");

    // The busy word is not motion: the AT still hears the busy state.
    let busy = tree_node(&harness, Role::ProgressIndicator, "Loading")
        .expect("the spinner is in the a11y tree");
    assert!(busy.busy, "static, still busy");
}
