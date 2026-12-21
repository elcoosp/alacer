# The invalidation currency

Everything in Alacer is priced in one currency: the per-node `Change`
bitflags.

```text
STRUCTURE | LAYOUT | PAINT | A11Y | FOCUS
```

A write does not touch the tree directly. It queues a mask on the node it
changed, and each pass consumes the masks it cares about:

| Mask        | Consumed by                         | Meaning                                      |
| ----------- | ----------------------------------- | -------------------------------------------- |
| `STRUCTURE` | reconciliation                      | children were added, removed, or reordered    |
| `LAYOUT`    | the layout pass                     | this node's size or position may move        |
| `PAINT`     | the paint pass                      | this node's recorded scene may change        |
| `A11Y`      | the accessibility pass              | this node's semantic answer may change       |
| `FOCUS`     | the focus passes                    | focusability or the focused node may move    |

Masks propagate to ancestors as a subset, so a dirty leaf marks exactly the
path a pass must walk and nothing else. A write that lands where the value
already is queues nothing at all: that is the **idle frame**, and it is a
property the test suites assert, not a hope.

This is axiom A1, and it is why the same mask drives three otherwise
unrelated consumers: layout, the scene journal, and the AccessKit delta.
Read the argument in
[architecture §3 (design axioms)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#3-design-axioms)
and the frame-level view in
[§7.2 (the pass contract)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#72-the-pass-contract).

## A write, end to end

```text
handler write ──► flux drains the batch ──► masks queued per node
                                              │
                       ┌──────────────────────┼──────────────────────┐
                       ▼                      ▼                      ▼
                    layout                  paint               accessibility
                 (dirty subtree)       (journal layer)         (node delta)
```

The next chapter walks the passes in the order they run.
