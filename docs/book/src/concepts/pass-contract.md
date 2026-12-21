# The pass contract

A frame is a fixed, ordered sequence of passes. Each pass is an explicit
tree traversal with its own mask input and its own output; none of them
mutates another's state behind its back.

```text
event → update_focusable → update_focus → mutate → style → layout
      → compose → paint → accessibility → action
```

- **event** routes the frame's batched input to handlers.
- **update_focusable / update_focus** keep the focus ring honest after the
  event pass (a control that became unavailable loses focus here).
- **mutate** applies the writes handlers queued, merging masks on the
  guards as they drop.
- **style** resolves the style values the layout and paint read.
- **layout** re-measures and re-positions only the dirty subtree.
- **compose** folds the compose state into recorded paint operations.
- **paint** re-commits the journal layers under `PAINT` and replays the rest.
- **accessibility** builds the node-only `TreeSnapshot` delta and the
  actions each node advertises.
- **action** answers the assistive technology's asks against the same
  vocabulary the widgets declare.

Every pass can be traced independently: `PassKind` names them, and the
pipeline's ledger reports what each one cost.

The contract, the ordering rules, and why each pass owns what it owns are
specified in
[architecture §7 (arena & passes)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#7-arena--passes).
The next concept is the layer that feeds it:
[Flux](flux.md).
