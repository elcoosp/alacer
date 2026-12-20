# ADR-0167: M164 scope — the `rsx!` compile-fail UI corpus

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M164 (G17, macro-UI)
- **Companion harness:** `crates/alacer-macro/tests/ui.rs`
- **Companion corpus:** `crates/alacer-macro/tests/ui/*.rs` + `*.stderr`
- **Companion suite:** `crates/alacer-testing/tests/m164_exit_criteria.rs`

## Context

The `rsx!` proc-macro's diagnostics are part of its public contract the
same way its expansion is. Through M163 the error paths were exercised
only by unit tests that asserted `is_err()`: the class was known to exist,
but not the message, the span, or the wording a user actually reads. A
diagnostic could be reworded, pointed at the wrong token, or deleted while
the unit test stayed green.

G17 makes the macro's UI its own gate. The roadmap row asks for the
trybuild scaffold: compile-fail cases for the error classes, with pinned
stderr expectations. This ADR records the classes the macro can actually
emit (enumerated by reading `crates/alacer-macro/src/lib.rs`, not
assumed), the case that covers each, and what is deliberately outside the
corpus.

## Decision

`trybuild` is a dev-dependency of `alacer-macro`. `tests/ui.rs` runs
`compile_fail("tests/ui/*.rs")`: each case must fail to compile and rustc's
output must match the adjacent `.stderr`. Expectations are regenerated
deliberately with

```text
TRYBUILD=overwrite cargo test -p alacer-macro --test ui
```

and every changed `.stderr` is reviewed by hand before committing. The
corpus is one file per class, named for the class it covers.

### Error classes and their cases

| Class         | UI case                                 | Pinned diagnostic                                     |
| ------------- | --------------------------------------- | ----------------------------------------------------- |
| RSX-ROOT-01   | `rsx_root_not_element`                  | `rsx! expects one root element`                       |
| RSX-ROOT-02   | `rsx_multiple_roots`                    | `rsx! takes exactly one root element`                 |
| RSX-SYNTAX-01 | `rsx_root_missing_body`                 | `expected curly braces`                               |
| RSX-BODY-01   | `rsx_malformed_body`                    | `rsx! expected an element`                            |
| RSX-PROP-01   | `rsx_prop_missing_colon`                | ``expected `:` ``                                     |
| RSX-PROP-02   | `rsx_prop_missing_value`                | `expected an expression`                              |
| RSX-FOR-01    | `rsx_for_body_cardinality`              | ``a `for` body must contain exactly one element``     |
| RSX-FOR-02    | `rsx_for_missing_in`                    | ``expected `in` ``                                    |
| RSX-FOR-03    | `rsx_for_missing_pattern`               | `expected one of: identifier`                         |
| RSX-FOR-04    | `rsx_for_missing_iterable`              | `expected an expression`                              |
| RSX-IF-01     | `rsx_if_missing_else`                   | ``needs an `else` branch``                            |
| RSX-IF-02     | `rsx_if_branch_cardinality`             | ``an `if` branch must contain exactly one element``   |
| RSX-IF-03     | `rsx_else_branch_cardinality`           | ``an `else` branch must contain exactly one element`` |
| RSX-IF-04     | `rsx_if_missing_condition`              | `expected an expression`                              |
| RSX-TEXT-01   | `rsx_text_prop_and_children`            | ``either a `text:` prop or string children``          |
| RSX-TEXT-02   | `rsx_text_unterminated_interpolation`   | ``unterminated `{` ``                                 |
| RSX-TEXT-03   | `rsx_text_interpolation_not_expression` | `is not an expression`                                |

Two families ride the table:

- **The macro's own diagnostics** (ROOT-01/02, BODY-01, FOR-01, IF-01/02/03,
  TEXT-01/02/03): `syn::Error` with an rsx-specific message and the
  offending span, the ADR-0025 species.
- **Malformed Rust inside a well-formed rsx skeleton** (SYNTAX-01, PROP-01,
  PROP-02, FOR-02, FOR-03, FOR-04, IF-04): the underlying `syn` parse error
  propagates. These are pinned too, because they are what a user sees and
  because a grammar change that swallows one would otherwise pass unnoticed.

### What is not a macro error (and so not a UI case)

The corpus covers what the macro *emits*. Several failures a user can hit
are deliberately not the macro's:

- **Unknown element or prop name.** `rsx!` compiles any `ident { ... }`
  into `ViewNode::element(name)` / `.prop(name, …)`; the element registry
  resolves names at mount time, and the prop patcher types values through
  `Into<PropValue>`. Neither is a macro diagnostic.
- **Duplicate prop.** The builder is a chain: the later `.prop` wins (the
  documented last-wins semantics), so there is nothing to refuse.
- **Wrong value type.** The prop's type is checked by rustc against
  `Into<PropValue>` in the expanded code, not by the macro.

Those belong to the runtime/type-check tiers (and M189's grammar freeze),
not to this corpus.

### Toolchain pinning

trybuild diffs rustc's verbatim output, so the expectations are
toolchain-sensitive (spans, the `originates in the macro` note, and syn's
wording all move between releases). They were generated with the
workspace's pinned toolchain, **rustc 1.99.1 (2026-10-13)** via
`rust-toolchain.toml`, and `trybuild 1.0.128`. A toolchain bump that
changes diagnostics is a deliberate regeneration plus review, never a
silent accept.

## Consequences

- A reworded or deleted `rsx!` diagnostic is a red test. The class table in
  the m164 suite and the table above fail together if the corpus and the
  documentation drift apart, since both are checked against the same
  triples.
- The positive half is kept honest: `m164_valid_rsx_still_compiles` proves
  a well-formed view still expands and builds its tree, so a corpus of
  failures cannot pass by the macro rejecting everything.
- **Not done here.** No UI cases for the `Widget` derive's classes (the
  roadmap row names `rsx!`; the derive's unit tests already name each
  message), no miette-style labeled spans (M189), and no runtime/registry
  refusal cases. No `pass` directory: the positive compile case lives in
  the m164 suite where `alacer-view` is already a dependency.
- **Not expressible as a compile-fail case.** A lone unmatched `}` in a
  text literal (`"a } b"`) does not advance `interpolate`'s scanner today,
  so it is a hang rather than a diagnostic; trybuild cannot pin a hang.
  The grammar freeze (M189) owns that fix. `{{` / `}}` are the documented
  escapes and are covered by the macro's unit tests.
