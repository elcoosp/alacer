# ADR-0199: M244 scope — UAX #14 line breaking, kinsoku, and the hyphenation refusal

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M244 (release train R7)
- **Builds on:** ADR-4 (the text stack), ADR-0019 (the UAX #29 word
  contract), ADR-0189 (bidi resolution), ADR-0195 (font fallback chains)
- **Companion suite:** `crates/alacer-testing/tests/m244_exit_criteria.rs`

## Decision

Line breaking is a property of the adopted text engine, not a rule Alacer
re-implements. `alacer-text` shapes through parley, and parley's breaker is
ICU's UAX #14 line segmenter, invoked by `Layout::break_all_lines` in
`TextContext::shaped`. M244 pins that contract and refuses to grow a second
line-breaking dialect beside it (A5: upstream first).

**The diagnostic doors.** Two documented methods on `TextContext` expose
what the breaker actually does, in the editing contract's UTF-16 unit:

- `line_break_opportunities(text, font_size)` answers the interior offsets
  where a soft-wrapped line may end. It shapes once per grapheme boundary
  and re-breaks at a width one epsilon below that boundary's prefix: a
  boundary is an opportunity exactly when the breaker takes it with a
  `Regular` break instead of overflowing to a later one. It is a
  test/inspection door, linear in the run's length, for left-to-right runs;
  `0` and the run's end are excluded, and explicit newlines are mandatory
  breaks, not opportunities (each paragraph is probed separately).
- `line_ranges(text, font_size, max_width)` answers the UTF-16 ranges of
  the lines the breaker produces at a width, so a suite can assert where it
  broke and which character a line starts or ends with.

**The pinned classes.** The break table in the exit suite exercises the
UAX #14 classes that decide Alacer's text: `SP` (spaces, including runs),
`BA`/`HY` (hyphen, soft hyphen, tab), `B2` (em dash: break on both sides),
`ID` (ideographs: break between every pair), `OP`/`CL`/`CP`/`EX`/`NS`
(brackets and CJK punctuation), `QU` (quotes), `GL` (no-break space), `WJ`
(word joiner), `ZW` (zero-width space), `ZWJ` (emoji sequences), `RI`
(regional-indicator flag pairs), `SY` (slash), and `AL`/`NU` (letters and
digits). `BK`/`CR`/`LF` are the mandatory breaks `line_ranges` reports.

**Kinsoku lives in UAX #14, not in Alacer.** 行頭禁則 (a line may not start
with closing punctuation such as `。、）」`) and 行末禁則 (a line may not
end with opening punctuation such as `（「`) are the `OP`/`CL`/`CP`/`NS`
rules of UAX #14 under parley's default strict tailoring
(`LineBreak::Strict`). The suite sweeps a mixed CJK alphabet of ideographs,
kana, and both forbidden punctuation families at widths narrow enough to
force breaks, and asserts that no produced line starts with a closing
character or ends with an opening one. **No post-pass is needed or added:**
the breaker never produced a forbidden break on the sweep, so a correction
pass would be unproven code. If a future parley upgrade ever violates the
rule, the smallest post-pass that moves the break belongs here, not in a
widget.

**Hyphenation is refused, explicitly.** Alacer 1.0 does no automatic
(dictionary) hyphenation, and parley is configured with none: a long word
has no interior opportunity and overflows rather than breaking. Explicit
soft hyphens are honored because they are UAX #14 `BA` characters: U+00AD
creates an opportunity after it and paints zero width (the suite pins both
the break and the unchanged measured width). U+2010 HYPHEN is `BA` too. A
language-aware hyphenator, if ever adopted, is its own milestone with its
own dictionary data, not a knob on this row.

## Consequences

- Alacer's wrapping contract is now pinned against the engine it ships,
  not against a hand-written table: a parley/ICU upgrade that moves a
  break fails the m244 table and must be reviewed as a behavior change.
- Kinsoku is verified where it actually executes. A correction pass would
  only be added with a failing case in hand, keeping the text path free of
  Alacer-owned Unicode rules.
- Soft hyphens are the supported authoring escape hatch for hyphenation;
  automatic hyphenation is documented as absent rather than approximated.
- **Honest limits.** The probe assumes left-to-right runs (bidi reordering
  is M239's mapping, not this door's); it is diagnostic and re-shapes per
  boundary, so it is not a layout path. ICU4X emits a data warning for the
  missing Chinese/Japanese dictionary model on this build: that affects
  dictionary-based phrase breaking inside CJK, not the UAX #14 class rules
  this suite pins. The suite runs on whatever fonts the host ships; line
  breaking is a text-class property, so a missing CJK font changes glyphs,
  not break positions.
