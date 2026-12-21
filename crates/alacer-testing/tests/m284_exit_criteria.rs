#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M284 exit-criteria integration tests (ADR-0217): focus-visible and
//! hit-target conformance.
//!
//! The suite makes the M284 contract executable:
//!
//! - **focus visible** — every focusable widget, mounted through the real
//!   headless pipeline and focused with `request_focus`, paints a changed
//!   indicator whose same-pixel contrast (focused vs unfocused, the WCAG
//!   2.4.13 measure) clears 3:1;
//! - **target size** — every interactive widget's laid-out hit region is at
//!   least 24×24 logical pixels, and the spin button's two steppers both
//!   paint and hit-test as 24×24 (the painted rectangles are probed at
//!   their corners through the real pointer funnel);
//! - **the matrix agrees** — the 2.4.7 and 2.5.8 cells of every focusable
//!   element are `Pass`, and no target-size exception survives.

use alacer_core::arena::NodeId;
use alacer_core::color::Color;
use alacer_core::scene::Primitive;
use alacer_core::widget::{Role, Widget};
use alacer_testing::wcag::{
    Criterion, MATRIX, NON_TEXT_CONTRAST_MINIMUM, TARGET_SIZES, TargetSize, Verdict,
    contrast_ratio, matrix_row,
};
use alacer_testing::{TestHarness, wcag};
use alacer_widgets::{
    BoxedWidget as _, Button, Checkbox, Column, Link, MenuItem, Radio, Row, Slider, SpinButton,
    Switch, Tab, TextInput,
};

/// Every element whose role is focusable (`Widget::focusable`'s set in
/// `alacer-core`), in registry vocabulary.
const FOCUSABLE: [&str; 10] = [
    "button",
    "text_input",
    "checkbox",
    "slider",
    "radio",
    "link",
    "tab",
    "spin_button",
    "switch",
    "menu_item",
];

/// The documented target-size exceptions (ADR-0217). Empty: every
/// interactive widget now meets 2.5.8, so an undersized target is a
/// regression, not an accepted exception.
const TARGET_SIZE_EXCEPTIONS: &[&str] = &[];

/// The fewest changed pixels a focus indicator must paint: a hairline
/// would pass a single-pixel probe, an indicator is a perimeter.
const MIN_INDICATOR_PIXELS: usize = 16;

/// The widget factory: one mountable control per interactive element.
fn interactive(element: &str) -> Option<Box<dyn Widget>> {
    Some(match element {
        "button" => Button::new("Save").boxed(),
        "text_input" => TextInput::new("Name").boxed(),
        "checkbox" => Checkbox::new("Enabled").boxed(),
        "slider" => Slider::new("Volume", 0.0, 100.0).boxed(),
        "radio" => Radio::new("One").boxed(),
        "link" => Link::new("Docs").boxed(),
        "tab" => Tab::new("Page").boxed(),
        "spin_button" => SpinButton::new("Count", 0.0, 100.0).boxed(),
        "switch" => Switch::new("Wi-Fi").boxed(),
        "menu_item" => MenuItem::new("Open").boxed(),
        _ => return None,
    })
}

/// Mounts `element` as a column child (intrinsic height) and returns the
/// harness and the widget's node.
fn mounted(element: &str) -> (TestHarness, NodeId) {
    let widget = interactive(element).unwrap_or_else(|| panic!("{element}: not mountable"));
    let mut harness = TestHarness::new(320.0, 160.0);
    let root = harness.mount(Column::new().padding(8.0).boxed());
    let node = harness.add_child(root, widget);
    harness.settle();
    (harness, node)
}

/// The laid-out height of one widget as a column child.
fn measured_height(element: &str) -> f32 {
    let (harness, node) = mounted(element);
    harness.bounds(node).height()
}

/// The laid-out width of one widget as a row child (the intrinsic width:
/// a column stretches the cross axis).
fn measured_width(element: &str) -> f32 {
    let widget = interactive(element).expect("mountable");
    let mut harness = TestHarness::new(320.0, 160.0);
    let root = harness.mount(Row::new().padding(8.0).boxed());
    let node = harness.add_child(root, widget);
    harness.settle();
    harness.bounds(node).width()
}

/// Focuses `node` through the pipeline's real focus door.
fn focus(harness: &mut TestHarness, node: NodeId) {
    harness.pipeline_mut().request_focus(node);
    harness.settle();
    assert_eq!(
        harness.pipeline().focus(),
        Some(node),
        "the focus request must land on the focusable node"
    );
}

/// The focused indicator's best same-pixel contrast and its changed-pixel
/// count: renders the widget unfocused and focused, and for every pixel
/// that moved measures the WCAG ratio between the new color and the one it
/// replaced (the 2.4.13 focus-appearance measure).
fn indicator(element: &str) -> (f64, usize) {
    let (mut harness, node) = mounted(element);
    let before = harness.pixels();
    focus(&mut harness, node);
    let after = harness.pixels();
    assert_eq!(before.width(), after.width());
    assert_eq!(before.height(), after.height());

    let mut best = 0.0_f64;
    let mut changed = 0_usize;
    for (old, new) in before
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.data().as_chunks::<4>().0)
    {
        if old == new {
            continue;
        }
        changed += 1;
        let old = Color::new(old[0], old[1], old[2], old[3]);
        let new = Color::new(new[0], new[1], new[2], new[3]);
        best = best.max(contrast_ratio(new, old));
    }
    (best, changed)
}

/// Every focusable widget paints a visible focus indicator at 3:1 or more.
#[test]
fn every_focusable_widget_paints_a_contrasting_indicator() {
    for element in FOCUSABLE {
        let (ratio, changed) = indicator(element);
        eprintln!("{element}: {ratio:.2}:1 over {changed} px");
        assert!(
            changed >= MIN_INDICATOR_PIXELS,
            "{element}: the focus indicator painted {changed} px, under the {MIN_INDICATOR_PIXELS}-px floor"
        );
        assert!(
            ratio >= NON_TEXT_CONTRAST_MINIMUM,
            "{element}: the focus indicator is {ratio:.2}:1, under the 3:1 non-text minimum"
        );
    }
}

/// The focusable set is exactly the factory's ten controls, and each one
/// really is focusable.
#[test]
fn the_focusable_set_is_the_interactive_canon() {
    assert_eq!(FOCUSABLE.len(), 10, "the focusable canon is ten roles");
    for element in FOCUSABLE {
        let (harness, _node) = mounted(element);
        assert!(
            harness.pipeline().focusables().len() == 1,
            "{element}: the mounted control is the frame's one focus candidate"
        );
    }
}

/// Every interactive widget's laid-out hit region is at least 24×24, and
/// the audit table re-measures the same numbers.
#[test]
fn every_interactive_widget_meets_the_target_size() {
    for element in FOCUSABLE {
        let width = measured_width(element);
        let height = measured_height(element);
        assert!(
            width >= wcag::TARGET_SIZE_MINIMUM && height >= wcag::TARGET_SIZE_MINIMUM,
            "{element}: hit region {width}x{height} is under the 24x24 minimum"
        );
        let entry = TARGET_SIZES
            .iter()
            .find(|entry| entry.element == element && entry.part == "field")
            .unwrap_or_else(|| panic!("{element}: no documented target-size entry"));
        assert!(
            (entry.width - width).abs() < 0.01 && (entry.height - height).abs() < 0.01,
            "{element}: documented {}x{} but measured {width}x{height}",
            entry.width,
            entry.height
        );
        assert!(entry.meets(), "{element}: the documented entry passes");
    }
}

/// The exception list is exactly the ADR's: empty, because every target was
/// enlarged rather than exempted.
#[test]
fn no_target_size_exception_survives() {
    assert_eq!(
        TARGET_SIZE_EXCEPTIONS,
        &[] as &[&str],
        "ADR-0217 records no target-size exception"
    );
    let undersized: Vec<&TargetSize> = TARGET_SIZES.iter().filter(|entry| !entry.meets()).collect();
    assert!(
        undersized.is_empty(),
        "an undersized target is a regression now: {undersized:?}"
    );
}

/// The spin button's steppers paint 24×24 rectangles and the pointer funnel
/// hits every corner of them: the hit region is the painted region.
#[test]
fn the_spin_button_steppers_paint_and_hit_24x24() {
    let mut harness = TestHarness::new(320.0, 160.0);
    let root = harness.mount(Row::new().padding(8.0).boxed());
    let node = harness.add_child(
        root,
        SpinButton::new("Count", 0.0, 100.0).value(50.0).boxed(),
    );
    harness.settle();

    let viewport = harness.viewport();
    let report = harness
        .pipeline_mut()
        .tick(viewport)
        .expect("the spin button lays out");
    let mut steppers: Vec<alacer_core::geom::Rect> = report
        .scene
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad(quad)
                if (quad.rect.size.width - 24.0).abs() < 0.01
                    && (quad.rect.size.height - 24.0).abs() < 0.01 =>
            {
                Some(quad.rect)
            }
            _ => None,
        })
        .collect();
    steppers.sort_by(|a, b| a.origin.y.total_cmp(&b.origin.y));
    assert_eq!(steppers.len(), 2, "the stacked pair paints two 24x24 quads");

    // Both rectangles sit inside the widget's hit bounds.
    let bounds = harness.bounds(node);
    for stepper in &steppers {
        assert!(
            stepper.origin.x >= bounds.origin.x
                && stepper.origin.y >= bounds.origin.y
                && stepper.max_x() <= bounds.max_x()
                && stepper.max_y() <= bounds.max_y(),
            "the painted stepper {stepper:?} escapes the widget bounds {bounds:?}"
        );
    }

    let read = |harness: &TestHarness| {
        harness
            .query(Role::SpinButton)
            .named("Count")
            .first()
            .numeric_value
            .expect("the field exposes its number")
    };

    // Each corner of the upper stepper is a hit: four presses step up four.
    let up = steppers[0];
    for (dx, dy) in [(0.5, 0.5), (23.5, 0.5), (0.5, 23.5), (23.5, 23.5)] {
        let before = read(&harness);
        harness.click(alacer_core::geom::Point::new(
            up.origin.x + dx,
            up.origin.y + dy,
        ));
        assert_eq!(
            read(&harness),
            before + 1.0,
            "the upper stepper corner ({dx}, {dy}) must hit"
        );
    }

    // The lower stepper mirrors: four corners step down four.
    let down = steppers[1];
    for (dx, dy) in [(0.5, 0.5), (23.5, 0.5), (0.5, 23.5), (23.5, 23.5)] {
        let before = read(&harness);
        harness.click(alacer_core::geom::Point::new(
            down.origin.x + dx,
            down.origin.y + dy,
        ));
        assert_eq!(
            read(&harness),
            before - 1.0,
            "the lower stepper corner ({dx}, {dy}) must hit"
        );
    }

    // One pixel left of the pair is the value word, not a stepper.
    let before = read(&harness);
    harness.click(alacer_core::geom::Point::new(
        up.origin.x - 1.0,
        up.origin.y + 12.0,
    ));
    assert_eq!(
        read(&harness),
        before,
        "outside the steppers writes nothing"
    );
}

/// The WCAG matrix agrees with the fixes: every focusable element's 2.4.7
/// and 2.5.8 cells are passes.
#[test]
fn the_matrix_records_the_focus_and_target_fixes() {
    for element in FOCUSABLE {
        let row = matrix_row(element).unwrap_or_else(|| panic!("{element}: no matrix row"));
        assert_eq!(
            row.verdict(Criterion::FocusVisible),
            Verdict::Pass,
            "{element}: 2.4.7 must be a pass"
        );
        assert_eq!(
            row.verdict(Criterion::TargetSize),
            Verdict::Pass,
            "{element}: 2.5.8 must be a pass"
        );
    }
    // The matrix is the registry's whole vocabulary, not just the controls.
    assert!(MATRIX.len() > 40);
}
