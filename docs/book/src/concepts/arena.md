# The arena and the retained tree

Terms: arena, retained tree, view, reconcile

Alacer keeps two trees with two different lifetimes, and almost every design
decision follows from keeping them apart.

- The **view** is ephemeral. A render scope produces a cheap description of
  what the UI should be, and the description is thrown away after
  reconciliation.
- The **retained tree** is long-lived. Widgets are created once, stored in the
  **arena**, and mutated in place forever after.

## The mental model: a hotel, not a rebuild

A view is a reservation: "one column, three rows, a button labelled Save". A
retained tree is the hotel. Rooms (nodes) exist already; check-in
(reconciliation) assigns guests to rooms and renovates the ones whose
reservation changed. The building is never demolished and rebuilt between
guests, which is why the lamp the guest moved is still where they left it:
scroll offsets, focus, selections and the text you were typing survive.

The arena is a safe nested-slot tree with a parents map. Widgets are leased
through guards, and a guard merges its invalidation flags upward when it
drops: dropping the lease is what publishes the mask. A `WidgetId` (a
`NodeId`) is a `NonZeroU64` from a global counter, attributed on attach.

Identity is the other half. An element's id path hashes to one value that
serves four consumers at once: the reconciliation key, the hit-test id, the
AccessKit `NodeId`, and the inspector's handle. There is no parallel a11y
tree to drift out of sync.

```mermaid
flowchart TB
    V["view (ephemeral)"] -->|"reconcile: peel, key map, LIS"| R["retained tree (arena)"]
    R --> G["guard leases a node"]
    G -->|"mutate in place"| R
    G -->|"drop: merge masks upward"| M["ancestor masks"]
    M --> P["passes"]
```

Reconciliation is the bridge: it diffs the new view against the retained
widgets and emits in-place mutations rather than a new tree. When a keyed list
reorders, the LIS keeps the longest already-ordered run in place and moves
only the rest.

## A runnable example

```rust
use alacer::core::arena::Arena;
use alacer::core::mask::Change;
use alacer::widgets::{Column, Label};

let mut arena = Arena::new();
let root = arena.set_root(Column::new().boxed());
let label = arena.add_child(root, Box::new(Label::new("hello")));

// Mounting queued structural work; clear the ledger to watch one write.
let _ = arena.take_masks(Change::ALL);
assert!(arena.mask(root).is_empty());

// A leaf's layout change is absorbed upward: the ancestor owes
// layout, paint and a11y work even though only the leaf changed.
arena.merge_mask(label, Change::LAYOUT);
assert_eq!(
    arena.mask(root),
    Change::LAYOUT | Change::PAINT | Change::A11Y
);

// A pass drains only the column it owns; the rest stays owed.
let drained = arena.take_masks(Change::PAINT);
assert!(drained.iter().any(|(node, _)| *node == root));
assert_eq!(arena.mask(root), Change::LAYOUT | Change::A11Y);
```

## Common mistakes

- **Rebuilding the tree every frame.** It looks simpler and it throws away
  every piece of retained state: focus, scroll, selections, IME preedit. The
  view layer exists to be rebuilt; the widget tree does not.
- **Holding a `NodeId` across a removal.** Ids are handles, not references.
  A removed subtree's ids are not live; check `Arena::is_live` when the id
  came from outside the current frame.
- **Mutating while another mutation holds the lease.** The arena is leased
  during a mutation and a second lease is a panic naming both locations.
  Queue a mutation (`queue_mutation`) instead of nesting one.
- **Assuming masks merge only at the changed node.** A guard's drop
  propagates to every ancestor. Code that inspects the root expecting an
  empty mask will find the whole path marked.
- **Treating the view as state.** A value that must outlive the view belongs
  beside the retained widgets or in a flux owner, not in a closure local that
  is recreated on every render.

The arena is specified in
[architecture §7.1](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#71-arena),
the view/retained split in
[§6.1](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#61-view-layer-ephemeral-builders-retained-widgets),
and identity's four consumers in
[§6.3](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#63-identity-one-hash-four-consumers).
What the tree records for painting is [the scene journal](paint-and-journal.md).
