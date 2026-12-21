# ADR-0200: M245 scope — the localization seam and the message-format decision

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M245 (release train R7)
- **Builds on:** ADR-9 (the seam pattern: core owns the vocabulary, the adopted core lives where it is used), ADR-0172 (the panic policy at a seam), ADR-0193 (the frozen widget surface this cut adds no method to), ADR-0011 (the corpus rule)
- **Companion suite:** `crates/alacer-testing/tests/m245_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/localized.rs`

## Context

The roadmap's gap line read "no l10n/ICU formatting": `icu_plurals`,
`icu_decimal`, `icu_datetime` and `fluent` were all absent, and no widget had
a locale to ask. The internationalization exit (§1) needs more than digits:
text has to be selected per locale, counts have to agree with the language's
plural rules, and a missing translation has to be visible rather than an
empty label. M246 prices locale-aware numerics and dates; this cut is the
seam they will ride.

The row assigns `core/text`, and the repository already has the shape to
copy: `alacer-core::text_seam` owns a trait and a thread-local install, and
`alacer-text` implements it with the adopted engine (`icu_segmenter` for UAX
#29 words). Localization follows that DAG: core owns `Locale`, the catalog
and the template grammar; `alacer-text` owns the ICU adapter.

## Decision

### The seam

- **`Locale`** is a BCP 47 tag, lowercased and with `_` normalized to `-`
  for matching. `fallback_chain()` truncates one subtag at a time and ends at
  `en`: `fr-CA → fr → en`. This is deliberately not full BCP 47
  canonicalization (no likely subtags, no extension grammar); it is the
  matching rule a catalog needs.
- **`MessageCatalog`** maps `(id, locale)` to a template and looks an id up
  along the chain, first hit wins.
- **`PluralRules`** is a one-method thread-local seam (`category(locale,
  count)`), installed like the text and clipboard seams. Core never names
  ICU. `alacer-text::l10n::IcuPluralRules` implements it over `icu_plurals`
  2.4.0 (the same ICU4X release train as the existing `icu_segmenter`
  2.4.0, so the graph keeps one `icu_locale_core`).
- **The miss is named.** A lookup that resolves nowhere answers
  `Message { text: "[missing: <id>]", miss: Some(MessageMiss { id, locale }) }`
  — never the empty string, and the id stays readable in the UI.

### The message-format decision (Fluent vs ICU MessageFormat vs minimal own)

The roadmap asks for the decision explicitly. The three candidates:

| | Fluent (fluent-bundle) | ICU MessageFormat (MF1/MF2) | Minimal own |
| --- | --- | --- | --- |
| Grammar | its own FTL: terms, attributes, selectors, functions | `{arg}`, `{arg, plural, …}`, `select`, `selectordinal`, rich formatting | `{name}`, `{name, plural, …}`, `{{`/`}}` |
| Plural data | its own rule engine (CLDR copied in) | ICU's, the reference implementation | ICU's `icu_plurals` (adopted) |
| Dependency | a parser + resolver + rule engine + resource loader | a parser plus a full ICU formatter stack (number/date skeletons) | none beyond the ICU plural data already adopted |
| Fit here | duplicates plural data Alacer already gets from ICU; a second template language beside `rsx!` | the right long-term standard, but M246 owns numerics and this cut would pull the whole formatting stack in early | one screen of parser, the plural category delegated to the adopted core |

**Chosen: the minimal own grammar, with ICU's CLDR plural rules.** Reasons:

1. **One source of plural truth.** Fluent carries its own plural-rule
   implementation; ICU is already in the graph and is the reference data.
   Owning a two-line grammar over `icu_plurals` keeps one rule engine.
2. **The seam stays small.** The row is a seam, not a formatting product.
   MF2's value is exactly the number/date skeletons M246 adopts; taking it
   now would front-run that milestone and its dependency budget.
3. **The grammar is the contract we can document.** Two field forms and an
   escape fit in this ADR and in the module docs; an FTL or MF2 implementation
   would need a compatibility promise Alacer is not ready to make.
4. **It is replaceable behind the seam.** `MessageCatalog::format` is the
   only consumer of the grammar; an MF2 backend can implement the same
   `PluralRules` seam and catalog contract later without moving widgets.

The cost is honest and recorded: no select/ordinal/rich-text syntax, no
number/date formatting (M246), no message bundles on disk, no per-message
locale negotiation beyond the chain. A `#` inside a plural body is the count;
an absent argument renders its field verbatim (`{name}`), so a wiring mistake
is visible.

### Compatibility note (the ICU stack)

`icu_plurals` 2.4.0 matches the existing `icu_segmenter` 2.4.0 and resolves
with it on one `icu_locale_core` 2.4.0. `PluralOperands`'s `FromStr` is
gated behind ICU's `datagen` feature, which Alacer does not enable; the
adapter therefore parses the count into `fixed_decimal::Decimal` (the
decimal type `icu_plurals` already depends on) and converts `&Decimal` into
operands. No extra ICU feature is switched on for the seam.

## Consequences

- A widget or app formats a message with no ICU dependency: `Locale`,
  `MessageCatalog` and `Arguments` are core vocabulary.
- The plural category is CLDR's, per locale: English `one`/`other`; French
  `one` at 0 and 1; Arabic all six; Japanese only `other`.
- A missing translation is testable data (the miss), not a blank label.
- **Not done here.** No locale-aware digits, decimal separators or date
  formatting (M246); no `select`/ordinal/rich-text message syntax; no
  message files, no runtime bundle loading, no locale negotiation from the OS
  (the app installs the tag); no widget method added (the frozen surface of
  ADR-0193 is unchanged); no bidirectional text handling (M239/M240 own it).
