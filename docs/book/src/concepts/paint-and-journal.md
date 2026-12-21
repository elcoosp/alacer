# Paint and the scene journal

Both renderers replay the same **scene journal**: an append-only, ordered
record of paint operations, layered by node. A layer re-commits only when its
node carries `PAINT`; every other subtree replays untouched.

That one design buys three things:

- **Two backends, one truth.** `wgpu` and `tiny-skia`/`softbuffer` consume
  the same journal, and an equivalence fuzz pins partial repaints
  pixel-equal to full renders.
- **Partial paint.** The damage regions are merged (at most three boxes) or
  the frame falls back to a full repaint when the budget overflows or
  scissoring would not pay.
- **Cheap idle.** A static frame replays and presents; it commits nothing.

Text and glyphs are painted through the text seam's atlas, and the allocation
ledger proves the warm frame stays at zero heap allocations.

Read
[architecture §9.1 (scene journal)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#91-scene-journal-gpui-design-apache-20-code)
and
[§9.3 (partial paint damage)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#93-partial-paint-damage-with-an-escape-hatch).
