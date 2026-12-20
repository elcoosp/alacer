//! The `edit_canon` fuzz decoder, reference model and oracle (M172,
//! ADR-0176).
//!
//! The fuzz target in `fuzz/fuzz_targets/edit_canon.rs` and the M172
//! exit-criteria suite share this module, so a byte string means exactly
//! one thing in both places: a sequence of editing operations driven
//! against a real [`TextInput`](alacer_widgets::TextInput) through the
//! headless harness, checked after every step against an independent
//! reference model.
//!
//! The model is deliberately plain: a `String` plus a `(anchor, caret)`
//! selection in UTF-16 units, its own clipboard, its own journal with the
//! documented coalescing rule, and its own word-hop arithmetic over the
//! seam's UAX #29 segmentation. It never reaches into the widget's state;
//! it predicts what the editing contract says the next state must be, and
//! the driver compares the widget's a11y report against that prediction.
//!
//! Invariants asserted after every step:
//!
//! - the committed value equals the model's text;
//! - the reported selection equals the model's normalized range (and drops
//!   while an IME preedit composes);
//! - every selection endpoint is within bounds and on a scalar-value
//!   boundary;
//! - the clipboard equals the model's clipboard (so a copy or cut carries
//!   exactly the span it moved, and a paste reads what was stored);
//! - word motions land on UAX #29 segment boundaries;
//! - an undo that lands is restored exactly by its redo, and vice versa.
//!
//! No panic is the first invariant: arbitrary bytes decode into a bounded,
//! total op sequence, and every operation is one the widget's own doors
//! already accept.

use crate::TestHarness;
use alacer_core::events::{ImeEvent, Key, KeyEvent, KeyState, Modifiers};
use alacer_core::utf16;
use alacer_core::widget::Role;
use alacer_widgets::{BoxedWidget as _, Column, TextInput};
use std::collections::BTreeSet;

/// The most operations one input may drive: a bound keeps every input a
/// fast unit and keeps the op stream total on arbitrary bytes.
pub const MAX_OPS: usize = 24;

/// The most characters one decoded text payload carries (the length byte
/// is taken modulo this, so `0..MAX_TEXT_CHUNK` alphabet indexes follow).
const MAX_TEXT_CHUNK: usize = 16;

/// The alphabet decoded text draws from: ASCII letters and separators for
/// the word tier, a Latin-1 scalar, a BMP CJK scalar, and a surrogate-pair
/// emoji for the UTF-16 arithmetic. A fixed alphabet keeps the target off
/// the whole font database while still exercising every editing rule.
const TEXT_ALPHABET: [char; 35] = [
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's',
    't', 'u', 'v', 'w', 'x', 'y', 'z', ' ', '\'', '-', '.', '\n', '\r', 'é', '日', '😀',
];

/// The journal bound the editing contract declares (`EditHistory`'s
/// default capacity, ADR-0021).
const JOURNAL_CAPACITY: usize = 100;

/// The opcode vocabulary's size: every opcode byte is taken modulo it.
const OP_COUNT: u8 = 27;

// The opcode bytes, one per variant (the decode matches `byte % OP_COUNT`).
const CODE_INSERT: u8 = 0;
const CODE_BACKSPACE: u8 = 1;
const CODE_DELETE: u8 = 2;
const CODE_WORD_BACKSPACE: u8 = 3;
const CODE_WORD_DELETE: u8 = 4;
const CODE_LEFT: u8 = 5;
const CODE_RIGHT: u8 = 6;
const CODE_HOME: u8 = 7;
const CODE_END: u8 = 8;
const CODE_EXTEND_LEFT: u8 = 9;
const CODE_EXTEND_RIGHT: u8 = 10;
const CODE_EXTEND_HOME: u8 = 11;
const CODE_EXTEND_END: u8 = 12;
const CODE_WORD_LEFT: u8 = 13;
const CODE_WORD_RIGHT: u8 = 14;
const CODE_EXTEND_WORD_LEFT: u8 = 15;
const CODE_EXTEND_WORD_RIGHT: u8 = 16;
const CODE_SELECT_ALL: u8 = 17;
const CODE_COPY: u8 = 18;
const CODE_CUT: u8 = 19;
const CODE_PASTE: u8 = 20;
const CODE_SET_CLIPBOARD: u8 = 21;
const CODE_UNDO: u8 = 22;
const CODE_REDO: u8 = 23;
const CODE_PREEDIT: u8 = 24;
const CODE_COMMIT: u8 = 25;
const CODE_CANCEL_PREEDIT: u8 = 26;

/// One decoded editing operation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    /// Type `text` as character presses.
    Insert(String),
    /// Delete the scalar value before the caret (or the selection).
    Backspace,
    /// Delete the scalar value after the caret (or the selection).
    Delete,
    /// Delete the word run behind the caret (or the selection).
    WordBackspace,
    /// Delete the word run ahead of the caret (or the selection).
    WordDelete,
    /// Move the caret one scalar value left.
    Left,
    /// Move the caret one scalar value right.
    Right,
    /// Move the caret to the value's start.
    Home,
    /// Move the caret to the value's end.
    End,
    /// Extend the selection one scalar value left.
    ExtendLeft,
    /// Extend the selection one scalar value right.
    ExtendRight,
    /// Extend the selection to the value's start.
    ExtendHome,
    /// Extend the selection to the value's end.
    ExtendEnd,
    /// Hop the caret one word left.
    WordLeft,
    /// Hop the caret one word right.
    WordRight,
    /// Extend the selection one word left.
    ExtendWordLeft,
    /// Extend the selection one word right.
    ExtendWordRight,
    /// Select the whole value.
    SelectAll,
    /// Copy the selection to the clipboard.
    Copy,
    /// Move the selection to the clipboard and delete it.
    Cut,
    /// Insert the clipboard's sanitized text.
    Paste,
    /// Seed the clipboard seam directly (a paste payload).
    SetClipboard(String),
    /// Undo the newest journal step.
    Undo,
    /// Redo the newest undone step.
    Redo,
    /// Compose an IME preedit.
    Preedit {
        /// The marked text.
        text: String,
        /// The IME cursor within it, in UTF-16 units.
        cursor: Option<usize>,
    },
    /// Commit final IME text.
    Commit(String),
    /// Cancel the composition (an empty preedit).
    CancelPreedit,
}

/// What one driven input ended with, for the exit-criteria suite to pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveEvidence {
    /// Operations the input decoded into.
    pub steps: usize,
    /// The committed value the a11y tree reported at the end.
    pub text: String,
    /// The normalized selection the a11y tree reported at the end.
    pub selection: (usize, usize),
    /// The clipboard payload at the end.
    pub clipboard: Option<String>,
}

/// A byte reader that never panics: running out of bytes ends the decode.
struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.data.get(self.position).copied()?;
        self.position += 1;
        Some(byte)
    }

    /// A length-prefixed text payload drawn from [`TEXT_ALPHABET`]; `None`
    /// when the bytes run out.
    fn text(&mut self) -> Option<String> {
        let length = usize::from(self.next()?) % MAX_TEXT_CHUNK;
        let mut text = String::new();
        for _ in 0..length {
            let index = usize::from(self.next()?) % TEXT_ALPHABET.len();
            text.push(TEXT_ALPHABET[index]);
        }
        Some(text)
    }
}

/// Decodes one opcode (already reduced modulo [`OP_COUNT`]).
fn decode_op(reader: &mut Reader<'_>, code: u8) -> Option<Op> {
    Some(match code {
        CODE_INSERT => Op::Insert(reader.text()?),
        CODE_BACKSPACE => Op::Backspace,
        CODE_DELETE => Op::Delete,
        CODE_WORD_BACKSPACE => Op::WordBackspace,
        CODE_WORD_DELETE => Op::WordDelete,
        CODE_LEFT => Op::Left,
        CODE_RIGHT => Op::Right,
        CODE_HOME => Op::Home,
        CODE_END => Op::End,
        CODE_EXTEND_LEFT => Op::ExtendLeft,
        CODE_EXTEND_RIGHT => Op::ExtendRight,
        CODE_EXTEND_HOME => Op::ExtendHome,
        CODE_EXTEND_END => Op::ExtendEnd,
        CODE_WORD_LEFT => Op::WordLeft,
        CODE_WORD_RIGHT => Op::WordRight,
        CODE_EXTEND_WORD_LEFT => Op::ExtendWordLeft,
        CODE_EXTEND_WORD_RIGHT => Op::ExtendWordRight,
        CODE_SELECT_ALL => Op::SelectAll,
        CODE_COPY => Op::Copy,
        CODE_CUT => Op::Cut,
        CODE_PASTE => Op::Paste,
        CODE_SET_CLIPBOARD => Op::SetClipboard(reader.text()?),
        CODE_UNDO => Op::Undo,
        CODE_REDO => Op::Redo,
        CODE_PREEDIT => {
            let text = reader.text()?;
            // The cursor byte: `0` is the IME's honest absence.
            let cursor = match reader.next()? {
                0 => None,
                byte => Some(usize::from(byte)),
            };
            Op::Preedit { text, cursor }
        }
        CODE_COMMIT => Op::Commit(reader.text()?),
        CODE_CANCEL_PREEDIT => Op::CancelPreedit,
        _ => return None,
    })
}

/// Decodes arbitrary bytes into a bounded op sequence. Total: every byte
/// string decodes, a truncated payload simply ends the stream.
fn decode(data: &[u8]) -> Vec<Op> {
    let mut reader = Reader::new(data);
    let mut ops = Vec::new();
    while ops.len() < MAX_OPS {
        let Some(byte) = reader.next() else { break };
        let Some(op) = decode_op(&mut reader, byte % OP_COUNT) else {
            break;
        };
        ops.push(op);
    }
    ops
}

/// One journaled edit: the inverse pair, the selections around it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Edit {
    at: usize,
    removed: String,
    inserted: String,
    before: (usize, usize),
    after: (usize, usize),
}

/// The independent reference model: plain text, a UTF-16 selection, a
/// clipboard, and a journal following the editing contract's rules.
struct ReferenceModel {
    text: String,
    anchor: usize,
    caret: usize,
    clipboard: Option<String>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    preedit: Option<(String, Option<usize>)>,
}

impl ReferenceModel {
    fn new() -> Self {
        Self {
            text: String::new(),
            anchor: 0,
            caret: 0,
            clipboard: None,
            undo: Vec::new(),
            redo: Vec::new(),
            preedit: None,
        }
    }

    fn length(&self) -> usize {
        utf16::len_utf16(&self.text)
    }

    fn has_selection(&self) -> bool {
        self.anchor != self.caret
    }

    fn selection_range(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }

    fn selection_span(&self) -> (usize, usize) {
        if self.has_selection() {
            self.selection_range()
        } else {
            (self.caret, self.caret)
        }
    }

    fn selected_text(&self) -> String {
        let (start, end) = self.selection_range();
        let range = utf16::byte_range(&self.text, start, end);
        self.text[range].to_string()
    }

    fn collapse_at(&mut self, at: usize) {
        self.caret = at;
        self.anchor = at;
    }

    /// The one edit funnel, mirroring the contract: replace a UTF-16 span,
    /// park the caret after the insertion, and journal the inverse.
    fn edit(&mut self, from: usize, to: usize, insertion: &str) {
        let before = (self.anchor, self.caret);
        let start = utf16::byte_offset(&self.text, from);
        let end = utf16::byte_offset(&self.text, to);
        let removed = self.text[start..end].to_string();
        self.text.replace_range(start..end, insertion);
        self.caret = from + utf16::len_utf16(insertion);
        self.anchor = self.caret;
        self.record(
            from,
            removed,
            insertion.to_string(),
            before,
            (self.caret, self.caret),
        );
    }

    fn record(
        &mut self,
        at: usize,
        removed: String,
        inserted: String,
        before: (usize, usize),
        after: (usize, usize),
    ) {
        self.redo.clear();
        match self.undo.last_mut() {
            Some(tip)
                if removed.is_empty()
                    && !inserted.is_empty()
                    && tip.removed.is_empty()
                    && !tip.inserted.is_empty()
                    && at == tip.at + utf16::len_utf16(&tip.inserted)
                    && tip.after == before =>
            {
                tip.inserted.push_str(&inserted);
                tip.after = after;
            }
            _ => {
                self.undo.push(Edit {
                    at,
                    removed,
                    inserted,
                    before,
                    after,
                });
            }
        }
        if self.undo.len() > JOURNAL_CAPACITY {
            let excess = self.undo.len() - JOURNAL_CAPACITY;
            self.undo.drain(0..excess);
        }
    }

    fn undo_step(&mut self) {
        let Some(entry) = self.undo.pop() else { return };
        let range = utf16::byte_range(
            &self.text,
            entry.at,
            entry.at + utf16::len_utf16(&entry.inserted),
        );
        self.text.replace_range(range, &entry.removed);
        self.anchor = entry.before.0;
        self.caret = entry.before.1;
        self.redo.push(entry);
    }

    fn redo_step(&mut self) {
        let Some(entry) = self.redo.pop() else { return };
        let range = utf16::byte_range(
            &self.text,
            entry.at,
            entry.at + utf16::len_utf16(&entry.removed),
        );
        self.text.replace_range(range, &entry.inserted);
        self.anchor = entry.after.0;
        self.caret = entry.after.1;
        self.undo.push(entry);
    }

    fn extend_left(&mut self) {
        if self.caret == 0 {
            return;
        }
        self.caret = utf16::floor_boundary(&self.text, self.caret - 1);
    }

    fn extend_right(&mut self) {
        let length = self.length();
        if self.caret >= length {
            return;
        }
        let mut next = self.caret + 1;
        while next < length && !utf16::is_boundary(&self.text, next) {
            next += 1;
        }
        self.caret = next;
    }

    fn caret_left(&mut self) {
        if self.has_selection() {
            self.collapse_at(self.selection_range().0);
            return;
        }
        self.extend_left();
        self.anchor = self.caret;
    }

    fn caret_right(&mut self) {
        if self.has_selection() {
            self.collapse_at(self.selection_range().1);
            return;
        }
        self.extend_right();
        self.anchor = self.caret;
    }

    fn hop(&self, direction: HopDirection) -> usize {
        let segments = uax29_segments(&self.text);
        hop_in(&segments, self.caret, direction)
    }

    fn extend_word_left(&mut self) {
        self.caret = self.hop(HopDirection::Previous);
    }

    fn extend_word_right(&mut self) {
        self.caret = self.hop(HopDirection::Next);
    }

    fn caret_word_left(&mut self) {
        if self.has_selection() {
            self.collapse_at(self.selection_range().0);
            return;
        }
        self.extend_word_left();
        self.anchor = self.caret;
    }

    fn caret_word_right(&mut self) {
        if self.has_selection() {
            self.collapse_at(self.selection_range().1);
            return;
        }
        self.extend_word_right();
        self.anchor = self.caret;
    }

    fn insert(&mut self, text: &str) {
        for ch in text.chars() {
            let (from, to) = self.selection_span();
            self.edit(from, to, &ch.to_string());
        }
    }

    fn backspace(&mut self) {
        if self.has_selection() {
            let (from, to) = self.selection_range();
            self.edit(from, to, "");
            return;
        }
        if self.caret == 0 {
            return;
        }
        let from = utf16::floor_boundary(&self.text, self.caret - 1);
        let to = self.caret;
        self.edit(from, to, "");
    }

    fn delete(&mut self) {
        if self.has_selection() {
            let (from, to) = self.selection_range();
            self.edit(from, to, "");
            return;
        }
        let length = self.length();
        if self.caret >= length {
            return;
        }
        let mut to = self.caret + 1;
        while to < length && !utf16::is_boundary(&self.text, to) {
            to += 1;
        }
        let from = self.caret;
        self.edit(from, to, "");
    }

    fn delete_word_back(&mut self) {
        if self.has_selection() {
            let (from, to) = self.selection_range();
            self.edit(from, to, "");
            return;
        }
        let to = self.hop(HopDirection::Previous);
        if to == self.caret {
            return;
        }
        let from = to;
        let end = self.caret;
        self.edit(from, end, "");
    }

    fn delete_word_forward(&mut self) {
        if self.has_selection() {
            let (from, to) = self.selection_range();
            self.edit(from, to, "");
            return;
        }
        let to = self.hop(HopDirection::Next);
        if to == self.caret {
            return;
        }
        let from = self.caret;
        self.edit(from, to, "");
    }

    fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.length();
    }

    fn copy(&mut self) {
        if self.has_selection() {
            self.clipboard = Some(self.selected_text());
        }
    }

    fn cut(&mut self) {
        if !self.has_selection() {
            return;
        }
        self.copy();
        let (from, to) = self.selection_range();
        self.edit(from, to, "");
    }

    fn paste(&mut self) {
        let Some(raw) = self.clipboard.clone() else {
            return;
        };
        let sanitized = alacer_core::clipboard::paste_text(&raw);
        if sanitized.is_empty() {
            return;
        }
        let (from, to) = self.selection_span();
        self.edit(from, to, &sanitized);
    }

    /// One operation, with the IME's gate: while a preedit composes every
    /// key is inert (the IME owns the canvas); the IME's own events and the
    /// test's direct clipboard seed are not keys.
    fn apply(&mut self, op: &Op) {
        let composing = self.preedit.is_some();
        match op {
            Op::Insert(text) if !composing => self.insert(text),
            Op::Backspace if !composing => self.backspace(),
            Op::Delete if !composing => self.delete(),
            Op::WordBackspace if !composing => self.delete_word_back(),
            Op::WordDelete if !composing => self.delete_word_forward(),
            Op::Left if !composing => self.caret_left(),
            Op::Right if !composing => self.caret_right(),
            Op::Home if !composing => self.collapse_at(0),
            Op::End if !composing => {
                let length = self.length();
                self.collapse_at(length);
            }
            Op::ExtendLeft if !composing => self.extend_left(),
            Op::ExtendRight if !composing => self.extend_right(),
            Op::ExtendHome if !composing => self.caret = 0,
            Op::ExtendEnd if !composing => self.caret = self.length(),
            Op::WordLeft if !composing => self.caret_word_left(),
            Op::WordRight if !composing => self.caret_word_right(),
            Op::ExtendWordLeft if !composing => self.extend_word_left(),
            Op::ExtendWordRight if !composing => self.extend_word_right(),
            Op::SelectAll if !composing => self.select_all(),
            Op::Copy if !composing => self.copy(),
            Op::Cut if !composing => self.cut(),
            Op::Paste if !composing => self.paste(),
            Op::SetClipboard(text) => self.clipboard = Some(text.clone()),
            Op::Undo if !composing => self.undo_step(),
            Op::Redo if !composing => self.redo_step(),
            Op::Preedit { text, cursor } => {
                self.preedit = if text.is_empty() {
                    None
                } else {
                    Some((text.clone(), *cursor))
                };
            }
            Op::Commit(text) => {
                self.preedit = None;
                if !text.is_empty() {
                    let (from, to) = self.selection_span();
                    self.edit(from, to, text);
                }
            }
            Op::CancelPreedit => self.preedit = None,
            // The inert arms: a key while composing, and the payloadless
            // ops already handled above.
            _ => {}
        }
    }
}

/// The hop's direction, the model's own name for the contract's two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HopDirection {
    Previous,
    Next,
}

/// The UAX #29 segmentation the installed text seam answers.
fn uax29_segments(text: &str) -> Vec<alacer_core::text_seam::WordSegment> {
    alacer_core::text_seam::with_seam(|seam| seam.word_segments(text))
}

/// The independent hop arithmetic over segment positions (the editing
/// contract's documented rule, re-derived here rather than called).
fn hop_in(
    segments: &[alacer_core::text_seam::WordSegment],
    from: usize,
    direction: HopDirection,
) -> usize {
    match direction {
        HopDirection::Next => {
            if let Some(span) = segments
                .iter()
                .find(|s| s.word_like && s.start <= from && from < s.end)
            {
                return span.end;
            }
            segments
                .iter()
                .find(|s| s.word_like && s.start > from)
                .map_or_else(
                    || segments.last().map_or(from, |s| s.end),
                    |next| next.start,
                )
        }
        HopDirection::Previous => {
            if segments.is_empty() {
                return from;
            }
            if let Some(span) = segments
                .iter()
                .find(|s| s.word_like && s.start < from && from <= s.end)
            {
                return span.start;
            }
            segments
                .iter()
                .rev()
                .find(|s| s.word_like && s.start < from)
                .map_or(0, |prev| prev.start)
        }
    }
}

/// Every UAX #29 boundary of `text`, plus the run's ends.
fn uax29_boundaries(text: &str) -> BTreeSet<usize> {
    let mut boundaries = BTreeSet::new();
    boundaries.insert(0);
    boundaries.insert(utf16::len_utf16(text));
    for segment in uax29_segments(text) {
        boundaries.insert(segment.start);
        boundaries.insert(segment.end);
    }
    boundaries
}

/// The key event one op sends, when it is a key op.
fn key_event(op: &Op) -> Option<KeyEvent> {
    let chord = |key, modifiers| KeyEvent {
        key,
        state: KeyState::Pressed,
        modifiers,
        text: None,
    };
    let plain = Modifiers::default();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let ctrl = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    let shift_alt = Modifiers {
        shift: true,
        alt: true,
        ..Modifiers::default()
    };
    Some(match op {
        Op::Backspace => chord(Key::Backspace, plain),
        Op::Delete => chord(Key::Delete, plain),
        Op::WordBackspace => chord(Key::Backspace, alt),
        Op::WordDelete => chord(Key::Delete, alt),
        Op::Left => chord(Key::ArrowLeft, plain),
        Op::Right => chord(Key::ArrowRight, plain),
        Op::Home => chord(Key::Home, plain),
        Op::End => chord(Key::End, plain),
        Op::ExtendLeft => chord(Key::ArrowLeft, shift),
        Op::ExtendRight => chord(Key::ArrowRight, shift),
        Op::ExtendHome => chord(Key::Home, shift),
        Op::ExtendEnd => chord(Key::End, shift),
        Op::WordLeft => chord(Key::ArrowLeft, alt),
        Op::WordRight => chord(Key::ArrowRight, alt),
        Op::ExtendWordLeft => chord(Key::ArrowLeft, shift_alt),
        Op::ExtendWordRight => chord(Key::ArrowRight, shift_alt),
        Op::SelectAll => chord(Key::Char('a'), ctrl),
        Op::Copy => chord(Key::Char('c'), ctrl),
        Op::Cut => chord(Key::Char('x'), ctrl),
        Op::Paste => chord(Key::Char('v'), ctrl),
        Op::Undo => chord(Key::Char('z'), ctrl),
        Op::Redo => chord(Key::Char('y'), ctrl),
        _ => return None,
    })
}

/// Dispatches one op to the real pipeline.
fn dispatch(harness: &mut TestHarness, op: &Op) {
    match op {
        Op::Insert(text) => {
            harness.type_text(text);
        }
        Op::SetClipboard(text) => harness.set_clipboard(text.clone()),
        Op::Preedit { text, cursor } => {
            harness.ime(&ImeEvent::Preedit {
                text: text.clone(),
                cursor_utf16: *cursor,
            });
        }
        Op::Commit(text) => {
            harness.ime(&ImeEvent::Commit { text: text.clone() });
        }
        Op::CancelPreedit => {
            harness.ime(&ImeEvent::Preedit {
                text: String::new(),
                cursor_utf16: None,
            });
        }
        _ => {
            let event = key_event(op).expect("every remaining op is a key op");
            harness.key(&event);
        }
    }
}

/// The widget's committed value, read through the a11y tree.
fn widget_value(harness: &TestHarness) -> String {
    harness
        .query(Role::TextInput)
        .named("Search")
        .first()
        .value
        .clone()
        .expect("an editable input carries its value")
}

/// The widget's reported selection, normalized by the a11y delta.
fn widget_selection(harness: &TestHarness) -> Option<(usize, usize)> {
    harness.selection(Role::TextInput, "Search")
}

/// The observable state the undo/redo round-trip probe compares.
fn observe(harness: &TestHarness) -> (String, Option<(usize, usize)>) {
    (widget_value(harness), widget_selection(harness))
}

/// Whether the op is a word motion (the hop-boundary invariant applies).
fn is_word_motion(op: &Op) -> bool {
    matches!(
        op,
        Op::WordLeft | Op::WordRight | Op::ExtendWordLeft | Op::ExtendWordRight
    )
}

/// Asserts one step's invariants against the model.
fn check_step(
    harness: &TestHarness,
    model: &ReferenceModel,
    op: &Op,
    hopped: bool,
    index: usize,
) -> Result<(), String> {
    let fail = |what: &str| Err(format!("step {index} ({op:?}): {what}"));
    let value = widget_value(harness);
    if value != model.text {
        return fail(&format!(
            "text diverged: widget {value:?}, model {:?}",
            model.text
        ));
    }
    let observed = widget_selection(harness);
    let expected = if model.preedit.is_some() {
        None
    } else {
        Some(model.selection_range())
    };
    if observed != expected {
        return fail(&format!(
            "selection diverged: widget {observed:?}, model {expected:?}"
        ));
    }
    let length = model.length();
    for (name, offset) in [("anchor", model.anchor), ("caret", model.caret)] {
        if offset > length || !utf16::is_boundary(&model.text, offset) {
            return fail(&format!(
                "the model's {name} {offset} is not a boundary of the {length}-unit value"
            ));
        }
    }
    if let Some((start, end)) = observed
        && (start > end
            || end > length
            || !utf16::is_boundary(&model.text, start)
            || !utf16::is_boundary(&model.text, end))
    {
        return fail(&format!(
            "the reported selection {start}..{end} is out of bounds or off a boundary"
        ));
    }
    // The hop-boundary invariant applies only when a hop actually ran: a
    // composing field ignores the key, and a plain word chord over a live
    // selection collapses to the selection's edge (which need not be a
    // UAX #29 boundary).
    if hopped {
        let boundaries = uax29_boundaries(&model.text);
        if !boundaries.contains(&model.caret) {
            return fail(&format!(
                "the word hop landed at {} off the UAX #29 boundaries {boundaries:?}",
                model.caret
            ));
        }
    }
    let clipboard = harness.clipboard_text();
    if clipboard != model.clipboard {
        return fail(&format!(
            "clipboard diverged: widget {clipboard:?}, model {:?}",
            model.clipboard
        ));
    }
    Ok(())
}

/// Drives one op and its bookkeeping: the widget dispatch, the model
/// prediction, the undo/redo round-trip probe, and the copy/cut span check.
fn drive_step(
    harness: &mut TestHarness,
    model: &mut ReferenceModel,
    op: &Op,
    index: usize,
) -> Result<bool, String> {
    let before = observe(harness);
    // A composing field ignores every key, clipboard chords included: the
    // moved-span probe only applies when the chord can actually answer.
    let composing = model.preedit.is_some();
    let had_selection = model.has_selection();
    // A hop runs unless the field is composing (the key is inert) or the
    // chord is a plain word motion over a live selection (it collapses).
    let hopped = is_word_motion(op)
        && !composing
        && (!had_selection || matches!(op, Op::ExtendWordLeft | Op::ExtendWordRight));
    let copied_span = if had_selection && !composing {
        Some(model.selected_text())
    } else {
        None
    };
    dispatch(harness, op);
    model.apply(op);
    match op {
        Op::Undo => {
            let after = observe(harness);
            if after != before {
                // Undo then redo then undo: the redo restores the text the
                // undo consumed, and the second undo returns exactly to the
                // state the first left (the selection the edit consumed can
                // differ from where the caret sat before the undo).
                dispatch(harness, &Op::Redo);
                let redone = observe(harness);
                if redone.0 != before.0 {
                    return Err(format!(
                        "step {index} (undo): redo did not restore the text {:?}, got {:?}",
                        before.0, redone.0
                    ));
                }
                dispatch(harness, &Op::Undo);
                let again = observe(harness);
                if again != after {
                    return Err(format!(
                        "step {index} (undo): the probe left {again:?}, expected {after:?}"
                    ));
                }
            }
        }
        Op::Redo => {
            let after = observe(harness);
            if after != before {
                dispatch(harness, &Op::Undo);
                dispatch(harness, &Op::Redo);
                let again = observe(harness);
                if again != after {
                    return Err(format!(
                        "step {index} (redo): the probe left {again:?}, expected {after:?}"
                    ));
                }
            }
        }
        Op::Copy | Op::Cut => {
            if let Some(span) = copied_span
                && harness.clipboard_text() != Some(span.clone())
            {
                return Err(format!(
                    "step {index} ({op:?}): the clipboard carries {:?}, not the moved span {span:?}",
                    harness.clipboard_text()
                ));
            }
        }
        _ => {}
    }
    Ok(hopped)
}

/// Drives arbitrary bytes against the real editing canon and the
/// reference model, comparing after every step.
///
/// # Errors
///
/// Returns a description of the first divergence (text, selection,
/// clipboard, a word hop off a UAX #29 boundary, or a failed undo/redo
/// round-trip) with the step index and the operation that caused it.
pub fn drive_bytes(data: &[u8]) -> Result<DriveEvidence, String> {
    let ops = decode(data);
    let mut harness = TestHarness::new(400.0, 200.0);
    let root = harness.mount(Column::new().boxed());
    let node = harness.add_child(root, TextInput::new("Search").boxed());
    harness.settle();
    harness.pipeline_mut().request_focus(node);
    harness.settle();
    let mut model = ReferenceModel::new();
    for (index, op) in ops.iter().enumerate() {
        let hopped = drive_step(&mut harness, &mut model, op, index)?;
        check_step(&harness, &model, op, hopped, index)?;
    }
    Ok(DriveEvidence {
        steps: ops.len(),
        text: widget_value(&harness),
        selection: widget_selection(&harness).unwrap_or((0, 0)),
        clipboard: harness.clipboard_text(),
    })
}

/// The committed seed corpus: small op programs drawn from the editing
/// contract's scenarios. The files in `fuzz/corpus/edit_canon/` carry
/// exactly these bytes (the M172 suite asserts it).
#[must_use]
pub fn corpus() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "editing_story",
            encode(&[
                Op::Insert("don't stop me".to_string()),
                Op::SelectAll,
                Op::Copy,
                Op::End,
                Op::WordLeft,
                Op::WordLeft,
                Op::WordLeft,
                Op::ExtendWordRight,
                Op::Cut,
                Op::SetClipboard("never\ndone".to_string()),
                Op::Paste,
                Op::SelectAll,
                Op::Copy,
            ]),
        ),
        (
            "word_hops",
            encode(&[
                Op::Insert("don't stop".to_string()),
                Op::WordLeft,
                Op::WordLeft,
                Op::WordLeft,
                Op::WordRight,
                Op::WordRight,
                Op::WordBackspace,
                Op::End,
                Op::ExtendHome,
                Op::WordLeft,
                Op::WordDelete,
            ]),
        ),
        (
            "clipboard_undo",
            encode(&[
                Op::Insert("held value".to_string()),
                Op::SelectAll,
                Op::Cut,
                Op::Paste,
                Op::Undo,
                Op::Undo,
                Op::Redo,
                Op::SetClipboard("to\ndo\r\nlist".to_string()),
                Op::Paste,
                Op::SelectAll,
                Op::Copy,
                Op::Backspace,
                Op::Undo,
            ]),
        ),
        (
            "preedit_gate",
            encode(&[
                Op::Insert("baes".to_string()),
                Op::ExtendHome,
                Op::WordBackspace,
                Op::Undo,
                Op::Preedit {
                    text: "日".to_string(),
                    cursor: Some(1),
                },
                Op::Cut,
                Op::Copy,
                Op::Paste,
                Op::Left,
                Op::SelectAll,
                Op::Commit("😀".to_string()),
                Op::Undo,
                Op::Redo,
            ]),
        ),
        (
            "ime_composition",
            encode(&[
                Op::Insert("base".to_string()),
                Op::Preedit {
                    text: "日".to_string(),
                    cursor: Some(1),
                },
                Op::Left,
                Op::SelectAll,
                Op::Copy,
                Op::Cut,
                Op::Undo,
                Op::Redo,
                Op::Commit(" 日😀".to_string()),
                Op::Preedit {
                    text: "x".to_string(),
                    cursor: None,
                },
                Op::CancelPreedit,
                Op::End,
                Op::Backspace,
            ]),
        ),
    ]
}

/// The rich op program the M172 suite drives deterministically; its
/// exact expected end state is pinned there.
#[must_use]
pub fn deterministic_sequence() -> Vec<u8> {
    encode(&[
        Op::Insert("abc def".to_string()),
        Op::WordLeft,
        Op::ExtendWordRight,
        Op::Cut,
        Op::SetClipboard("x\ny".to_string()),
        Op::Paste,
        Op::SelectAll,
        Op::Copy,
        Op::Home,
        Op::Undo,
        Op::Redo,
        Op::Preedit {
            text: "日".to_string(),
            cursor: Some(1),
        },
        Op::Left,
        Op::Commit("日".to_string()),
        Op::End,
        Op::Backspace,
        Op::Undo,
        Op::Redo,
    ])
}

/// Encodes ops into the byte format [`decode`] reads (the corpus writer).
fn encode(ops: &[Op]) -> Vec<u8> {
    let mut out = Vec::new();
    for op in ops {
        match op {
            Op::Insert(text) => {
                out.push(CODE_INSERT);
                push_text(&mut out, text);
            }
            Op::SetClipboard(text) => {
                out.push(CODE_SET_CLIPBOARD);
                push_text(&mut out, text);
            }
            Op::Preedit { text, cursor } => {
                out.push(CODE_PREEDIT);
                push_text(&mut out, text);
                out.push(
                    cursor
                        .and_then(|value| u8::try_from(value).ok())
                        .filter(|byte| *byte != 0)
                        .unwrap_or(0),
                );
            }
            Op::Commit(text) => {
                out.push(CODE_COMMIT);
                push_text(&mut out, text);
            }
            Op::CancelPreedit => out.push(CODE_CANCEL_PREEDIT),
            Op::Backspace => out.push(CODE_BACKSPACE),
            Op::Delete => out.push(CODE_DELETE),
            Op::WordBackspace => out.push(CODE_WORD_BACKSPACE),
            Op::WordDelete => out.push(CODE_WORD_DELETE),
            Op::Left => out.push(CODE_LEFT),
            Op::Right => out.push(CODE_RIGHT),
            Op::Home => out.push(CODE_HOME),
            Op::End => out.push(CODE_END),
            Op::ExtendLeft => out.push(CODE_EXTEND_LEFT),
            Op::ExtendRight => out.push(CODE_EXTEND_RIGHT),
            Op::ExtendHome => out.push(CODE_EXTEND_HOME),
            Op::ExtendEnd => out.push(CODE_EXTEND_END),
            Op::WordLeft => out.push(CODE_WORD_LEFT),
            Op::WordRight => out.push(CODE_WORD_RIGHT),
            Op::ExtendWordLeft => out.push(CODE_EXTEND_WORD_LEFT),
            Op::ExtendWordRight => out.push(CODE_EXTEND_WORD_RIGHT),
            Op::SelectAll => out.push(CODE_SELECT_ALL),
            Op::Copy => out.push(CODE_COPY),
            Op::Cut => out.push(CODE_CUT),
            Op::Paste => out.push(CODE_PASTE),
            Op::Undo => out.push(CODE_UNDO),
            Op::Redo => out.push(CODE_REDO),
        }
    }
    out
}

/// Writes one length-prefixed text payload as alphabet indexes. The corpus
/// only spells characters the alphabet carries.
fn push_text(out: &mut Vec<u8>, text: &str) {
    let chars: Vec<char> = text.chars().take(MAX_TEXT_CHUNK - 1).collect();
    out.push(u8::try_from(chars.len()).expect("the chunk bound fits a byte"));
    for ch in chars {
        let index = TEXT_ALPHABET
            .iter()
            .position(|candidate| *candidate == ch)
            .unwrap_or_else(|| panic!("corpus text {ch:?} is outside the alphabet"));
        out.push(u8::try_from(index).expect("the alphabet fits a byte"));
    }
}
