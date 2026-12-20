#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M169 exit-criteria integration tests (§7, ADR-0173): geometry guards.
//!
//! Every public geometry door is fed arbitrary `f32` bit patterns — NaN,
//! both infinities, `-0.0`, subnormals, and ordinary numbers alike — and the
//! suite asserts the three contracts the guards promise:
//!
//! 1. **No panic.** Every door is total: it refuses or sanitizes, never
//!    unwinds on a number.
//! 2. **The tree stays honest.** After a tick, every published bound is
//!    finite, every size non-negative, and every child's origin sits at or
//!    beyond its parent's (the publish recursion can only add a
//!    non-negative Taffy location).
//! 3. **A finite input is never changed.** A finite, non-negative geometry
//!    value passes the sanitizers bit-for-bit (compared by `==`, so `-0.0`
//!    and `0.0` are one value), and a finite viewport is never refused.
//!
//! The hand-run bugs the properties pin are named in the ADR: an infinite
//! viewport published `Rect(inf × 300)` into the arena, and a non-finite
//! damage rect was either merged as NaN or silently dropped (under-paint).
//!
//! The strategies stay small on purpose: 256 cases per property, each case's
//! tree a handful of nodes. `ALACER_PROPTEST_CASES` deepens the run without a
//! code change; shrinking is on.

use alacer_core::Arena;
use alacer_core::arena::NodeId;
use alacer_core::damage::DamageBuilder;
use alacer_core::geom::{self, Point, Rect, Size};
use alacer_core::mask::Change;
use alacer_core::passes::PassPipeline;
use alacer_core::style::{MeasureSpec, Size2, Style, TextSpec};
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_testing::TestHarness;
use proptest::prelude::*;
use std::sync::{Arc, Mutex};

/// The suite's case budget: 256 by default (proptest's own default), with a
/// harness knob so a deeper run is an environment variable, not an edit.
fn config() -> ProptestConfig {
    let cases = std::env::var("ALACER_PROPTEST_CASES")
        .ok()
        .and_then(|raw| raw.parse::<u32>().ok())
        .unwrap_or(256);
    ProptestConfig::with_cases(cases)
}

/// Every `f32` bit pattern: NaN payloads, infinities, signed zero,
/// subnormals, and the ordinary numbers all reachable.
fn any_f32() -> impl Strategy<Value = f32> {
    any::<u32>().prop_map(f32::from_bits)
}

/// The interesting corners beside the uniform draw, so a rare NaN is
/// reached often rather than once in a blue moon.
fn interesting_f32() -> impl Strategy<Value = f32> {
    prop_oneof![
        any_f32(),
        Just(f32::NAN),
        Just(-f32::NAN),
        Just(f32::INFINITY),
        Just(f32::NEG_INFINITY),
        Just(0.0),
        Just(-0.0),
        Just(f32::MIN_POSITIVE),
        Just(-f32::MIN_POSITIVE),
        Just(f32::MAX),
        Just(f32::MIN),
        -4096.0_f32..4096.0,
    ]
}

fn any_size() -> impl Strategy<Value = Size> {
    (interesting_f32(), interesting_f32()).prop_map(|(width, height)| Size::new(width, height))
}

fn any_rect() -> impl Strategy<Value = Rect> {
    (
        interesting_f32(),
        interesting_f32(),
        interesting_f32(),
        interesting_f32(),
    )
        .prop_map(|(x, y, width, height)| Rect::new(Point::new(x, y), Size::new(width, height)))
}

/// A viewport the guard accepts: finite and non-negative on both axes.
fn honest_viewport() -> impl Strategy<Value = Size> {
    any_size().prop_filter("finite non-negative", |size| {
        geom::size_is_finite(*size) && size.width >= 0.0 && size.height >= 0.0
    })
}

/// A viewport the guard must refuse: non-finite or negative on some axis.
fn malformed_viewport() -> impl Strategy<Value = Size> {
    any_size().prop_filter("non-finite or negative", |size| {
        !geom::size_is_finite(*size) || size.width < 0.0 || size.height < 0.0
    })
}

/// A widget whose style, measure spec, and (optionally) shared style cell the
/// properties churn.
struct Probe {
    style: Style,
    shared: Option<Arc<Mutex<Style>>>,
    spec: Option<MeasureSpec>,
}

impl Probe {
    fn with_style(style: Style) -> Self {
        Self {
            style,
            shared: None,
            spec: None,
        }
    }

    fn with_spec(spec: MeasureSpec) -> Self {
        Self {
            style: Style::default(),
            shared: None,
            spec: Some(spec),
        }
    }

    fn churnable(style: Style) -> (Self, Arc<Mutex<Style>>) {
        let cell = Arc::new(Mutex::new(style.clone()));
        (
            Self {
                style,
                shared: Some(Arc::clone(&cell)),
                spec: None,
            },
            cell,
        )
    }
}

impl Widget for Probe {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("probe")
    }

    fn style(&self) -> Style {
        match &self.shared {
            Some(cell) => cell.lock().expect("style cell").clone(),
            None => self.style.clone(),
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        self.spec.clone()
    }
}

/// The tree contract, checked over one arena: every bound finite, every size
/// non-negative, every child origin at or beyond its parent's. Returns the
/// first violation, `None` when the tree is honest.
fn tree_violation(arena: &Arena) -> Option<String> {
    let mut stack: Vec<NodeId> = arena.root().into_iter().collect();
    while let Some(node) = stack.pop() {
        if let Some(bounds) = arena.bounds(node) {
            if !geom::rect_is_finite(bounds) {
                return Some(format!("node {node:?} has non-finite bounds {bounds:?}"));
            }
            if bounds.size.width < 0.0 || bounds.size.height < 0.0 {
                return Some(format!("node {node:?} has negative size {bounds:?}"));
            }
            if let Some(parent) = arena.parent(node)
                && let Some(parent_bounds) = arena.bounds(parent)
                && (bounds.origin.x < parent_bounds.origin.x
                    || bounds.origin.y < parent_bounds.origin.y)
            {
                return Some(format!(
                    "node {node:?} at {bounds:?} sits before its parent at {parent_bounds:?}"
                ));
            }
        }
        stack.extend(arena.children(node).iter().copied());
    }
    None
}

/// Every node's id and bounds, in walk order — the before/after snapshot a
/// refusal must not disturb.
fn bounds_snapshot(pipeline: &PassPipeline) -> Vec<(u64, Option<Rect>)> {
    let arena = pipeline.arena();
    let mut out = Vec::new();
    arena.for_each_pre_order(&mut |id, _slot| out.push((id.raw(), arena.bounds(id))));
    out
}

proptest! {
    #![proptest_config(config())]

    // --- The pure geometry helpers ---------------------------------------

    /// The sanitizers are total and only touch what is malformed: a finite,
    /// non-negative rect comes back exactly as it went in.
    #[test]
    fn sanitizers_leave_finite_geometry_unchanged(rect in any_rect()) {
        let clean = geom::sanitize_rect(rect);
        prop_assert!(geom::rect_is_finite(clean), "sanitized rect must be finite: {clean:?}");
        prop_assert!(clean.size.width >= 0.0 && clean.size.height >= 0.0);
        if geom::rect_is_finite(rect) && rect.size.width >= 0.0 && rect.size.height >= 0.0 {
            prop_assert_eq!(clean, rect, "finite geometry is untouched");
        }
    }

    /// Pixel snapping answers either nothing or a finite, non-negative,
    /// frame-bounded rect.
    #[test]
    fn snap_names_only_finite_pixels(
        region in any_rect(),
        width in any::<u32>(),
        height in any::<u32>(),
    ) {
        if let Some(snapped) = geom::snap_region_to_pixels(&region, width, height) {
            prop_assert!(geom::rect_is_finite(snapped), "snapped {snapped:?}");
            prop_assert!(snapped.size.width >= 0.0 && snapped.size.height >= 0.0);
            prop_assert!(snapped.origin.x >= 0.0 && snapped.origin.y >= 0.0);
        }
    }

    /// Damage never carries a non-finite region, and a malformed input is
    /// never silently dropped: it escalates to the full-frame fallback.
    #[test]
    fn damage_is_finite_or_full(rects in prop::collection::vec(any_rect(), 0..5), viewport in any_size()) {
        let mut builder = DamageBuilder::new();
        for rect in &rects {
            builder.add(*rect);
        }
        let damage = builder.finish(viewport);
        for region in damage.regions(viewport) {
            prop_assert!(geom::rect_is_finite(region), "region {region:?}");
            prop_assert!(region.size.width >= 0.0 && region.size.height >= 0.0);
        }
        let malformed = rects.iter().any(|rect| !geom::rect_is_finite(*rect))
            || !geom::size_is_finite(viewport)
            || viewport.width <= 0.0
            || viewport.height <= 0.0;
        if malformed {
            prop_assert!(damage.is_full(), "malformed geometry must repaint everything");
        }
    }

    /// The paint-extent helpers hand damage only finite, non-negative rects.
    #[test]
    fn paint_extents_stay_finite(rect in any_rect(), margin in interesting_f32()) {
        let inflated = alacer_core::scene::inflate(rect, margin);
        prop_assert!(geom::rect_is_finite(inflated), "inflated {inflated:?}");
        prop_assert!(inflated.size.width >= 0.0 && inflated.size.height >= 0.0);
        if geom::rect_is_finite(rect) && rect.size.width >= 0.0 && rect.size.height >= 0.0 {
            prop_assert_eq!(
                alacer_core::scene::inflate(rect, 0.0),
                rect,
                "a zero margin is the identity on honest geometry"
            );
        }
    }

    /// The cast seam is total and monotone: no bit pattern panics, and a
    /// larger finite input never casts smaller.
    #[test]
    fn float_casts_are_total_and_monotone(a in interesting_f32(), b in interesting_f32()) {
        let _ = alacer_core::num::f32_to_u8(a);
        let _ = alacer_core::num::f32_to_u32(a);
        let _ = alacer_core::num::f32_to_i32(a);
        let _ = alacer_core::num::f32_to_usize(a);
        if a.is_finite() && b.is_finite() {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            prop_assert!(alacer_core::num::f32_to_u32(lo) <= alacer_core::num::f32_to_u32(hi));
            prop_assert!(alacer_core::num::f32_to_i32(lo) <= alacer_core::num::f32_to_i32(hi));
        }
    }

    /// A value range and a scroll position carrying non-finite numbers are
    /// sanitized: finite walls, and a step that is either positive or absent.
    #[test]
    fn range_and_scroll_facts_sanitize(
        min in any_f64(),
        max in any_f64(),
        step in any_f64(),
        offset in interesting_f32(),
        span in interesting_f32(),
    ) {
        let range = alacer_core::widget::ValueRange::new(min, max)
            .with_step(step)
            .sanitized();
        prop_assert!(range.min.is_finite() && range.max.is_finite());
        prop_assert!(range.step.is_none_or(|step| step.is_finite() && step > 0.0));

        let position = alacer_core::widget::ScrollPosition {
            vertical: Some(alacer_core::widget::ScrollAxisPosition {
                offset,
                max: span,
            }),
            horizontal: None,
        }
        .sanitized();
        let vertical = position.vertical.expect("the axis rides");
        prop_assert!(vertical.offset.is_finite() && vertical.max.is_finite());
        prop_assert!(vertical.max >= 0.0);
    }

    // --- The pipeline doors (a real pipeline per case) -------------------

    /// A malformed viewport is refused before any pass runs, and the tree is
    /// exactly as it was.
    #[test]
    fn a_malformed_viewport_is_refused_and_changes_nothing(bad in malformed_viewport()) {
        let mut harness = TestHarness::new(64.0, 48.0);
        let root = harness.mount(Box::new(alacer_widgets::Column::new()));
        let _ = harness.add_child(root, Box::new(alacer_widgets::Label::new("hello")));
        harness.tick();
        let before = bounds_snapshot(harness.pipeline());

        let result = harness.pipeline_mut().tick(bad);
        prop_assert!(result.is_err(), "{bad:?} must be refused");
        prop_assert_eq!(bounds_snapshot(harness.pipeline()), before, "a refusal changes nothing");
    }

    /// A finite, non-negative viewport is never refused, and the tree it lays
    /// out is honest: finite bounds, non-negative sizes, consistent
    /// parentage.
    #[test]
    fn a_finite_viewport_keeps_the_tree_honest(viewport in honest_viewport()) {
        let mut harness = TestHarness::new(64.0, 48.0);
        let root = harness.mount(Box::new(alacer_widgets::Column::new().gap(4.0).padding(2.0)));
        let _ = harness.add_child(root, Box::new(alacer_widgets::Label::new("first")));
        let _ = harness.add_child(root, Box::new(alacer_widgets::Label::new("second")));

        let result = harness.pipeline_mut().tick(viewport);
        prop_assert!(result.is_ok(), "finite viewport {viewport:?} refused: {result:?}");
        let violation = tree_violation(harness.pipeline().arena());
        prop_assert!(violation.is_none(), "{}", violation.unwrap_or_default());
    }

    /// Arbitrary style numbers at mount (the layout-request door): the mapped
    /// style and the published tree stay honest.
    #[test]
    fn non_finite_style_numbers_keep_layout_finite(
        grow in interesting_f32(),
        shrink in interesting_f32(),
        size in interesting_f32(),
        min in interesting_f32(),
        max in interesting_f32(),
        padding in interesting_f32(),
        gap in interesting_f32(),
    ) {
        let style = Style {
            grow,
            shrink,
            size: Size2 { width: Some(size), height: Some(size) },
            min_size: Size2 { width: Some(min), height: Some(min) },
            max_size: Size2 { width: Some(max), height: Some(max) },
            padding,
            gap,
            ..Style::default()
        };
        let mut harness = TestHarness::new(64.0, 48.0);
        let root = harness.mount(Box::new(Probe::with_style(Style::column())));
        let child = harness.add_child(root, Box::new(Probe::with_style(style)));
        let _ = harness.add_child(child, Box::new(Probe::with_style(Style {
            size: Size2::uniform(size),
            ..Style::default()
        })));

        let result = harness.pipeline_mut().tick(Size::new(64.0, 48.0));
        prop_assert!(result.is_ok(), "styles must never fail a frame: {result:?}");
        let violation = tree_violation(harness.pipeline().arena());
        prop_assert!(violation.is_none(), "{}", violation.unwrap_or_default());
    }

    /// A warm tree churned to non-finite style numbers re-lays out honestly
    /// (the incremental path, not just the first build).
    #[test]
    fn a_churned_non_finite_style_cannot_corrupt_a_warm_tree(
        padding in interesting_f32(),
        gap in interesting_f32(),
        grow in interesting_f32(),
    ) {
        let (probe, cell) = Probe::churnable(Style::column());
        let mut harness = TestHarness::new(64.0, 48.0);
        let root = harness.mount(Box::new(probe));
        let _ = harness.add_child(root, Box::new(Probe::with_style(Style::default())));
        harness.tick();

        *cell.lock().expect("style cell") = Style { padding, gap, grow, ..Style::default() };
        {
            let mut guard = harness.pipeline_mut().arena_mut().mutate(root);
            guard.request(Change::LAYOUT);
        }
        let result = harness.pipeline_mut().tick(Size::new(64.0, 48.0));
        prop_assert!(result.is_ok(), "churn must never fail a frame: {result:?}");
        let violation = tree_violation(harness.pipeline().arena());
        prop_assert!(violation.is_none(), "{}", violation.unwrap_or_default());
    }

    /// A measure request naming non-finite numbers (fixed size, text font
    /// size) is no size: the measured tree stays honest.
    #[test]
    fn a_non_finite_measure_is_no_size(size in any_size(), font_size in interesting_f32()) {
        let mut harness = TestHarness::new(64.0, 48.0);
        let root = harness.mount(Box::new(Probe::with_spec(MeasureSpec::Fixed(size))));
        let _ = harness.add_child(root, Box::new(Probe::with_spec(MeasureSpec::Text(TextSpec {
            text: "hello".to_string(),
            font_id: 0,
            font_size,
        }))));

        let result = harness.pipeline_mut().tick(Size::new(64.0, 48.0));
        prop_assert!(result.is_ok(), "a measure must never fail a frame: {result:?}");
        let violation = tree_violation(harness.pipeline().arena());
        prop_assert!(violation.is_none(), "{}", violation.unwrap_or_default());
    }
}

/// Arbitrary `f64` bit patterns, the value tier's currency.
fn any_f64() -> impl Strategy<Value = f64> {
    any::<u64>().prop_map(f64::from_bits)
}
