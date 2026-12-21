#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M280 exit-criteria integration tests (ADR-0208): the WCAG 2.2 AA
//! mapping and the G25 contrast/target-size gate.
//!
//! The matrix and the helpers live in [`alacer_testing::wcag`]; this suite
//! makes them executable:
//!
//! - **coverage** — every element `alacer_widgets::default_registry`
//!   registers has a matrix row (the registry source is parsed, so a new
//!   element cannot land without a row), and the doc's matrix table names
//!   the same set;
//! - **vocabulary** — every cell is one of the four verdicts, and every
//!   non-pass verdict carries a non-empty reason;
//! - **contrast** — every `Required` pair meets its AA minimum, the
//!   `AcceptedFailure` set is exactly the documented one, and a known-bad
//!   pair is refused;
//! - **target size** — every interactive widget is re-measured through the
//!   harness, and the undersized set is exactly the pinned exceptions.

use alacer_core::color::Color;
use alacer_core::widget::Widget;
use alacer_testing::TestHarness;
use alacer_testing::wcag::{
    ContentKind, Criterion, MATRIX, PairStatus, TARGET_SIZES, TargetSize, Verdict, audit,
    canonical_pairs, check_contrast, matrix_row, required_failures,
};
use alacer_widgets::{
    BoxedWidget as _, Button, Checkbox, Column, Link, MenuItem, Radio, Row, Slider, SpinButton,
    Switch, Tab, TextInput,
};

/// The registry source: the element vocabulary the matrix must cover.
const REGISTRY_SOURCE: &str = include_str!("../../alacer-widgets/src/registry.rs");

/// The published mapping doc: its matrix table must agree with [`MATRIX`].
const WCAG_DOC: &str = include_str!("../../../docs/production/a11y/wcag.md");

/// Every element name `default_registry` registers, parsed from the
/// `registry.register("name", …)` call sites.
fn registry_elements() -> Vec<&'static str> {
    REGISTRY_SOURCE
        .lines()
        .filter_map(|line| {
            let rest = line.split("registry.register(\"").nth(1)?;
            rest.split('"').next()
        })
        .collect()
}

/// The element names in the doc's matrix table, parsed between the
/// `matrix:start` / `matrix:end` markers.
fn documented_elements() -> Vec<&'static str> {
    let mut inside = false;
    let mut names = Vec::new();
    for line in WCAG_DOC.lines() {
        if line.contains("matrix:start") {
            inside = true;
            continue;
        }
        if line.contains("matrix:end") {
            break;
        }
        if inside
            && let Some(rest) = line.strip_prefix("| `")
            && let Some(name) = rest.split('`').next()
        {
            names.push(name);
        }
    }
    names
}

/// Every registry element has exactly one matrix row, and no row is stale.
#[test]
fn every_registry_element_has_a_matrix_row() {
    let registry = registry_elements();
    assert!(
        registry.len() > 40,
        "the registry parse found {} elements",
        registry.len()
    );

    for element in &registry {
        assert!(
            matrix_row(element).is_some(),
            "registry element {element:?} has no matrix row"
        );
    }
    for row in MATRIX {
        assert!(
            registry.contains(&row.element),
            "matrix row {:?} names no registry element",
            row.element
        );
    }

    let mut unique = registry.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), registry.len(), "registry names are unique");
    assert_eq!(unique.len(), MATRIX.len(), "one row per element");
}

/// The published doc's matrix names the same elements as the code matrix.
#[test]
fn the_doc_matrix_covers_the_same_elements() {
    let documented = documented_elements();
    assert!(!documented.is_empty(), "the doc matrix parsed empty");
    let mut documented = documented;
    documented.sort_unstable();
    let mut coded: Vec<&str> = MATRIX.iter().map(|row| row.element).collect();
    coded.sort_unstable();
    assert_eq!(documented, coded, "the doc and the code matrix disagree");
}

/// Every cell is one of the four verdicts, and every non-pass verdict states
/// a non-empty reason.
#[test]
fn every_matrix_verdict_is_from_the_vocabulary() {
    for row in MATRIX {
        assert_eq!(row.verdicts.len(), Criterion::COUNT, "{}", row.element);
        for criterion in Criterion::ALL {
            let verdict = row.verdict(criterion);
            assert!(
                matches!(verdict.code(), "P" | "F" | "N" | "U"),
                "{} / {}: {:?}",
                row.element,
                criterion.id(),
                verdict
            );
            match verdict {
                Verdict::Pass => assert_eq!(verdict.reason(), None),
                other => assert!(
                    other.reason().is_some_and(|reason| !reason.is_empty()),
                    "{} / {}: {:?} needs a reason",
                    row.element,
                    criterion.id(),
                    other
                ),
            }
        }
    }
}

/// Every criterion the doc promises is mapped, once.
#[test]
fn the_matrix_maps_each_criterion_once() {
    let mut ids: Vec<&str> = Criterion::ALL.iter().map(|c| c.id()).collect();
    assert_eq!(ids.len(), 9);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 9, "the nine criterion ids are distinct");
    for (index, criterion) in Criterion::ALL.iter().enumerate() {
        assert_eq!(criterion.index(), index, "{criterion:?}");
        assert_ne!(criterion.title(), "");
    }
}

/// Every `Required` pair meets its AA minimum; the `AcceptedFailure` set is
/// exactly the documented one; every `Exempt` pair gives a reason.
#[test]
fn the_contrast_helper_passes_every_required_pair() {
    let pairs = canonical_pairs();
    let failures = required_failures(&pairs);
    assert!(failures.is_empty(), "required pairs below AA: {failures:?}");

    let verdicts = audit(&pairs);
    let mut accepted: Vec<&str> = verdicts
        .iter()
        .filter(|verdict| matches!(verdict.pair.status, PairStatus::AcceptedFailure(_)))
        .map(|verdict| verdict.pair.name)
        .collect();
    accepted.sort_unstable();
    assert_eq!(
        accepted,
        [
            "border outline on panel",
            "border outline on surface",
            "menu surface on window surface",
            "muted text on surface",
        ],
        "the accepted failures are pinned: a new one must be argued in the ADR"
    );

    let mut exempt = 0;
    for verdict in &verdicts {
        if let PairStatus::Exempt(reason) = verdict.pair.status {
            exempt += 1;
            assert!(
                !reason.is_empty(),
                "{}: an exemption needs a reason",
                verdict.pair.name
            );
        }
        if matches!(verdict.pair.status, PairStatus::Required) {
            assert!(verdict.meets(), "{}: {}", verdict.pair.name, verdict.ratio);
        }
    }
    assert_eq!(exempt, 1, "one exemption, the disabled pair");
}

/// The checker refuses pairs below the minimum, for both content kinds, and
/// accepts a pair above it.
#[test]
fn a_known_bad_pair_is_refused() {
    let bad_text = Color::rgb(120, 120, 120);
    let refused = check_contrast(bad_text, Color::WHITE, ContentKind::Text);
    assert!(refused.is_err(), "grey 120 on white must fail 4.5:1");
    let failure = refused.unwrap_err();
    assert!((failure.minimum - 4.5).abs() < f64::EPSILON);
    assert!(failure.ratio < 4.5);

    let bad_non_text = Color::rgb(160, 160, 160);
    assert!(
        check_contrast(bad_non_text, Color::WHITE, ContentKind::NonText).is_err(),
        "grey 160 on white must fail 3:1"
    );

    let good = check_contrast(Color::BLACK, Color::WHITE, ContentKind::Text);
    let ratio = good.expect("black on white passes");
    assert!(
        (ratio - 21.0).abs() < f64::EPSILON,
        "black on white is the maximum ratio"
    );

    // The ratio is symmetric and bounded.
    let forward = alacer_testing::wcag::contrast_ratio(Color::BLACK, Color::WHITE);
    let backward = alacer_testing::wcag::contrast_ratio(Color::WHITE, Color::BLACK);
    assert!(
        (forward - backward).abs() < f64::EPSILON,
        "the ratio is symmetric"
    );
    // A translucent foreground is composited before measuring: the selection
    // tint over the surface is far lighter than the raw accent.
    let tinted = alacer_testing::wcag::composite(
        alacer_core::theme::Palette::CANON.selection,
        alacer_core::theme::Palette::CANON.surface,
    );
    assert_ne!(tinted, alacer_core::theme::Palette::CANON.selection);
    assert_eq!(tinted.a, 255, "the composite is opaque");
}

/// The widget factory the target-size audit mounts: one per interactive
/// element, `None` for elements with no mountable control.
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

/// The laid-out height of one widget as a child of a column (the intrinsic
/// height: the column stretches only the cross axis).
fn measured_height(element: &str) -> Option<f32> {
    let widget = interactive(element)?;
    let mut harness = TestHarness::new(400.0, 400.0);
    let root = harness.mount(Column::new().boxed());
    let node = harness.add_child(root, widget);
    harness.settle();
    Some(harness.bounds(node).height())
}

/// The laid-out width of one widget as a child of a row (the intrinsic
/// width: the row stretches only the cross axis).
fn measured_width(element: &str) -> Option<f32> {
    let widget = interactive(element)?;
    let mut harness = TestHarness::new(400.0, 400.0);
    let root = harness.mount(Row::new().boxed());
    let node = harness.add_child(root, widget);
    harness.settle();
    Some(harness.bounds(node).width())
}

/// The field entry for `element`.
fn field_entry(element: &str) -> Option<&'static TargetSize> {
    TARGET_SIZES
        .iter()
        .find(|entry| entry.element == element && entry.part == "field")
}

/// The target-size audit: every mountable interactive widget's measured
/// verdict agrees with the documented one, and the undersized set is exactly
/// the pinned exceptions.
#[test]
fn every_interactive_widget_meets_the_target_size_or_records_an_exception() {
    let undersized: Vec<&TargetSize> = TARGET_SIZES.iter().filter(|e| !e.meets()).collect();
    assert!(
        undersized.is_empty(),
        "M284 fixed every undersized target; a new one must be argued in an ADR: {undersized:?}"
    );
    for entry in TARGET_SIZES {
        assert_eq!(
            entry.meets(),
            entry.accepted_below_minimum.is_none(),
            "{} / {}: a verdict and its disposition must agree",
            entry.element,
            entry.part
        );
    }

    let mut measured = 0;
    for element in [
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
    ] {
        let Some(entry) = field_entry(element) else {
            panic!("{element}: no target-size entry");
        };
        let (Some(width), Some(height)) = (measured_width(element), measured_height(element))
        else {
            panic!("{element}: not mountable");
        };
        let meets = width >= alacer_testing::wcag::TARGET_SIZE_MINIMUM
            && height >= alacer_testing::wcag::TARGET_SIZE_MINIMUM;
        assert_eq!(
            entry.meets(),
            meets,
            "{element}: documented {entry:?} but measured {width}x{height}"
        );
        measured += 1;
    }
    assert_eq!(measured, 10, "the audit mounts every interactive element");
}
