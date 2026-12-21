#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M239 exit criteria (§5, ADR-0189): bidi/RTL resolution and RTL-aware
//! editing.
//!
//! Parley resolves bidi for its own shaping, but the editing contract is
//! UTF-16 offsets and needs the resolved levels and the logical/visual
//! reorder as data. This suite pins the adopted `unicode-bidi` seam in
//! `alacer-text`:
//!
//! - fixed RTL and mixed Hebrew/Arabic + Latin examples resolve in the
//!   expected visual order;
//! - the logical/visual caret mapping is a bijection over scalar-value
//!   boundaries, round-trips, and orders caret stops left to right
//!   (proptest over mixed alphabets, surrogate pairs included);
//! - the reorder preserves the text content (a permutation of scalars);
//! - the seam's caret x closes against its own hit-test, and an RTL
//!   selection paints non-empty spans per visual run;
//! - editing across a bidi boundary keeps the logical selection
//!   consistent through the real pipeline;
//! - a mixed paragraph snapshot is stable.

use alacer_core::events::{Key, KeyEvent, KeyState, Modifiers};
use alacer_core::text_seam::{self, TextSeam as _};
use alacer_core::widget::Role;
use alacer_testing::TestHarness;
use alacer_text::ThreadLocalTextSeam;
use alacer_text::bidi::{BaseDirection, BidiParagraph};
use alacer_widgets::{BoxedWidget as _, Column, TextInput};
use proptest::prelude::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The suite's case budget: 256 by default, `ALACER_PROPTEST_CASES`
/// deepening it without a code change (the M161 convention).
fn config() -> ProptestConfig {
    let cases = std::env::var("ALACER_PROPTEST_CASES")
        .ok()
        .and_then(|raw| raw.parse::<u32>().ok())
        .unwrap_or(256);
    ProptestConfig::with_cases(cases)
}

/// The generator's alphabet: Latin, separators, digits, Hebrew, Arabic,
/// and a surrogate pair, so every case exercises multi-unit scalars as
/// well as bidi boundaries.
const ALPHABET: &[char] = &['a', 'b', 'c', ' ', '1', '-', 'א', 'ב', 'ג', 'ا', 'ب', '😀'];

/// A short mixed-direction run drawn from [`ALPHABET`].
fn mixed_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::sample::select(ALPHABET), 0..12)
        .prop_map(|chars| chars.into_iter().collect())
}

/// Every scalar-value boundary of `text`, in UTF-16 units.
fn boundaries(text: &str) -> Vec<usize> {
    let mut out = vec![0_usize];
    let mut unit = 0_usize;
    for ch in text.chars() {
        unit += ch.len_utf16();
        out.push(unit);
    }
    out
}

// ---- Fixed examples -----------------------------------------------------

#[test]
fn m239_fixed_rtl_and_mixed_examples_resolve() {
    let hebrew_text = "abc אבג";
    let hebrew = BidiParagraph::resolve(hebrew_text, BaseDirection::Auto);
    assert_eq!(hebrew.base_level(), 0, "Latin first, LTR base");
    assert!(hebrew.is_rtl(), "the Hebrew run is RTL");
    assert_eq!(hebrew.reorder(hebrew_text), "abc גבא");

    let arabic_text = "مرحبا";
    let arabic = BidiParagraph::resolve(arabic_text, BaseDirection::Auto);
    assert_eq!(arabic.base_level(), 1, "Arabic is RTL base");
    assert!(arabic.is_rtl());
    assert_eq!(arabic.reorder(arabic_text), "ابحرم");

    let mixed_text = "Hello مرحبا world";
    let mixed = BidiParagraph::resolve(mixed_text, BaseDirection::Auto);
    assert_eq!(mixed.base_level(), 0);
    let visual = mixed.reorder(mixed_text);
    assert!(
        visual.starts_with("Hello "),
        "the leading Latin stays: {visual}"
    );
    assert!(
        visual.ends_with(" world"),
        "the trailing Latin stays: {visual}"
    );

    let forced = BidiParagraph::resolve("abc", BaseDirection::Rtl);
    assert_eq!(forced.base_level(), 1);
    assert_eq!(
        forced.reorder("abc"),
        "abc",
        "an LTR run inside an RTL paragraph still reads LTR"
    );
}

// ---- Properties ---------------------------------------------------------

proptest! {
    #![proptest_config(config())]

    /// The caret mapping is a bijection over scalar-value boundaries: every
    /// boundary maps to a stop, every stop maps back to exactly its
    /// boundary (round-trip), the stops are exactly `0..=boundaries`, and
    /// the visual x is non-decreasing along the stop order.
    #[test]
    fn m239_logical_visual_mapping_is_a_bijection(text in mixed_text()) {
        let resolved = BidiParagraph::resolve(&text, BaseDirection::Auto);
        let mut stops = Vec::new();
        for boundary in boundaries(&text) {
            let stop = resolved
                .logical_to_visual(boundary)
                .expect("every scalar boundary maps");
            prop_assert_eq!(resolved.visual_to_logical(stop), Some(boundary));
            prop_assert!(resolved.visual_x(boundary).is_some());
            stops.push(stop);
        }
        let unique: HashSet<usize> = stops.iter().copied().collect();
        prop_assert_eq!(unique.len(), stops.len(), "no two boundaries share a stop");
        let mut sorted = stops.clone();
        sorted.sort_unstable();
        prop_assert_eq!(sorted, (0..stops.len()).collect::<Vec<_>>());

        let xs: Vec<usize> = (0..resolved.caret_stops())
            .map(|stop| {
                let boundary = resolved.visual_to_logical(stop).expect("stop maps back");
                resolved.visual_x(boundary).expect("the boundary has an x")
            })
            .collect();
        prop_assert!(xs.windows(2).all(|pair| pair[0] <= pair[1]), "stops are in visual order: {xs:?}");
    }

    /// The reorder is a permutation of the scalars (it moves text, never
    /// invents or drops it), and a run with no RTL level is unchanged.
    #[test]
    fn m239_reorder_preserves_the_text_content(text in mixed_text()) {
        let resolved = BidiParagraph::resolve(&text, BaseDirection::Auto);
        let visual = resolved.reorder(&text);
        let mut original: Vec<char> = text.chars().collect();
        let mut reordered: Vec<char> = visual.chars().collect();
        original.sort_unstable();
        reordered.sort_unstable();
        prop_assert_eq!(original, reordered);
        if !resolved.is_rtl() {
            prop_assert_eq!(visual, text);
        }
    }
}

// ---- The seam: caret x, hit-test closure, selection spans ---------------

#[test]
fn m239_caret_x_closes_against_the_hit_test() {
    text_seam::install(Rc::new(ThreadLocalTextSeam));
    let seam = ThreadLocalTextSeam;

    for text in ["abc אבג", "abc مرحبا", "a\u{1F600}ב"] {
        let points: Vec<(usize, f32)> = boundaries(text)
            .into_iter()
            .map(|boundary| (boundary, seam.caret_x(text, 16.0, boundary)))
            .collect();
        // Shared-x boundaries (the two affinities of one bidi edge) cannot
        // be told apart by a pointer; every unique x must close exactly.
        let mut counts: HashMap<u32, usize> = HashMap::new();
        for (_, x) in &points {
            *counts.entry(x.to_bits()).or_default() += 1;
        }
        for (boundary, x) in &points {
            let hit = seam.hit_test(text, 16.0, *x);
            let hit_x = seam.caret_x(text, 16.0, hit);
            assert!(
                (hit_x - x).abs() < 0.01,
                "{text:?}: hit at {x} landed on {hit} (x {hit_x})"
            );
            if counts[&x.to_bits()] == 1 {
                assert_eq!(hit, *boundary, "{text:?}: unique caret x round-trips");
            }
        }
    }
}

#[test]
fn m239_rtl_caret_walks_from_the_right_edge() {
    text_seam::install(Rc::new(ThreadLocalTextSeam));
    let seam = ThreadLocalTextSeam;
    let text = "אבג";
    let xs: Vec<f32> = (0..=3)
        .map(|boundary| seam.caret_x(text, 16.0, boundary))
        .collect();
    assert!(
        xs[0] > xs[1] && xs[1] > xs[2] && xs[2] > xs[3],
        "logical order walks left: {xs:?}"
    );
    assert!(xs[3].abs() < 0.01, "the logical end is the left edge");
    assert_eq!(
        seam.hit_test(text, 16.0, 0.0),
        3,
        "the left edge is the end"
    );
    assert_eq!(
        seam.hit_test(text, 16.0, xs[0] + 100.0),
        0,
        "past the right edge is the start"
    );
}

#[test]
fn m239_selection_spans_split_at_bidi_runs() {
    text_seam::install(Rc::new(ThreadLocalTextSeam));
    let seam = ThreadLocalTextSeam;
    let text = "abאב";
    let spans = seam.selection_spans(text, 16.0, 0, 4);
    assert_eq!(spans.len(), 2, "one span per visual run, got {spans:?}");
    let total = seam.layout_glyphs(text, 16.0, None).width;
    let left = spans
        .iter()
        .map(|span| span.0)
        .fold(f32::INFINITY, f32::min);
    let right = spans
        .iter()
        .map(|span| span.1)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        left.abs() < 0.01,
        "the highlight starts at the run origin, got {spans:?} (total {total})"
    );
    assert!((right - total).abs() < 0.01, "and ends at its width");
    assert!(
        spans.iter().all(|(start, end)| end > start),
        "no span is empty: the RTL run's highlight is its full width, got {spans:?}"
    );
    assert!(
        seam.selection_spans(text, 16.0, 2, 2).is_empty(),
        "an empty selection paints nothing"
    );
}

// ---- Editing across a bidi run -----------------------------------------

/// Mounts a focused input in the real pipeline and types `content`.
fn mount_input(harness: &mut TestHarness, content: &str) {
    let root = harness.mount(Column::new().boxed());
    let node = harness.add_child(root, TextInput::new("Search").boxed());
    harness.settle();
    harness.pipeline_mut().request_focus(node);
    harness.settle();
    if !content.is_empty() {
        harness.type_text(content);
    }
}

/// The input's reported `(anchor, caret)` selection, UTF-16 units.
fn selection(harness: &TestHarness) -> (usize, usize) {
    harness
        .selection(Role::TextInput, "Search")
        .expect("a focused, non-composing input reports its selection")
}

/// The input's committed value, read through the a11y tree.
fn value(harness: &TestHarness) -> String {
    harness
        .query(Role::TextInput)
        .named("Search")
        .first()
        .value
        .clone()
        .expect("an editable input carries its value")
}

/// A key press with these modifiers.
fn chord(key: Key, modifiers: Modifiers) -> KeyEvent {
    KeyEvent {
        key,
        state: KeyState::Pressed,
        modifiers,
        text: None,
    }
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

#[test]
fn m239_editing_across_a_bidi_run_keeps_the_logical_selection() {
    let mut harness = TestHarness::new(320.0, 160.0);
    mount_input(&mut harness, "abאב");
    assert_eq!(value(&harness), "abאב");
    assert_eq!(
        selection(&harness),
        (4, 4),
        "typing parks the caret at the end"
    );

    // Walk left through the RTL run: the offsets stay logical and never
    // enter a surrogate or a munged visual index.
    harness.press_key(Key::ArrowLeft);
    assert_eq!(selection(&harness), (3, 3));
    harness.press_key(Key::ArrowLeft);
    assert_eq!(selection(&harness), (2, 2), "the bidi boundary");
    harness.press_key(Key::ArrowLeft);
    assert_eq!(selection(&harness), (1, 1));

    // Extend back right across the boundary: anchor 1, caret 3.
    harness.key(&chord(Key::ArrowRight, shift()));
    harness.key(&chord(Key::ArrowRight, shift()));
    assert_eq!(selection(&harness), (1, 3));

    // Backspace consumes the logical range whole, across the bidi run.
    harness.press_key(Key::Backspace);
    assert_eq!(
        value(&harness),
        "aב",
        "the selected span went, nothing else"
    );
    assert_eq!(selection(&harness), (1, 1));

    // Insertion at the boundary lands in logical order.
    harness.type_text("X");
    assert_eq!(value(&harness), "aXב");
    assert_eq!(selection(&harness), (2, 2));
}

#[test]
fn m239_word_motions_stay_logical_through_mixed_text() {
    let mut harness = TestHarness::new(320.0, 160.0);
    mount_input(&mut harness, "ab אבג");
    assert_eq!(selection(&harness), (6, 6));

    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    harness.key(&chord(Key::ArrowLeft, alt));
    assert_eq!(
        selection(&harness),
        (3, 3),
        "hop to the Hebrew word's start"
    );
    harness.key(&chord(Key::ArrowLeft, alt));
    assert_eq!(
        selection(&harness),
        (0, 0),
        "then to the Latin word's start"
    );
}

// ---- The snapshot -------------------------------------------------------

#[test]
fn m239_mixed_paragraph_snapshot_is_stable() {
    let mut harness = TestHarness::new(320.0, 120.0);
    mount_input(&mut harness, "Hello אבג مرحبا");
    harness.snapshot("m239_mixed_paragraph");
}
