# Layout

Layout is persistent Taffy plus an incremental algorithm ported from torin
onto it. The Taffy tree is built once and never cleared; a frame's layout
work is bounded by the dirty set the masks named, not by the tree size.

Three ideas do most of the work:

- **Ancestor candidates.** A dirty node's ancestors are the only path that
  can need re-measuring; siblings are not visited.
- **Translation-only updates.** When a node's size is unchanged, moving it
  is a position write, not a re-measure. Scrolling a long list costs zero
  measure calls per tick.
- **Numeric discipline.** Integer wrap rounding keeps text from oscillating
  between two widths, and a debug-mode purity check re-measures a cached
  result to prove the cache did not lie.

Text is measured through the text seam (parley), so a layout pass never
depends on a platform crate. The measured result is a contract: the
workspace publishes the incremental speedup against a full rebuild (14.82×
at 10,000 nodes on the recorded host), and a regression gate fails CI if it
falls below 2×.

Read
[architecture §8 (layout)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#8-layout),
including
[§8.2 (the incremental algorithm)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#82-the-incremental-algorithm-ported-semantics-cited-at-0b13171)
and
[§8.3 (numeric discipline)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#83-numeric-discipline).
