# ADR-0198: M189 scope — the `rsx!` grammar is frozen with labeled diagnostics

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M189 (the macro half of M181–M192)
- **Builds on:** ADR-0167 (M164: the compile-fail UI corpus), ADR-0025 (the diagnostic species), ADR-0029 (miette-class help as plain text, no new dependency)
- **Companion grammar:** `docs/production/rsx-grammar.md`
- **Companion corpus:** `crates/alacer-macro/tests/ui/*.rs`, `tests/ui_widget/*.rs` + their `.stderr`
- **Companion suite:** `crates/alacer-testing/tests/m189_exit_criteria.rs`

## Context

M164 made `rsx!`'s diagnostics executable: one compile-fail case per error
class, each pinned to rustc's verbatim output. It recorded three limits it
deliberately left open, and this row owns them:

1. **No grammar document.** The productions lived in a doc comment
   (`lib.rs`'s header) and in the parser's shape. A reader could not tell
   which forms are frozen and which are accidents.
2. **No labeled spans.** Several errors pointed at the whole macro
   invocation (`input.span()` after a failed parse) instead of the
   offending token, and raw `syn` errors propagated with no rsx context.
3. **No did-you-mean.** A misspelled element or reserved prop read as the
   bare `expected ':'`, and the derive's unknown role/attribute named the
   vocabulary but never the nearest word.
4. **A hang.** A lone unmatched `}` in a text literal did not advance
   `interpolate`'s scanner: `"a } b"` looped forever. trybuild cannot pin
   a hang, so M164 recorded it instead of testing it.

## Decision

### The grammar is documented and tied to the parser

`docs/production/rsx-grammar.md` states the complete grammar in EBNF:
root, element, body items (element, prop, `key`, text, `for`, `if`),
`expr_until_brace`, interpolation and the one-element branch contract. Each
production names the parser symbol that recognises it, and the M189 suite
greps `lib.rs` for every name in that table. The grammar is frozen at 1.0:
a production changes by changing the document, the parser and the suite
together.

### Every error class carries a primary span and, where useful, a label

The house diagnostics crate is `syn`'s `Error` (ADR-0025/ADR-0029): plain
text with `help:`, no `miette` dependency. "Miette-style" here means the
content, not the crate: the primary span sits on the offending token and
the message names what stood where plus the fix.

| Class | UI case | Diagnostic | Primary span and label |
| --- | --- | --- | --- |
| RSX-ROOT-01 | rsx_root_not_element | rsx! expects one root element | the token found where the root should be |
| RSX-ROOT-02 | rsx_multiple_roots | rsx! takes exactly one root element | the second root; help: wrap siblings in a container |
| RSX-SYNTAX-01 | rsx_root_missing_body | expected curly braces | the element name; names the `name { ... }` form |
| RSX-BODY-01 | rsx_malformed_body | rsx! expected an element | the malformed token; lists the body alternatives |
| RSX-BODY-02 | rsx_element_misspelled | did you mean `label { ... }` | the misspelled name; suggests the close element |
| RSX-PROP-01 | rsx_prop_missing_colon | expected `:` | the prop name; names the prop or element form |
| RSX-PROP-02 | rsx_prop_missing_value | expected an expression | the prop name; names the missing value |
| RSX-PROP-03 | rsx_prop_misspelled | did you mean `text: <expression>` | the reserved prop; suggests `name: value` |
| RSX-FOR-01 | rsx_for_body_cardinality | a `for` body must contain exactly one element | the body's brace; names the count and the container fix |
| RSX-FOR-02 | rsx_for_missing_in | expected `in` | the token after the pattern; names the header form |
| RSX-FOR-03 | rsx_for_missing_pattern | expected one of: identifier | the token after `for`; names the header form |
| RSX-FOR-04 | rsx_for_missing_iterable | expected an expression | the body's brace; names the iterable and an example |
| RSX-IF-01 | rsx_if_missing_else | needs an `else` branch | the then-branch's brace; names both outcomes |
| RSX-IF-02 | rsx_if_branch_cardinality | an `if` branch must contain exactly one element | the branch's brace; names the count |
| RSX-IF-03 | rsx_else_branch_cardinality | an `else` branch must contain exactly one element | the branch's brace; names the count |
| RSX-IF-04 | rsx_if_missing_condition | expected an expression | the body's brace; names the condition and an example |
| RSX-TEXT-01 | rsx_text_prop_and_children | either a `text:` prop or string children | the `text` prop; names the contradiction |
| RSX-TEXT-02 | rsx_text_unterminated_interpolation | unterminated `{` | the text literal; names `{{` and the close |
| RSX-TEXT-03 | rsx_text_interpolation_not_expression | is not an expression | the text literal; quotes the fragment and syn's cause |
| RSX-TEXT-04 | rsx_text_unmatched_brace_close | unmatched `}` | the text literal; names `}}` |
| WIDGET-ATTR-01 | widget_unknown_attribute | unknown `#[widget]` entry `paint` | the entry; lists the accepted surface |
| WIDGET-ATTR-02 | widget_unknown_attribute_misspelled | did you mean `role`? | the entry; suggests the close surface entry |
| WIDGET-ROLE-01 | widget_unknown_role | did you mean `button`? | the role word; lists `Role::name`'s vocabulary |
| WIDGET-LABEL-01 | widget_unknown_label_keyword | did you mean `from_children`? | the keyword; names the two honest forms |

### Did-you-mean vocabulary and measure

A suggestion is offered when a *closed* vocabulary exists and the nearest
word is within edit distance 2 (`MAX_SUGGESTION_DISTANCE`), with two
guards: the candidate must differ from the word, and unless the distance
is at most 1 it must share the first character (so `gap` is not "did you
mean `tab`?"). Ties break by vocabulary order.

| Vocabulary | Source | Used for |
| --- | --- | --- |
| `ELEMENT_NAMES` | mirrored from `alacer_widgets::default_registry` | element names in a malformed body |
| `RESERVED_PROPS` | `rsx!`'s own reserved props: `key`, `text` | prop-position suggestions |
| `ROLE_WORDS` | `Role::name`'s vocabulary (the derive table) | unknown derive role |
| `WIDGET_ATTRIBUTES` | the derive's frozen surface: `role`, `label` | unknown derive entry |
| `["from_children"]` | the label keyword | misspelled label keyword |

`ELEMENT_NAMES` is a suggestion mirror, never a refusal: `rsx!` still
compiles any element name (the registry is extensible, ADR-0167). The M189
suite proves the mirror equals the registry's registrations, so the table
cannot name an element the default registry does not know.

### The hang is an error class

`interpolate` now treats a lone `}` as RSX-TEXT-04 instead of stalling:
the scanner always consumes at least one character per iteration. `"a } b"`
is a compile error naming `}}` as the literal-brace escape.

## Consequences

- The grammar, the class table and the corpus move together: the M189 suite
  checks production names against `lib.rs`, every UI case against this
  ADR's table, and every suggestion vocabulary against its source.
- The M164 corpus stays valid: its 17 cases are unchanged, its class table
  gains the three new rsx cases, and its documentation check reads this ADR
  alongside ADR-0167.
- No new dependency: the diagnostics remain `syn::Error` with plain-text
  `help:`/`did you mean` labels (ADR-0029's rule).
- **Not done here.** No rejection of unknown element or prop names (the
  registry is extensible and types props at mount); no true multi-span
  secondary labels (that needs a diagnostics renderer the house does not
  carry); no UI cases for the derive's non-attribute classes (their unit
  tests already pin each message).
