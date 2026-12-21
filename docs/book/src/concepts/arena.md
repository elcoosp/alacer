# The arena and the retained tree

Alacer keeps two trees with two different lifetimes:

- The **view** is ephemeral. A render scope produces a cheap description of
  what the UI should be, and it is thrown away after reconciliation.
- The **retained tree** is long-lived. Widgets are created once, stored in
  the **arena**, and mutated in place forever after.

The arena is a safe nested-slot tree with a parents map. Widgets are leased
through guards, and a guard merges its invalidation flags upward when it
drops: dropping the lease is what publishes the mask. There is no `unsafe`
in the workspace, and the arena is the reason that is possible without
giving up tree mutation.

Reconciliation is the bridge between the two trees: it diffs a new view
against the retained widgets and emits in-place mutations. Because the
widgets survive, app state that lives beside them survives too: scroll
offsets, focus, selections, and the fields you were typing into.

Read
[architecture §7.1 (arena)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#71-arena)
and
[§6.1 (view layer: ephemeral builders, retained widgets)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#61-view-layer-ephemeral-builders-retained-widgets).
