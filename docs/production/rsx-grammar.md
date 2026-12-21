# The `rsx!` grammar (frozen)

| | |
| --- | --- |
| **Status** | frozen at 1.0 (M189, ADR-0198) |
| **Parser** | `crates/alacer-macro/src/lib.rs` |
| **Diagnostics corpus** | `crates/alacer-macro/tests/ui/`, `tests/ui_widget/` |
| **Exit suite** | `crates/alacer-testing/tests/m189_exit_criteria.rs` |

`rsx!` compiles a view description into a `::alacer_view::ViewNode` builder
chain. This document is the grammar the parser implements: every
production below names the parser function, struct, enum or variant that
recognises it, and the M189 exit suite checks the names against the source
(so a production cannot be documented without a parser, or renamed in one
place only).

## Productions

```ebnf
rsx              = root ;
root             = element_name "{" body "}" ;
body             = { item } ;
item             = [ "," ]
                 | element
                 | for_item
                 | if_chain
                 | text
                 | prop ;
element          = element_name "{" body "}" ;
element_name     = ident ;
prop             = ( key_name | ident ) ":" prop_value ;
key_name         = "key" ;
prop_value       = expr | text ;
for_item         = "for" pattern "in" expr_until_brace "{" body "}" ;
if_chain         = "if" expr_until_brace "{" body "}"
                   "else" ( if_chain | "{" body "}" ) ;
expr_until_brace = token { token } ;   (* stops at the body's brace group *)
text             = string_literal ;
string_literal   = STRING_LIT ;        (* contents scanned as below *)
contents         = { literal_char | "{{" | "}}" | interpolation } ;
interpolation    = "{" expr "}" ;
one_element      = element ;          (* a for/if body holds exactly one *)
```

Commas between body items are optional (`item = [ "," ]`): `column { gap: 8.0,
label { text: "a" } }` and the same without the comma are one body.

### Production → parser

| Production | Parser symbol | Kind |
| --- | --- | --- |
| `rsx` | `compile_root` | function |
| `root` | `ElementRoot` | struct (the single-root wrapper) |
| `body` | `Body` | struct |
| `item` | `Item` | enum |
| `element` | `compile_element` | function |
| `prop` | `Item::Prop` | enum variant |
| `key_name` | `Item::Key` | enum variant |
| `for_item` | `Item::ForEach` | enum variant |
| `if_chain` | `parse_if_chain` | function |
| `expr_until_brace` | `expr_until_brace` | function |
| `text` | `interpolate` | function |
| `prop_value` | `compile_prop_value` | function |
| `one_element` | `one_element` | function (the cardinality contract) |

## Semantics

### Root

`rsx!` takes exactly one root element. A root is `name { ... }`, never a
bare literal or a second sibling:

```rust
rsx!(column { gap: 4.0, label { text: "hi" } })
```

Two roots are refused; wrap siblings in a container. The root name is not
validated against any registry: `rsx!` compiles `ident { ... }` into
`ViewNode::element(name)` and applications register their own elements
(ADR-0167).

### Body items

| Item | Form | Meaning |
| --- | --- | --- |
| element | `name { ... }` | a child node (`.child(...)`) |
| prop | `name: expr` | `.prop("name", value)` |
| key | `key: expr` | `.key(...)` — the reconciliation identity |
| `for` | `for pattern in iterable { element }` | `.children(...)` over the iterator |
| `if` | `if cond { element } else { element }` | one child, both outcomes written |
| text | `"literal"` | the element's `text` content |

`key` and `text` are the only prop names the grammar reserves. Every other
prop name is passed through to the registry, which types the value at
mount.

### Text and interpolation

A string literal is text content. `{expr}` interpolates, `{{` and `}}` are
literal braces, and multiple text parts concatenate into one `text` prop:

```rust
footer { "{remaining} items left" }        // interpolated
label  { "{{literal}} braces" }            // escaped
```

A `text:` prop together with string children is a contradiction (both say
the same thing). A lone unmatched `}` is an error, not a literal brace
(RSX-TEXT-04) — write `}}`.

### `for` and `if`

Both are children, and each branch body must contain exactly one element
(`one_element`). Siblings need a container:

```rust
column {
    for item in items { label { key: item.id, text: "{item.name}" } }
    if show { button { text: "Hide" } } else { button { text: "Show" } }
}
```

`if` requires `else` (conditional absence is not part of this grammar) and
may chain `else if`. The condition and the iterable are collected token by
token up to the body's brace (`expr_until_brace`), which avoids reading
`ident { ... }` as a struct literal.

## Error classes

The class table, with each class's primary span and suggestion, lives in
ADR-0198 (and the earlier M164 table in ADR-0167). In short:

- every class is a `syn::Error` with a primary span on the offending token
  (the misspelled name, the missing `in`, the empty condition's brace, the
  text literal);
- the message is the ADR-0025 species: it names what stood where, and the
  fix rides a `help:` sentence;
- where a closed vocabulary exists (the default element registry, the
  reserved props, the derive's role words and attribute surface), a
  misspelling within edit distance 2 gets a `did you mean ...?` suggestion.

The M164 corpus stays valid: M189 extends it with the cases the new labels
and suggestions needed, and the M164 suite's class table is extended
consistently.
