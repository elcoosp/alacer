//! UAX #9 bidirectional resolution as data (M239, ADR-0189).
//!
//! Parley resolves bidi for its own shaping, but the editing contract lives
//! in UTF-16 offsets ([`alacer_core::utf16`]) and needs the resolved levels
//! and the logical/visual reorder as *values* it can query: where a caret at
//! logical offset `n` paints, which visual spans a logical selection covers,
//! and which logical offset a pointer at visual `x` hits.
//!
//! [`BidiParagraph`] is that value. It resolves one run of text with the
//! adopted [`unicode_bidi`] core (A2) over UTF-16 code units and exposes:
//!
//! - the resolved embedding level of every paragraph and every code unit;
//! - the maximal level runs in logical order and in visual order;
//! - the display-order string ([`BidiParagraph::reorder`]);
//! - the logical/visual caret mapping ([`BidiParagraph::logical_to_visual`],
//!   [`BidiParagraph::visual_to_logical`], [`BidiParagraph::visual_x`]).
//!
//! # The mapping contract
//!
//! Offsets are UTF-16 code units and only scalar-value boundaries are
//! mapped (a surrogate pair is never sliced). A *caret stop* is one of the
//! `len + 1` positions between characters, ordered left-to-right in visual
//! order. [`BidiParagraph::visual_x`] answers the caret's visual insertion
//! point in code units (the width-units coordinate paint lays the caret
//! out at): the trailing edge of the character before the caret, or the
//! leading edge of the first character at offset 0.
//!
//! At a bidi boundary two logical offsets can share one insertion point
//! (the left and right affinity of the same x). [`BidiParagraph::logical_to_visual`]
//! therefore answers the caret's *stop ordinal* in `0..=len` — a total
//! order over the stops sorted by `(x, logical offset)` — and
//! [`BidiParagraph::visual_to_logical`] inverts it. The pair is a
//! bijection over scalar-value boundaries by construction, which is what
//! the M239 property tests pin, while `visual_x` stays the coordinate paint
//! uses.
//!
//! # Limits
//!
//! The resolution is UAX #9 through the adopted core: explicit embeddings
//! and isolates are honored, but L3 (combining marks) and L4 (mirroring)
//! are the shaping engine's business and are not applied here. The reorder
//! is paragraph-major: a multi-paragraph run keeps paragraph order and
//! reorders within each paragraph.

use std::ops::Range;

use unicode_bidi::Level;
use unicode_bidi::utf16;

/// The base direction a paragraph resolves against (UAX #9 P2/P3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BaseDirection {
    /// The first strong character decides (P2/P3); a run with none is LTR.
    #[default]
    Auto,
    /// Force a left-to-right paragraph (level 0).
    Ltr,
    /// Force a right-to-left paragraph (level 1).
    Rtl,
}

impl BaseDirection {
    /// The explicit paragraph level, `None` for the auto rule.
    fn level(self) -> Option<Level> {
        match self {
            Self::Auto => None,
            Self::Ltr => Some(Level::ltr()),
            Self::Rtl => Some(Level::rtl()),
        }
    }
}

/// One maximal run of equal resolved embedding level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BidiRun {
    /// The run's logical UTF-16 range, half-open.
    pub logical: Range<usize>,
    /// The resolved embedding level (even is LTR, odd is RTL).
    pub level: u8,
}

impl BidiRun {
    /// Whether the run's level is right-to-left (odd).
    #[must_use]
    pub const fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }

    /// The run's length in UTF-16 code units.
    #[must_use]
    pub fn len(&self) -> usize {
        self.logical.end - self.logical.start
    }

    /// Whether the run covers no text.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.logical.is_empty()
    }
}

/// A resolved paragraph: levels, level runs, and the logical/visual caret
/// mapping. See the [module contract](self) for the mapping's definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BidiParagraph {
    /// The first paragraph's embedding level (the run's base).
    base_level: u8,
    /// The resolved level of every UTF-16 code unit.
    levels: Vec<u8>,
    /// The level runs in logical order.
    runs: Vec<BidiRun>,
    /// The level runs in visual order (left to right).
    visual: Vec<BidiRun>,
    /// Per logical boundary: the visual insertion point in code units.
    x: Vec<Option<usize>>,
    /// Per logical boundary: the caret stop ordinal.
    stop: Vec<Option<usize>>,
    /// Per caret stop ordinal: the logical boundary.
    at_stop: Vec<usize>,
}

/// One scalar value's place in the logical stream.
struct CharSlot {
    /// Logical UTF-16 start.
    start: usize,
    /// UTF-16 width (1 or 2).
    width: usize,
    /// Resolved embedding level.
    level: u8,
    /// Visual UTF-16 start, filled once the runs are reordered.
    visual: usize,
}

impl BidiParagraph {
    /// Resolves `text` under `base`.
    #[must_use]
    pub fn resolve(text: &str, base: BaseDirection) -> Self {
        let units: Vec<u16> = text.encode_utf16().collect();
        let info = utf16::BidiInfo::new(&units, base.level());
        let levels = resolved_levels(&info);
        let base_level = info
            .paragraphs
            .first()
            .map_or(0, |para| para.level.number());
        let mut chars = char_slots(text, &levels, base_level);
        let (runs, visual) = level_runs(&info, &mut chars);
        let x = caret_x(&chars, units.len());
        let (stop, at_stop) = caret_stops(&x);
        Self {
            base_level,
            levels,
            runs,
            visual,
            x,
            stop,
            at_stop,
        }
    }

    /// The first paragraph's embedding level (0 LTR, 1 RTL, …).
    #[must_use]
    pub const fn base_level(&self) -> u8 {
        self.base_level
    }

    /// Whether any resolved run is right-to-left.
    #[must_use]
    pub fn is_rtl(&self) -> bool {
        self.runs.iter().any(BidiRun::is_rtl)
    }

    /// The resolved level of every UTF-16 code unit.
    #[must_use]
    pub fn levels(&self) -> &[u8] {
        &self.levels
    }

    /// The level run containing UTF-16 `offset`, if any.
    #[must_use]
    pub fn level_at(&self, offset: usize) -> Option<u8> {
        self.levels.get(offset).copied()
    }

    /// The maximal level runs in logical order.
    #[must_use]
    pub fn runs(&self) -> &[BidiRun] {
        &self.runs
    }

    /// The maximal level runs in visual order (left to right).
    #[must_use]
    pub fn visual_runs(&self) -> &[BidiRun] {
        &self.visual
    }

    /// The visual insertion point (UTF-16 code units from the left) of the
    /// caret at logical `boundary`, or `None` off a scalar-value boundary.
    #[must_use]
    pub fn visual_x(&self, boundary: usize) -> Option<usize> {
        self.x.get(boundary).copied().flatten()
    }

    /// The caret stop ordinal of logical `boundary` (the bijection half),
    /// or `None` off a scalar-value boundary.
    #[must_use]
    pub fn logical_to_visual(&self, boundary: usize) -> Option<usize> {
        self.stop.get(boundary).copied().flatten()
    }

    /// The logical boundary at caret stop `stop` (the inverse half).
    #[must_use]
    pub fn visual_to_logical(&self, stop: usize) -> Option<usize> {
        self.at_stop.get(stop).copied()
    }

    /// The number of caret stops (= UTF-16 length + 1).
    #[must_use]
    pub fn caret_stops(&self) -> usize {
        self.at_stop.len()
    }

    /// The text in display order: RTL level runs reversed at scalar
    /// granularity, LTR runs kept, paragraph order preserved. No mirroring
    /// or combining-mark reordering (UAX #9 L3/L4 are shaping's).
    #[must_use]
    pub fn reorder(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for run in &self.visual {
            let start = alacer_core::utf16::byte_offset(text, run.logical.start);
            let end = alacer_core::utf16::byte_offset(text, run.logical.end);
            if run.is_rtl() {
                out.extend(text[start..end].chars().rev());
            } else {
                out.push_str(&text[start..end]);
            }
        }
        out
    }
}

/// The paragraph levels with UAX #9 L1 applied (trailing whitespace and
/// separators return to the paragraph level), one entry per UTF-16 unit.
fn resolved_levels(info: &utf16::BidiInfo<'_>) -> Vec<u8> {
    let mut levels: Vec<u8> = info.levels.iter().map(Level::number).collect();
    for para in &info.paragraphs {
        let reordered = info.reordered_levels(para, para.range.clone());
        for (offset, level) in para.range.clone().zip(&reordered) {
            levels[offset] = level.number();
        }
    }
    levels
}

/// One slot per scalar value, carrying its logical start, width and level.
fn char_slots(text: &str, levels: &[u8], base_level: u8) -> Vec<CharSlot> {
    let mut slots = Vec::new();
    let mut unit = 0_usize;
    for ch in text.chars() {
        let width = ch.len_utf16();
        slots.push(CharSlot {
            start: unit,
            width,
            level: levels.get(unit).copied().unwrap_or(base_level),
            visual: 0,
        });
        unit += width;
    }
    slots
}

/// Groups each paragraph's characters into level runs, applies UAX #9 L2 to
/// the run sequence, and assigns every character its visual slot.
fn level_runs(info: &utf16::BidiInfo<'_>, chars: &mut [CharSlot]) -> (Vec<BidiRun>, Vec<BidiRun>) {
    let mut runs: Vec<BidiRun> = Vec::new();
    let mut visual: Vec<BidiRun> = Vec::new();
    let mut first_char = 0_usize;
    for para in &info.paragraphs {
        let mut last_char = first_char;
        while last_char < chars.len() && chars[last_char].start < para.range.end {
            last_char += 1;
        }
        let mut para_runs: Vec<BidiRun> = Vec::new();
        for slot in &chars[first_char..last_char] {
            match para_runs.last_mut() {
                Some(run) if run.level == slot.level => run.logical.end = slot.start + slot.width,
                _ => para_runs.push(BidiRun {
                    logical: slot.start..slot.start + slot.width,
                    level: slot.level,
                }),
            }
        }
        let run_levels: Vec<Level> = para_runs.iter().map(|run| Level::from(run.level)).collect();
        for index in utf16::BidiInfo::reorder_visual(&run_levels) {
            visual.push(para_runs[index].clone());
        }
        runs.extend(para_runs);
        first_char = last_char;
    }

    // Visual intervals: walk the visual runs left to right. Within a run the
    // visual order is logical order for LTR and its reverse for RTL.
    let mut cursor = 0_usize;
    for run in &visual {
        let mut members: Vec<usize> = (0..chars.len())
            .filter(|&index| run.logical.contains(&chars[index].start))
            .collect();
        if run.is_rtl() {
            members.reverse();
        }
        for index in members {
            chars[index].visual = cursor;
            cursor += chars[index].width;
        }
    }
    (runs, visual)
}

/// The caret's visual x per boundary: the trailing edge of the preceding
/// character, or the leading edge of the first character at offset 0.
fn caret_x(chars: &[CharSlot], len: usize) -> Vec<Option<usize>> {
    let mut x: Vec<Option<usize>> = vec![None; len + 1];
    if chars.is_empty() {
        // The empty run has exactly one caret stop, at the origin.
        x[0] = Some(0);
        return x;
    }
    for (boundary, slot) in x.iter_mut().enumerate() {
        let position = if boundary == 0 {
            chars.first().map(|first| {
                if first.level % 2 == 1 {
                    first.visual + first.width
                } else {
                    first.visual
                }
            })
        } else {
            chars
                .iter()
                .rev()
                .find(|slot| slot.start + slot.width == boundary)
                .map(|before| {
                    if before.level % 2 == 1 {
                        before.visual
                    } else {
                        before.visual + before.width
                    }
                })
        };
        *slot = position;
    }
    x
}

/// Ranks every mapped boundary by `(x, logical offset)`: the shared-x
/// boundary pair keeps distinct ranks (its two affinities), so the ordinal
/// mapping is a bijection over scalar-value boundaries.
fn caret_stops(x: &[Option<usize>]) -> (Vec<Option<usize>>, Vec<usize>) {
    let mut order: Vec<usize> = (0..x.len()).filter(|&b| x[b].is_some()).collect();
    order.sort_by_key(|&b| (x[b].unwrap_or(0), b));
    let mut stop: Vec<Option<usize>> = vec![None; x.len()];
    let mut at_stop: Vec<usize> = Vec::with_capacity(order.len());
    for (rank, boundary) in order.into_iter().enumerate() {
        stop[boundary] = Some(rank);
        at_stop.push(boundary);
    }
    (stop, at_stop)
}

#[cfg(test)]
mod tests {
    use super::{BaseDirection, BidiParagraph};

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

    /// The x of every scalar boundary.
    fn xs(text: &str, base: BaseDirection) -> Vec<usize> {
        let resolved = BidiParagraph::resolve(text, base);
        boundaries(text)
            .into_iter()
            .map(|b| resolved.visual_x(b).expect("a scalar boundary maps"))
            .collect()
    }

    #[test]
    fn pure_ltr_is_the_identity() {
        let text = "hello world";
        let resolved = BidiParagraph::resolve(text, BaseDirection::Auto);
        assert_eq!(resolved.base_level(), 0);
        assert!(!resolved.is_rtl());
        assert_eq!(resolved.reorder(text), text);
        for (index, boundary) in boundaries(text).into_iter().enumerate() {
            assert_eq!(resolved.visual_x(boundary), Some(boundary));
            assert_eq!(resolved.logical_to_visual(boundary), Some(index));
            assert_eq!(resolved.visual_to_logical(index), Some(boundary));
        }
    }

    #[test]
    fn pure_hebrew_resolves_rtl_and_reverses() {
        let text = "אבג";
        let resolved = BidiParagraph::resolve(text, BaseDirection::Auto);
        assert_eq!(resolved.base_level(), 1, "first strong char is RTL");
        assert!(resolved.is_rtl());
        assert_eq!(resolved.reorder(text), "גבא");
        // Logical 0 is the paragraph's right edge; the caret walks left.
        assert_eq!(xs(text, BaseDirection::Auto), vec![3, 2, 1, 0]);
        // Visual order 0 (left) is logical 3 (the end).
        assert_eq!(resolved.visual_to_logical(0), Some(3));
        assert_eq!(resolved.visual_to_logical(3), Some(0));
    }

    #[test]
    fn mixed_latin_and_hebrew_splits_at_the_bidi_boundary() {
        let text = "abאב";
        let resolved = BidiParagraph::resolve(text, BaseDirection::Auto);
        assert_eq!(resolved.base_level(), 0, "first strong char is Latin");
        assert!(resolved.is_rtl(), "the Hebrew run is RTL");
        assert_eq!(resolved.reorder(text), "abבא");
        // Boundaries 2 (after the Latin run) and 4 (after the Hebrew run)
        // share the bidi boundary's insertion point but are distinct stops.
        assert_eq!(xs(text, BaseDirection::Auto), vec![0, 1, 2, 3, 2]);
        assert_eq!(
            resolved.logical_to_visual(2),
            Some(2),
            "the Latin-side affinity"
        );
        assert_eq!(
            resolved.logical_to_visual(4),
            Some(3),
            "the Hebrew-side affinity"
        );
        assert_eq!(resolved.visual_to_logical(2), Some(2));
        assert_eq!(resolved.visual_to_logical(3), Some(4));
    }

    #[test]
    fn arabic_next_to_latin_keeps_the_text_content() {
        let text = "abc العربية";
        let resolved = BidiParagraph::resolve(text, BaseDirection::Auto);
        let visual = resolved.reorder(text);
        let mut original: Vec<char> = text.chars().collect();
        let mut reordered: Vec<char> = visual.chars().collect();
        original.sort_unstable();
        reordered.sort_unstable();
        assert_eq!(original, reordered, "the reorder is a permutation");
        assert_ne!(visual, text, "the Arabic run moves");
        assert!(resolved.is_rtl());
    }

    #[test]
    fn surrogate_pairs_stay_whole() {
        let text = "a\u{1F600}ב";
        let resolved = BidiParagraph::resolve(text, BaseDirection::Auto);
        // UTF-16 boundaries are {0, 1, 3, 4}: unit 2 is mid-pair.
        assert_eq!(resolved.visual_x(2), None);
        assert_eq!(resolved.logical_to_visual(2), None);
        for boundary in [0, 1, 3, 4] {
            let stop = resolved.logical_to_visual(boundary).expect("a boundary");
            assert_eq!(resolved.visual_to_logical(stop), Some(boundary));
        }
        let mut original: Vec<char> = text.chars().collect();
        let mut reordered: Vec<char> = resolved.reorder(text).chars().collect();
        original.sort_unstable();
        reordered.sort_unstable();
        assert_eq!(original, reordered);
    }

    #[test]
    fn empty_text_has_the_origin_stop() {
        let resolved = BidiParagraph::resolve("", BaseDirection::Auto);
        assert_eq!(resolved.caret_stops(), 1);
        assert_eq!(resolved.visual_x(0), Some(0));
        assert_eq!(resolved.logical_to_visual(0), Some(0));
        assert_eq!(resolved.visual_to_logical(0), Some(0));
        assert_eq!(resolved.reorder(""), "");
    }

    #[test]
    fn forced_base_direction_overrides_the_auto_rule() {
        let text = "abc";
        let rtl = BidiParagraph::resolve(text, BaseDirection::Rtl);
        assert_eq!(rtl.base_level(), 1);
        assert_eq!(rtl.reorder(text), text, "an LTR run inside RTL stays LTR");
        let ltr = BidiParagraph::resolve("אבג", BaseDirection::Ltr);
        assert_eq!(ltr.base_level(), 0);
    }
}
