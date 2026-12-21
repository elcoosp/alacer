#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M240 exit criteria (§5, ADR-0194): RTL layout mirroring through the
//! taffy bridge.
//!
//! The suite pins the direction contract end to end, through the real
//! pipeline:
//!
//! - an RTL row lays its children right-to-left, the mirror of LTR;
//! - logical start padding lands on the right edge in RTL and the left in
//!   LTR, while physical padding stays on every edge;
//! - a scroll container's origin is the inline start edge: scrolling back
//!   to zero puts the first child at the right edge in RTL, and a growing
//!   offset translates the content rightward (the mirror of LTR);
//! - LTR is byte-identical whether direction is left undeclared or
//!   declared explicitly (both frames rendered and compared);
//! - an RTL row snapshot is stable.

use alacer_core::geom::{Point, Rect, Size};
use alacer_core::style::{Direction, FlexDirection};
use alacer_testing::TestHarness;
use alacer_widgets::{Column, Label, List, Row, Spacer};

fn row_with_direction(direction: Option<Direction>, width: f32) -> Row {
    let mut row = Row::new();
    row.style_mut().direction = direction;
    row.style_mut().size.width = Some(width);
    row.style_mut().size.height = Some(50.0);
    row
}

// ---- Layout mirroring ---------------------------------------------------

#[test]
fn m240_rtl_row_lays_children_right_to_left() {
    let mut harness = TestHarness::new(400.0, 200.0);
    let row = harness.mount(row_with_direction(Some(Direction::Rtl), 300.0).boxed());
    let first = harness.add_child(row, Spacer::new(50.0).boxed());
    let second = harness.add_child(row, Spacer::new(50.0).boxed());
    let third = harness.add_child(row, Spacer::new(50.0).boxed());
    harness.tick();

    let first = harness.bounds(first);
    let second = harness.bounds(second);
    let third = harness.bounds(third);
    assert_eq!(first.origin.x, 250.0, "first child hugs the right edge");
    assert_eq!(second.origin.x, 200.0, "next child is to its left");
    assert_eq!(third.origin.x, 150.0, "the last is leftmost");
    assert_eq!(first.origin.y, 0.0, "the block axis is untouched");
}

#[test]
fn m240_start_padding_lands_on_the_right_in_rtl() {
    let mut rtl_harness = TestHarness::new(400.0, 200.0);
    let mut rtl_row = row_with_direction(Some(Direction::Rtl), 300.0);
    rtl_row.style_mut().padding = 4.0;
    rtl_row.style_mut().padding_start = Some(20.0);
    let rtl = rtl_harness.mount(rtl_row.boxed());
    let rtl_child = rtl_harness.add_child(rtl, Spacer::new(50.0).boxed());
    rtl_harness.tick();
    let rtl_child = rtl_harness.bounds(rtl_child);
    assert_eq!(
        rtl_child.origin.x, 230.0,
        "start padding (20) is the right inset in RTL: 300 - 20 - 50"
    );

    let mut ltr_harness = TestHarness::new(400.0, 200.0);
    let mut ltr_row = row_with_direction(Some(Direction::Ltr), 300.0);
    ltr_row.style_mut().padding = 4.0;
    ltr_row.style_mut().padding_start = Some(20.0);
    let ltr = ltr_harness.mount(ltr_row.boxed());
    let ltr_child = ltr_harness.add_child(ltr, Spacer::new(50.0).boxed());
    ltr_harness.tick();
    let ltr_child = ltr_harness.bounds(ltr_child);
    assert_eq!(
        ltr_child.origin.x, 20.0,
        "the same start padding is the left inset in LTR"
    );
}

#[test]
fn m240_scroll_to_start_shows_the_first_child_at_the_right_edge() {
    let mut harness = TestHarness::new(400.0, 200.0);
    let mut list = List::two_axis(200.0, 50.0);
    list.style_mut().direction = Some(Direction::Rtl);
    list.style_mut().flex_direction = FlexDirection::Row;
    let handle = list.handle();
    let container = harness.mount(list.boxed());
    let first = harness.add_child(container, Spacer::new(50.0).boxed());
    let _second = harness.add_child(container, Spacer::new(50.0).boxed());
    handle.set_content_width(300.0);
    harness.tick();

    let start = harness.bounds(first);
    assert_eq!(
        (start.origin.x, start.max_x()),
        (150.0, 200.0),
        "at offset zero the first child sits at the right (start) edge"
    );

    // A wheel toward the end grows the offset; in RTL that translates the
    // content rightward (the mirror of LTR), and the published bounds move
    // with it so hit-testing reads what paint drew.
    harness.wheel(Point::new(100.0, 25.0), (50.0, 0.0));
    assert_eq!(handle.offset_x(), 50.0, "the horizontal door landed");
    let scrolled = harness.bounds(first);
    assert_eq!(
        scrolled.origin.x, 200.0,
        "a growing RTL offset moves content right, not left"
    );

    // Back to the start: the first child is at the right edge again.
    harness.wheel(Point::new(100.0, 25.0), (-50.0, 0.0));
    assert_eq!(handle.offset_x(), 0.0);
    assert_eq!(
        harness.bounds(first),
        start,
        "the start origin restores exactly"
    );
}

#[test]
fn m240_ltr_scroll_translates_left_as_before() {
    let mut harness = TestHarness::new(400.0, 200.0);
    let mut list = List::two_axis(200.0, 50.0);
    list.style_mut().flex_direction = FlexDirection::Row;
    let handle = list.handle();
    let container = harness.mount(list.boxed());
    let first = harness.add_child(container, Spacer::new(50.0).boxed());
    handle.set_content_width(300.0);
    harness.tick();
    assert_eq!(harness.bounds(first).origin.x, 0.0);

    harness.wheel(Point::new(100.0, 25.0), (50.0, 0.0));
    assert_eq!(handle.offset_x(), 50.0);
    assert_eq!(
        harness.bounds(first).origin.x,
        -50.0,
        "LTR keeps its leftward translation"
    );
}

// ---- LTR stays byte-identical -------------------------------------------

#[test]
fn m240_ltr_frames_are_byte_identical_with_or_without_a_declared_direction() {
    fn frame(direction: Option<Direction>) -> (Vec<u8>, Vec<Rect>) {
        let mut harness = TestHarness::new(240.0, 120.0);
        let mut column = Column::new();
        column.style_mut().direction = direction;
        let root = harness.mount(column.boxed());
        let row = harness.add_child(root, row_with_direction(None, 200.0).boxed());
        let a = harness.add_child(row, Spacer::new(40.0).boxed());
        let b = harness.add_child(row, Box::new(Label::new("ltr")));
        harness.tick();
        let pixels = harness.pixels().data().to_vec();
        (pixels, vec![harness.bounds(a), harness.bounds(b)])
    }

    let (implicit_pixels, implicit_bounds) = frame(None);
    let (explicit_pixels, explicit_bounds) = frame(Some(Direction::Ltr));
    assert_eq!(
        implicit_pixels, explicit_pixels,
        "declaring LTR must not change one rendered byte"
    );
    assert_eq!(implicit_bounds, explicit_bounds, "nor one bound");
    let a = implicit_bounds[0];
    assert_eq!(
        a,
        Rect::new(Point::new(0.0, 0.0), Size::new(40.0, 50.0)),
        "the LTR baseline is the pre-M240 layout"
    );
}

// ---- Snapshot -----------------------------------------------------------

#[test]
fn m240_rtl_row_snapshot_is_stable() {
    let mut harness = TestHarness::new(320.0, 80.0);
    let row = harness.mount(row_with_direction(Some(Direction::Rtl), 320.0).boxed());
    let _ = harness.add_child(row, Box::new(Label::new("one")));
    let _ = harness.add_child(row, Box::new(Label::new("two")));
    let _ = harness.add_child(row, Box::new(Label::new("three")));
    harness.tick();
    harness.snapshot("m240_rtl_row");
}
