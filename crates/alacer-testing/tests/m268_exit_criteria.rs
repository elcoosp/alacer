#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M268 exit-criteria integration tests (§7.2, ADR-0234): the split-pane
//! tier — two panes sharing an extent, the divider between them draggable
//! and keyboard-resizable.
//!
//! "Two panes side by side, one resizable" was a vocabulary hole: an app
//! wiring an editor-and-preview, a sidebar and its content, or a mail list
//! beside its reader reached for a `Row` with hand-tuned widths and a
//! `Panel` as the divider (a panel is a painted surface, not a control:
//! it holds no focus and answers no drag), then re-derived both widths in
//! its own event handler. [`Role::Splitter`] carries the divider word
//! AccessKit's own `Splitter` role spells, and the three widgets carry the
//! behaviour: the container that owns the shared ratio
//! ([`SplitPane`](alacer_widgets::SplitPane)), the two panes that read it
//! ([`SplitPaneChild`](alacer_widgets::SplitPaneChild)), and the focusable
//! divider that moves it ([`Splitter`](alacer_widgets::Splitter)).
//!
//! The layout rule: the first pane grows by `r / (1 - r)` and the second
//! by `1`, both from a zero base, so the first resolves to exactly `r` of
//! the extent. A ratio change rewrites only the first pane's weight; the
//! second pane re-lays out because its remaining space moved. The divider
//! is the first pane's last child, so its mask reaches the pane whose
//! weight reads the ratio (a widget's request propagates to ancestors).
//!
//! Every test runs the real pipeline (A4) through the harness: the a11y
//! tree is the only official query API (ADR-10), and the child bounds are
//! read from the layout it publishes.

use alacer_core::NodeId;
use alacer_core::events::Key;
use alacer_core::geom::{Point, Rect};
use alacer_core::passes::TreeNode;
use alacer_core::widget::{A11yAction, A11yActions, Role};
use alacer_testing::TestHarness;
use alacer_widgets::{Column, Orientation, SplitHandle, SplitPane, SplitPaneChild, Splitter};

/// The viewport every suite mounts into.
const WIDTH: f32 = 600.0;
const HEIGHT: f32 = 400.0;

/// The mounted split's nodes and shared handle.
struct Mounted {
    harness: TestHarness,
    handle: SplitHandle,
    first: NodeId,
    second: NodeId,
    splitter: NodeId,
}

/// Mounts a split with one pane child each and the divider inside the
/// first pane, settled, exactly the wiring an app does.
fn mount(orientation: Orientation, configure: impl FnOnce(SplitPane) -> SplitPane) -> Mounted {
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let split = configure(SplitPane::new(orientation));
    let handle = split.handle();
    let root = harness.mount(split.boxed());
    let first = harness.add_child(root, SplitPaneChild::first(handle.clone()).boxed());
    let _ = harness.add_child(first, Column::new().grow(1.0).boxed());
    let splitter = harness.add_child(first, Splitter::new(handle.clone()).boxed());
    let second = harness.add_child(root, SplitPaneChild::second(handle.clone()).boxed());
    let _ = harness.add_child(second, Column::new().grow(1.0).boxed());
    harness.settle();
    Mounted {
        harness,
        handle,
        first,
        second,
        splitter,
    }
}

/// The first node in the snapshot whose role and name match.
fn node(harness: &TestHarness, role: Role, name: &str) -> Option<TreeNode> {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.find(role, name).cloned())
}

/// The main-axis extent of `rect` for `orientation`.
fn main_extent(rect: Rect, orientation: Orientation) -> f32 {
    if orientation.is_horizontal() {
        rect.width()
    } else {
        rect.height()
    }
}

/// The main-axis start of `rect` for `orientation`.
fn main_start(rect: Rect, orientation: Orientation) -> f32 {
    if orientation.is_horizontal() {
        rect.min_x()
    } else {
        rect.min_y()
    }
}

/// The pointer a press on the divider's center uses.
fn grab_point(rect: Rect, orientation: Orientation) -> Point {
    if orientation.is_horizontal() {
        Point::new(rect.min_x() + rect.width() * 0.5, HEIGHT * 0.5)
    } else {
        Point::new(WIDTH * 0.5, rect.min_y() + rect.height() * 0.5)
    }
}

#[test]
fn m268_dragging_moves_the_divider_and_relays_out_both_panes() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut m = mount(Orientation::Horizontal, |split| split.ratio(0.5));
    let first_before = m.harness.bounds(m.first);
    let second_before = m.harness.bounds(m.second);
    let divider_before = m.harness.bounds(m.splitter);
    assert!(
        (first_before.width() - 300.0).abs() < 0.5,
        "half of the extent, got {}",
        first_before.width()
    );

    let grab = grab_point(divider_before, Orientation::Horizontal);
    m.harness.pointer_press(grab);
    m.harness.pointer_move(Point::new(grab.x + 120.0, grab.y));
    m.harness
        .pointer_release(Point::new(grab.x + 120.0, grab.y));

    assert!(
        (m.handle.ratio() - 0.7).abs() < 1e-3,
        "the drag landed 120 of 600 past the half, got {}",
        m.handle.ratio()
    );
    let first_after = m.harness.bounds(m.first);
    let second_after = m.harness.bounds(m.second);
    let divider_after = m.harness.bounds(m.splitter);
    assert!(
        (first_after.width() - 420.0).abs() < 1.0,
        "the first pane took the drag, got {}",
        first_after.width()
    );
    assert!(
        second_after.min_x() > second_before.min_x() + 100.0,
        "the second pane moved right: {} -> {}",
        second_before.min_x(),
        second_after.min_x()
    );
    assert!(
        divider_after.min_x() > divider_before.min_x() + 100.0,
        "the divider itself moved"
    );
    assert!(
        (second_after.min_x() - first_after.max_x()).abs() < 0.5,
        "the panes stay adjacent"
    );
}

#[test]
fn m268_min_and_max_clamp_the_drag_and_renormalize_the_ratio() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut m = mount(Orientation::Horizontal, |split| {
        split.ratio(0.5).first_min(120.0).second_min(150.0)
    });

    // Far past the left wall: the first pane's minimum holds.
    let divider = m.harness.bounds(m.splitter);
    let grab = grab_point(divider, Orientation::Horizontal);
    m.harness.pointer_press(grab);
    m.harness.pointer_move(Point::new(0.0, grab.y));
    m.harness.pointer_release(Point::new(0.0, grab.y));
    let first = m.harness.bounds(m.first);
    let second = m.harness.bounds(m.second);
    assert!(
        (first.width() - 120.0).abs() < 1.0,
        "the first minimum is a wall, got {}",
        first.width()
    );
    assert!(
        (second.width() - 480.0).abs() < 1.0,
        "the second pane takes the rest, got {}",
        second.width()
    );
    assert!(
        (m.handle.ratio() - 0.2).abs() < 1e-3,
        "the ratio re-normalized to the wall, got {}",
        m.handle.ratio()
    );

    // Far past the right wall: the second pane's minimum holds.
    let divider = m.harness.bounds(m.splitter);
    let grab = grab_point(divider, Orientation::Horizontal);
    m.harness.pointer_press(grab);
    m.harness.pointer_move(Point::new(WIDTH, grab.y));
    m.harness.pointer_release(Point::new(WIDTH, grab.y));
    let first = m.harness.bounds(m.first);
    let second = m.harness.bounds(m.second);
    assert!(
        (second.width() - 150.0).abs() < 1.0,
        "the second minimum is a wall, got {}",
        second.width()
    );
    assert!(
        (first.width() - 450.0).abs() < 1.0,
        "the first pane takes the rest, got {}",
        first.width()
    );
    assert!((m.handle.ratio() - 0.75).abs() < 1e-3);
}

#[test]
fn m268_arrow_keys_step_the_divider() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut m = mount(Orientation::Horizontal, |split| split.ratio(0.5));
    let divider = m.harness.bounds(m.splitter);
    let grab = grab_point(divider, Orientation::Horizontal);
    m.harness.pointer_press(grab);
    m.harness.pointer_release(grab);
    let before = m.harness.bounds(m.first).width();

    assert_eq!(
        m.harness.press_key(Key::ArrowRight),
        alacer_core::widget::EventResponse::Handled
    );
    let stepped = m.harness.bounds(m.first).width();
    assert!(
        (stepped - before - 12.0).abs() < 1.0,
        "one step is two percent of 600, got {}",
        stepped - before
    );

    // Shift is the documented large step: ten times the plain one.
    m.harness.press_key(Key::ArrowRight);
    let plain = m.harness.bounds(m.first).width();
    m.harness.press_key(Key::ArrowRight);
    let second_plain = m.harness.bounds(m.first).width();
    let shift = alacer_core::events::KeyEvent {
        key: Key::ArrowRight,
        state: alacer_core::events::KeyState::Pressed,
        modifiers: alacer_core::events::Modifiers {
            shift: true,
            ..alacer_core::events::Modifiers::default()
        },
        text: None,
    };
    m.harness.key(&shift);
    m.harness.settle();
    let large = m.harness.bounds(m.first).width();
    let plain_delta = second_plain - plain;
    let large_delta = large - second_plain;
    assert!(
        (large_delta - plain_delta * Splitter::LARGE_STEP_FACTOR).abs() < 1.0,
        "Shift multiplies the step: {plain_delta} -> {large_delta}"
    );
}

#[test]
fn m268_home_and_end_hit_the_extremes() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut m = mount(Orientation::Horizontal, |split| split.ratio(0.5));
    let divider = m.harness.bounds(m.splitter);
    let grab = grab_point(divider, Orientation::Horizontal);
    m.harness.pointer_press(grab);
    m.harness.pointer_release(grab);

    m.harness.press_key(Key::Home);
    let first = m.harness.bounds(m.first);
    let second = m.harness.bounds(m.second);
    assert!(
        first.width() <= m.handle.thickness() + 0.5,
        "Home collapses to the divider's floor, got {}",
        first.width()
    );
    assert!((second.width() - (WIDTH - first.width())).abs() < 1.0);

    m.harness.press_key(Key::End);
    let first = m.harness.bounds(m.first);
    let second = m.harness.bounds(m.second);
    assert!(
        (m.handle.ratio() - 1.0).abs() < 1e-6,
        "End asks the whole extent, got {}",
        m.handle.ratio()
    );
    assert!(
        first.width() > WIDTH - 1.0,
        "the first pane takes it all, got {}",
        first.width()
    );
    assert!(second.width() < 1.0, "the second is the sliver");
}

#[test]
fn m268_the_splitter_node_exposes_the_value_range_and_actions() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut m = mount(Orientation::Horizontal, |split| split.ratio(0.5));

    let splitter =
        node(&m.harness, Role::Splitter, "splitter").expect("the divider rides the tree");
    assert_eq!(
        splitter.role,
        Role::Splitter,
        "AccessKit's own splitter word"
    );
    assert_eq!(splitter.value.as_deref(), Some("50%"));
    assert_eq!(splitter.numeric_value, Some(50.0));
    let range = splitter.value_range.expect("the ratio's span");
    assert!((range.min - 0.0).abs() < 1e-6);
    assert!((range.max - 100.0).abs() < 1e-6);
    assert_eq!(range.step, Some(2.0));
    assert!(
        splitter
            .actions
            .contains(A11yActions::INCREMENT | A11yActions::DECREMENT),
        "the divider says the two steps, got {:?}",
        splitter.actions
    );
    assert_eq!(
        splitter.scroll_orientation,
        Some(alacer_core::widget::ScrollOrientation::Vertical),
        "a left/right split's divider is the vertical strip"
    );

    // The AT's step answers and re-lays out through the same pipeline.
    let before = m.harness.bounds(m.first).width();
    assert!(
        m.harness
            .act(Role::Splitter, "splitter", A11yAction::Increment),
        "the door answers the step it advertised"
    );
    let after = m.harness.bounds(m.first).width();
    assert!(
        (after - before - 12.0).abs() < 1.0,
        "the AT's step moved the layout: {before} -> {after}"
    );
    let splitter = node(&m.harness, Role::Splitter, "splitter").expect("still there");
    assert_eq!(splitter.value.as_deref(), Some("52%"));

    // The panes keep their own words: the divider's value is not theirs.
    let query = m.harness.query(Role::Container);
    assert!(
        query.all().iter().all(|node| node.value.is_none()),
        "the panes carry no value"
    );
}

#[test]
fn m268_orientation_flips_the_axis() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut m = mount(Orientation::Vertical, |split| split.ratio(0.5));
    let first_before = m.harness.bounds(m.first);
    assert!(
        (first_before.height() - 200.0).abs() < 0.5,
        "half the height, got {}",
        first_before.height()
    );
    assert!((first_before.width() - WIDTH).abs() < 0.5);

    let divider = m.harness.bounds(m.splitter);
    let grab = grab_point(divider, Orientation::Vertical);
    m.harness.pointer_press(grab);
    m.harness.pointer_move(Point::new(grab.x, grab.y + 80.0));
    m.harness.pointer_release(Point::new(grab.x, grab.y + 80.0));

    let first_after = m.harness.bounds(m.first);
    assert!(
        (first_after.height() - 280.0).abs() < 1.0,
        "the vertical drag moved the height, got {}",
        first_after.height()
    );
    assert!(
        (first_after.width() - WIDTH).abs() < 0.5,
        "the cross axis is untouched"
    );
    assert!(
        (main_start(m.harness.bounds(m.second), Orientation::Vertical)
            - main_extent(first_after, Orientation::Vertical))
        .abs()
            < 0.5,
        "the panes stay adjacent on the flipped axis"
    );
}

#[test]
fn m268_a_drag_on_the_divider_takes_focus() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut m = mount(Orientation::Horizontal, |split| split.ratio(0.5));
    let divider = m.harness.bounds(m.splitter);
    let grab = grab_point(divider, Orientation::Horizontal);
    m.harness.pointer_press(grab);
    assert_eq!(
        m.harness.pipeline().focus(),
        Some(m.splitter),
        "the press arms the divider's focus"
    );
    m.harness.pointer_release(grab);
}
