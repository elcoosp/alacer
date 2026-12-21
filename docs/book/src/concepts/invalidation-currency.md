# The invalidation currency

Terms: Change, mask, Change mask

Everything in Alacer is priced in one currency: the per-node `Change`
bitflags. A widget never says "I am dirty" and a pass never invents its own
private invalidation. A write records *what kind of consequence* it had, and
every consumer reads that same word.

```text
STRUCTURE | LAYOUT | PAINT | A11Y | FOCUS
```

## The mental model: a ledger of debts, not a dirty boolean

Think of each node as carrying a small ledger of debts. A write does not
touch the tree; it records a debt on the node it changed ("my paint is
stale", "my geometry may have moved"). Ancestors absorb the debts their
children's changes imply, because a child resize really does reshape the
parent's layout, damage and accessible bounds.

That absorption is the normative propagation table
([`Change::propagated_to_ancestors`](https://docs.rs/alacer-core/latest/alacer_core/mask/struct.Change.html)):

| Node carries  | Ancestor absorbs                       | Why                                                        |
| ------------- | -------------------------------------- | ---------------------------------------------------------- |
| `STRUCTURE`   | `STRUCTURE \| LAYOUT \| PAINT \| A11Y`  | a child appeared or vanished: re-resolve focus, geometry, damage, a11y |
| `LAYOUT`      | `LAYOUT \| PAINT \| A11Y`               | a child resized: ancestor geometry, damage and bounds move  |
| `PAINT`       | `PAINT`                                | a colour change repaints this node only                     |
| `A11Y`        | `A11Y`                                 | a label change touches this node's a11y entry only          |
| `FOCUS`       | `FOCUS`                                | focus is a side-channel, never a mask for another pass      |

A pass drains only the bits it consumes. `Arena::take_masks(Change::PAINT)`
returns the nodes whose paint was owed and clears `PAINT` from them, leaving
`LAYOUT` and `A11Y` in the ledger for the passes that own them. The masks
therefore describe a *path*: a dirty leaf marks the walk from the root to
itself, and nothing else.

```mermaid
flowchart LR
    W["handler write"] --> F["flux drains the batch"]
    F --> Q["mask queued on the node"]
    Q --> P["propagated_to_ancestors"]
    P --> L["layout consumes LAYOUT"]
    P --> PT["paint consumes PAINT"]
    P --> A["accessibility consumes A11Y"]
```

## A runnable example

```rust
use alacer::core::mask::Change;

let leaf = Change::LAYOUT | Change::A11Y;
let ancestor = leaf.propagated_to_ancestors();

// A layout change reshapes the ancestor's geometry, damage and a11y bounds.
assert!(ancestor.contains(Change::LAYOUT));
assert!(ancestor.contains(Change::PAINT));
assert!(ancestor.contains(Change::A11Y));
// Structure did not change, so the ancestor is not told to re-resolve focus.
assert!(!ancestor.contains(Change::STRUCTURE));

// The predicates are exact, not merely inclusive: paint alone never re-lays-out.
assert!(!Change::PAINT.forces_layout());

// A write that lands where the value already is queues nothing: the idle frame.
let idle = Change::empty();
assert!(idle.is_empty());
println!("{}", ancestor.forces_layout());
// => true
```

## Common mistakes

- **Treating the mask as a boolean.** "Dirty" loses the information that
  separates a repaint from a relayout. A `PAINT` write must not wake the
  layout pass; the predicates (`forces_layout`, `forces_a11y`) exist so the
  distinction is checkable rather than conventional.
- **Propagating by hand.** The propagation table lives in one place
  (`propagated_to_ancestors`) precisely so a new mask bit cannot be absorbed
  differently in two call sites. Queue on the node; let the arena walk up.
- **Clearing more than you consumed.** `take_masks(filter)` drains only the
  intersection with `filter`. Draining `Change::ALL` from a pass that only
  painted silently drops a pending layout debt, and the next frame is wrong
  rather than late.
- **Assuming `FOCUS` rides the masks.** Focus is a side-channel: it is
  recorded and propagated, but it never forces layout or a11y work
  ([§7.2 pass 10](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#72-the-pass-contract)).
- **Expecting a write to mutate the tree.** Writes queue masks; `mutate`
  applies them inside the pass system. Code that mutates a widget from an
  effect breaks the one rule the whole design rests on.

The specification is
[architecture §3, axiom A1](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#3-design-axioms):
one currency of change, consumed by layout, paint, accessibility and the
inspector alike. The next chapter walks the passes that spend it:
[The pass contract](pass-contract.md).
