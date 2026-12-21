# Views and identity

A **view** is the ephemeral builder description a render scope produces.
**Reconciliation** diffs it against the retained widgets and applies the
difference as mutations: peel, key map, then LIS (longest increasing
subsequence).

Identity is the part users feel. Alacer gives every element an **id path**:
a structural path whose prefix hash is the single identity used by
element-state, hit-testing, AccessKit `NodeId`s, and hot-reload keys. One
hash, four consumers: a row that keeps its key keeps its widget, its
checkbox state, and its a11y node across a reorder.

The keyed pipeline is:

1. **Peel** the common prefix and suffix.
2. **Key map** the surviving middle rows by key.
3. **LIS** the survivors so the minimal set moves and the rest stay put.

A view is cheap to rebuild, so the idiomatic loop is: write state, rebuild
the view, reconcile, and let the masks price the work.

Read
[architecture §6.2 (keyed reconciliation)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#62-keyed-reconciliation-peel--key-map--lis)
and
[§6.3 (identity: one hash, four consumers)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#63-identity-one-hash-four-consumers).
