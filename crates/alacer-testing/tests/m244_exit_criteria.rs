#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M244 exit criteria (§5, ADR-0199): UAX #14 line breaking.
//!
//! The shaper is parley, whose line breaking is ICU's UAX #14 segmenter. This
//! suite pins the contract end-to-end through `alacer-text`'s diagnostic
//! doors (`line_break_opportunities`, `line_ranges`):
//!
//! - a break table of representative UAX #14 situations (spaces, hyphens,
//!   CJK ideographs, punctuation, quotes, emoji ZWJ sequences, no-break
//!   space, word joiner, zero-width space, regional indicators, tabs);
//! - CJK kinsoku: a line never starts with closing punctuation and never
//!   ends with opening punctuation, swept over a mixed alphabet at widths
//!   narrow enough to force breaks;
//! - hyphenation: no automatic hyphenation, explicit soft hyphens honored
//!   and zero-width.

use alacer_text::TextContext;

/// The break opportunities (UTF-16 offsets) of `text` at 16 px.
fn opportunities(text: &str) -> Vec<usize> {
    TextContext::new().line_break_opportunities(text, 16.0)
}

/// The UTF-16 line ranges of `text` at 16 px wrapped at `width`.
fn lines(text: &str, width: f32) -> Vec<(usize, usize)> {
    TextContext::new().line_ranges(text, 16.0, width)
}

/// The character starting at UTF-16 `offset`, if the offset is a boundary.
fn char_at(text: &str, offset: usize) -> Option<char> {
    let mut unit = 0;
    for ch in text.chars() {
        if unit == offset {
            return Some(ch);
        }
        unit += ch.len_utf16();
    }
    None
}

/// The character ending at UTF-16 `offset`, if the offset is a boundary.
fn char_before(text: &str, offset: usize) -> Option<char> {
    let mut unit = 0;
    let mut previous = None;
    for ch in text.chars() {
        if unit == offset {
            break;
        }
        unit += ch.len_utf16();
        previous = Some(ch);
    }
    (unit == offset).then_some(previous).flatten()
}

// ---- The break table ----------------------------------------------------

/// Representative UAX #14 situations and the break positions parley takes.
///
/// Positions are UTF-16 offsets strictly inside the run (0 and the end are
/// never opportunities). The table is the contract: a parley upgrade that
/// moves any of these is a real behavior change, not a test detail.
const BREAK_TABLE: &[(&str, &str, &[usize])] = &[
    // Spaces: break after the space run, never inside it.
    ("one space", "a b", &[2]),
    ("two spaces", "abc  def", &[5]),
    ("words", "aa bb cc", &[3, 6]),
    // Hyphens: BA breaks after.
    ("hyphen", "a-b", &[2]),
    ("two hyphens", "a-b-c", &[2, 4]),
    // Ideographs: ID breaks between every pair.
    ("ideographs", "漢字漢字", &[1, 2, 3]),
    // Opening punctuation sticks to what follows; closing punctuation to
    // what precedes.
    ("quoted ideograph", "「漢」", &[]),
    ("parenthesized ideograph", "（漢）", &[]),
    ("opening before ideograph", "漢「字」", &[1]),
    ("closing after ideograph", "漢。漢", &[2]),
    ("comma after ideograph", "漢、字", &[2]),
    ("kana comma", "あ、い", &[2]),
    ("leading closing punctuation", "。漢", &[1]),
    ("leading closing bracket", "」漢", &[1]),
    // Non-breaking space and word joiner suppress; zero-width space allows.
    ("no-break space", "a\u{00A0}b", &[]),
    ("word joiner", "a\u{2060}b", &[]),
    ("zero-width space", "a\u{200B}b", &[2]),
    // One grapheme, one emoji ZWJ sequence: no break inside it.
    ("emoji ZWJ", "👨‍👩‍👧‍👦x", &[11]),
    // Regional indicators pair into flags; the pair boundary breaks.
    ("flag pair", "🇯🇵🇺🇸", &[4]),
    // Other classes: SY breaks after, BA (tab) after, B2 both sides.
    ("slash", "a/b", &[2]),
    ("tab", "a\tb", &[2]),
    ("em dash", "a\u{2014}b", &[1, 2]),
];

#[test]
fn m244_break_table_matches_uax14() {
    for (label, text, expected) in BREAK_TABLE {
        assert_eq!(
            opportunities(text),
            *expected,
            "{label}: {text:?} break positions"
        );
    }
}

// ---- CJK kinsoku --------------------------------------------------------

/// Characters that may not start a line (行頭禁則): closing brackets and
/// clause punctuation.
const CLOSING: &[char] = &['。', '、', '）', '」', '〕', '】'];

/// Characters that may not end a line (行末禁則): opening brackets.
const OPENING: &[char] = &['（', '「', '〔', '【'];

/// The sweep alphabet: ideographs, kana, and both forbidden punctuation
/// families, so adjacent pairs exercise every rule interaction.
const PIECES: &[char] = &['漢', '字', '。', '、', '）', '」', '（', '「', 'あ', 'ー'];

#[test]
fn m244_cjk_kinsoku_never_breaks_forbidden() {
    let mut ctx = TextContext::new();
    let mut forced_breaks = 0_usize;
    for a in PIECES {
        for b in PIECES {
            for c in PIECES {
                for d in PIECES {
                    let text: String = [a, b, c, d].iter().copied().collect();
                    for width in [4.0_f32, 8.0, 12.0, 16.0, 24.0, 32.0] {
                        let ranges = ctx.line_ranges(&text, 16.0, width);
                        if ranges.len() > 1 {
                            forced_breaks += 1;
                        }
                        for pair in ranges.windows(2) {
                            let ends_with = char_before(&text, pair[0].1);
                            let starts_with = char_at(&text, pair[1].0);
                            assert!(
                                !ends_with.is_some_and(|ch| OPENING.contains(&ch)),
                                "line ends with opening punctuation: {text:?} at {width}px -> {ranges:?}"
                            );
                            assert!(
                                !starts_with.is_some_and(|ch| CLOSING.contains(&ch)),
                                "line starts with closing punctuation: {text:?} at {width}px -> {ranges:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(forced_breaks > 0, "the sweep must actually force breaks");
}

#[test]
fn m244_narrow_width_never_lands_closing_punctuation_at_line_start() {
    // Narrower than two ideographs: the breaker must move past `。`/`」`
    // rather than putting either at the head of the next line.
    for text in ["漢。漢", "漢」漢", "字、字", "あ）あ"] {
        let ranges = lines(text, 20.0);
        assert!(ranges.len() > 1, "{text:?} is forced to wrap: {ranges:?}");
        for pair in ranges.windows(2) {
            let starts_with = char_at(text, pair[1].0);
            assert!(
                !starts_with.is_some_and(|ch| CLOSING.contains(&ch)),
                "{text:?}: a line starts with {starts_with:?} -> {ranges:?}"
            );
        }
    }
}

#[test]
fn m244_narrow_width_never_ends_opening_punctuation() {
    for text in ["漢「字", "字（漢", "あ〔い"] {
        let ranges = lines(text, 20.0);
        for pair in ranges.windows(2) {
            let ends_with = char_before(text, pair[0].1);
            assert!(
                !ends_with.is_some_and(|ch| OPENING.contains(&ch)),
                "{text:?}: a line ends with {ends_with:?} -> {ranges:?}"
            );
        }
    }
}

// ---- Hyphenation refusal ------------------------------------------------

#[test]
fn m244_no_automatic_hyphenation() {
    let word = "supercalifragilistic";
    assert_eq!(opportunities(word), [], "no dictionary hyphenation points");
    let ranges = lines(word, 10.0);
    assert_eq!(
        ranges,
        vec![(0, word.len())],
        "without a break opportunity the word overflows as one line"
    );
}

#[test]
fn m244_soft_hyphen_is_honored_and_zero_width() {
    let text = "ab\u{00AD}cd";
    assert_eq!(
        opportunities(text),
        [3],
        "U+00AD is an explicit opportunity"
    );
    let mut ctx = TextContext::new();
    let with = ctx.layout_text(text, 16.0, None).width;
    let without = ctx.layout_text("abcd", 16.0, None).width;
    assert_eq!(with, without, "the soft hyphen paints no width");
    let ranges = ctx.line_ranges(text, 16.0, 17.0);
    assert_eq!(ranges.len(), 2, "the narrow width takes the soft hyphen");
    assert_eq!(ranges[0].1, 3, "the first line ends after U+00AD");
    let wide = ctx.line_ranges(text, 16.0, 1000.0);
    assert_eq!(wide, vec![(0, 5)], "a wide line never breaks at it");
}

// ---- The line door's own contract ---------------------------------------

#[test]
fn m244_line_ranges_cover_the_run_in_order() {
    let text = "aa bb cc 漢字漢字";
    for width in [8.0_f32, 16.0, 32.0, 64.0, 1000.0] {
        let ranges = lines(text, width);
        assert_eq!(ranges.first().map(|r| r.0), Some(0), "starts at 0");
        assert_eq!(
            ranges.last().map(|r| r.1),
            Some(text.chars().map(char::len_utf16).sum()),
            "ends at the run's length"
        );
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].1, pair[1].0, "contiguous at {width}px");
        }
    }
}
