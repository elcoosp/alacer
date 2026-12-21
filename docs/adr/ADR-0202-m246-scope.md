# ADR-0202: M246 scope — locale-aware numerics and dates for the value widgets

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M246 (release train R7)
- **Builds on:** ADR-0200 (the localization seam and the message-format decision), ADR-9 (core owns the vocabulary, the adopted core lives where it is used), ADR-0172 (the panic policy at a seam), ADR-0193 (the frozen widget surface this cut adds no method to), ADR-0011 (the corpus rule)
- **Companion suite:** `crates/alacer-testing/tests/m246_exit_criteria.rs`

## Context

M245 landed the localization seam: `Locale`, `MessageCatalog`, the minimal
template grammar and a thread-local `PluralRules` over `icu_plurals`. Its ADR
recorded the deliberate limit: a number interpolated into a message, or spoken
by a value widget, was still Rust's plain decimal (`render_number`), so a
French reader saw `1234.5` where the language writes `1 234,5`, and an Arabic
reader saw Latin digits where the locale's numbering system writes its own.

The gap is not cosmetic. `SpinButton` and `Meter` expose their reading through
the M3 `value()` contract, which the AccessKit sink publishes as the node's
value text beside the M99 numeric value. An AT reads that text verbatim: with
the plain form it announces "one thousand two hundred thirty four point five"
in English whatever language the user asked for. The roadmap's
internationalization exit (§1) names locale-aware numerics explicitly, and
this row assigns `widgets/text`: the widgets show the words, the text crate
owns the ICU adapters.

## Decision

### The numeric seam

The M245 shape repeats exactly, one tier down:

- **Core owns the vocabulary** (`crates/alacer-core/src/l10n.rs`):
  `DecimalFormatting`, a one-method trait
  (`format(&self, locale, value) -> Option<String>`); the thread-local install
  (`install_decimal_formatting`), the documented no-ICU fallback, and the
  thread's locale (`set_locale` / `current_locale`, default `en`).
  `format_number(locale, value)` asks the seam and falls back to the plain
  decimal; `format_number_for_current_locale(value)` is the form a widget with
  no locale of its own uses. Core never names ICU.
- **`alacer-text` owns the adapter** (`crates/alacer-text/src/l10n.rs`):
  `IcuDecimalFormatting` constructs `icu_decimal::DecimalFormatter` for the
  first tag on the locale's fallback chain ICU recognizes, with ICU's default
  numbering system and `GroupingStrategy::Auto`. The number reaches ICU as
  the shortest round-trip text parsed into `fixed_decimal::Decimal` (the M245
  operand rule), so `3.0` is `3`, never `3.000`.
- **The assembly sites install it**: `alacer::pipeline_default` and the
  testing harness, beside `IcuPluralRules`.
- **The widgets use it**: `SpinButton::value()` and its painted value word,
  and `Meter::value()` (the gauge has no painted number; its visual reading is
  the fill and the tick, so the spoken word *is* the reading's display).
  `numeric_value()` and `value_range()` are untouched: the machine number
  stays the numeric type, only the human word is localized.

### Fallback (documented, not hidden)

With no seam installed, or when the implementation declines a locale, the
number renders as Rust's shortest round-trip decimal (`3`, `2.5`, `-1000`) —
the C-locale form the message grammar has always used. It is a real answer,
not an error: a value widget without ICU data still speaks its number. The
message grammar itself keeps the plain form (its `#` and `{name}` rendering
is unchanged): a catalog's text must not change shape with the thread's
locale, and M245's suites pin it.

### The format table (ICU4X 2.4.0 compiled data, measured on this build)

`1234.5`, the locale's own digits, grouping and decimal separators:

| Locale  | Digits               | Group    | Decimal  | `1234.5`        | `-1234.5`         | `0`    |
| ------- | -------------------- | -------- | -------- | --------------- | ----------------- | ------ |
| `en-US` | Latin                | `,`      | `.`      | `1,234.5`       | `-1,234.5`        | `0`    |
| `fr-FR` | Latin                | U+202F   | `,`      | `1 234,5`       | `-1 234,5`        | `0`    |
| `ar`    | Latin (see below)    | `,`      | `.`      | `1,234.5`       | `‎-1,234.5` (LRM)  | `0`    |
| `ar-EG` | Arabic-Indic (arab)  | U+066C   | U+066B   | `١٬٢٣٤٫٥`       | `؜-١٬٢٣٤٫٥` (ALM)  | `٠`    |

The `fr-FR` group is the narrow no-break space (U+202F), not an ordinary
space. The negative Arabic forms carry the bidi marks ICU emits (U+200E LRM
for Latin digits, U+061C ALM for Arabic-Indic) before the minus.

**Digits are data, not a choice.** On this build `ar` resolves to Latin
digits while `ar-EG` (and an explicit `ar-u-nu-arab`) resolves to
Arabic-Indic ones. That is what the compiled `icu_decimal` data answers, and
the suite records it rather than forcing a numbering system the locale did
not ask for. A caller that wants Arabic-Indic digits for a bare `ar` tag can
pass `ar-u-nu-arab`; the ADR labels the difference instead of faking it.

### The date seam

`alacer-text::l10n` now exposes the first date helpers over `icu_datetime`
2.4.0:

- `format_date(locale, year, month, day)` — medium `YMD`.
- `format_date_time(locale, year, month, day, hour, minute)` — medium `YMD`
  with hour-minute time.

Both take an ISO civil date/time, resolve the locale through the same
fallback chain, and let ICU pick the locale's calendar (so a locale whose
default calendar is not Gregorian formats in that calendar). No widget
consumes them yet; they are the seam the M294+ i18n recipes will use, and the
row requires them landed even without a consumer.

| Locale  | Date (2024-03-15)       | Date + time (14:30)                |
| ------- | ---------------------- | --------------------------------- |
| `en-US` | `Mar 15, 2024`         | `Mar 15, 2024, 2:30 PM` (U+202F)   |
| `fr-FR` | `15 mars 2024`         | `15 mars 2024, 14:30`              |
| `ar-EG` | `١٥‏/٠٣‏/٢٠٢٤`         | `١٥‏/٠٣‏/٢٠٢٤، ٢:٣٠ م`            |
| `ja-JP` | `2024/03/15`           | `2024/03/15 14:30`                |

A well-formed tag ICU does not know resolves to ICU's root locale and formats
its generic pattern (measured: `2024 M03 15`); an invalid date declines with
`None`.

### Dependencies

`icu_decimal` 2.4.0 (`compiled_data`, `alloc` for `format_to_string`) and
`icu_datetime` 2.4.0 (`compiled_data`) join `icu_plurals` 2.4.0 and
`icu_segmenter` 2.4.0 on the same ICU4X release train, so the graph keeps one
`icu_locale_core`. The resolver picked `icu_datetime_data` 2.4.1 (a patch of
the data crate); no API difference reaches the adapter.

## Consequences

- An AT now reads a value widget's number in the user's locale: grouped,
  with the locale's decimal separator and digits, while the numeric value
  beside it stays the exact machine number.
- The locale is thread state until M250's per-node language tier: an app sets
  it with `alacer_core::l10n::set_locale`, and every widget on that thread
  formats for it. This is the same thread-local shape as the text, clipboard
  and plural seams.
- The unformatted path remains available and tested (the core unit test and
  the m246 suite's fresh-thread case): no seam is a valid configuration.
- Existing value-widget suites stay green unchanged: the default locale is
  English and their values are small, so the plain and formatted words agree.
- **Not done here.** No per-widget locale method (the ADR-0193 surface is
  frozen); no OS locale negotiation (the app installs the tag); no timezone,
  relative time, calendar picker, currency, percent or measurement units; no
  painted number on `Meter`; no change to the message grammar's number form;
  no date consumer in a widget.
